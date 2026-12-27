//! Pinned `llguidance`-safe JSON Schema subset generator and bounded compile cache.

use std::collections::{HashMap, VecDeque};
use std::time::Instant;

use serde_json::{json, Value};

use crate::patch::TrackedDocument;
use crate::DeltaLockError;

/// JSON Schema keywords intentionally avoided in our pinned `llguidance` subset.
pub const LLGUIDANCE_FORBIDDEN_KEYWORDS: &[&str] = &[
    "oneOf",
    "not",
    "patternProperties",
    "dependencies",
    "dependentSchemas",
    "if",
    "then",
    "else",
    "$dynamicRef",
    "$recursiveRef",
];

/// Recursively reject any forbidden schema keyword inside a generated schema.
pub fn validate_llguidance_subset(schema: &Value) -> Result<(), DeltaLockError> {
    match schema {
        Value::Object(map) => {
            for (key, value) in map {
                if LLGUIDANCE_FORBIDDEN_KEYWORDS.contains(&key.as_str()) {
                    return Err(DeltaLockError::UnsupportedSchemaKeyword(key.clone()));
                }
                validate_llguidance_subset(value)?;
            }
            Ok(())
        }
        Value::Array(items) => {
            for item in items {
                validate_llguidance_subset(item)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn id_schema(live_ids: &[String], nullable: bool) -> Value {
    if live_ids.is_empty() {
        if nullable {
            json!({ "type": ["string", "null"] })
        } else {
            json!({ "type": "string", "minLength": 2, "maxLength": 48 })
        }
    } else if nullable {
        let mut variants: Vec<Value> = live_ids.iter().map(|id| json!(id)).collect();
        variants.push(Value::Null);
        json!({ "enum": variants })
    } else {
        json!({ "type": "string", "enum": live_ids })
    }
}

/// Generate a flat, pinned `llguidance`-safe JSON Schema for [`crate::PatchBatch`].
pub fn build_patch_schema(doc: &TrackedDocument, allowed_kinds: &[&str], max_ops: usize) -> Value {
    let live_ids = doc.canonical_live_ids();
    let kind_schema = if allowed_kinds.is_empty() {
        json!({ "type": "string", "minLength": 1, "maxLength": 64 })
    } else {
        let mut sorted: Vec<&str> = allowed_kinds.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        json!({ "type": "string", "enum": sorted })
    };

    let update_op = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["op", "target_id", "fields"],
        "properties": {
            "op": { "type": "string", "const": "update" },
            "target_id": id_schema(&live_ids, false),
            "fields": { "type": "object", "minProperties": 1 }
        }
    });

    let insert_op = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["op", "after_id", "node"],
        "properties": {
            "op": { "type": "string", "const": "insert_after" },
            "after_id": id_schema(&live_ids, true),
            "node": {
                "type": "object",
                "additionalProperties": false,
                "required": ["id", "kind", "props"],
                "properties": {
                    "id": { "type": "string", "minLength": 2, "maxLength": 48 },
                    "kind": kind_schema,
                    "props": { "type": "object" }
                }
            }
        }
    });

    let remove_op = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["op", "target_id"],
        "properties": {
            "op": { "type": "string", "const": "remove" },
            "target_id": id_schema(&live_ids, false)
        }
    });

    let move_op = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["op", "target_id", "after_id"],
        "properties": {
            "op": { "type": "string", "const": "move" },
            "target_id": id_schema(&live_ids, false),
            "after_id": id_schema(&live_ids, true)
        }
    });

    let set_meta_op = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["op", "key", "value"],
        "properties": {
            "op": { "type": "string", "const": "set_meta" },
            "key": { "type": "string", "minLength": 1, "maxLength": 64 },
            "value": {}
        }
    });

    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["base_revision", "ops"],
        "properties": {
            "base_revision": { "type": "integer", "const": doc.revision },
            "ops": {
                "type": "array",
                "minItems": 1,
                "maxItems": max_ops.max(1),
                "items": {
                    "anyOf": [update_op, insert_op, remove_op, move_op, set_meta_op]
                }
            }
        }
    })
}

/// Canonical cache key isolating compiled schemas across schema version, tokenizer,
/// live node IDs/kinds, and base revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SchemaCacheKey {
    pub schema_version: u32,
    pub tokenizer_hash: [u8; 32],
    pub live_ids_blake3: [u8; 32],
    pub base_revision: u64,
}

impl SchemaCacheKey {
    pub fn compute(
        doc: &TrackedDocument,
        tokenizer_hash: [u8; 32],
        allowed_kinds: &[&str],
        max_ops: usize,
    ) -> Self {
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"linsang-deltalock-schema-key-v1");
        let ids = doc.canonical_live_ids();
        hasher.update(&(ids.len() as u64).to_le_bytes());
        for id in ids {
            hasher.update(&(id.len() as u64).to_le_bytes());
            hasher.update(id.as_bytes());
        }
        let mut kinds: Vec<&str> = allowed_kinds.to_vec();
        kinds.sort_unstable();
        kinds.dedup();
        hasher.update(&(kinds.len() as u64).to_le_bytes());
        for kind in kinds {
            hasher.update(&(kind.len() as u64).to_le_bytes());
            hasher.update(kind.as_bytes());
        }
        hasher.update(&(max_ops as u64).to_le_bytes());
        Self {
            schema_version: doc.schema_version,
            tokenizer_hash,
            live_ids_blake3: *hasher.finalize().as_bytes(),
            base_revision: doc.revision,
        }
    }
}

/// Compiled schema artifact stored inside [`SchemaCache`].
#[derive(Debug, Clone)]
pub struct CachedSchema {
    pub key: SchemaCacheKey,
    pub schema: Value,
    pub schema_blake3: [u8; 32],
}

/// Bounded FIFO grammar-schema cache with hit/miss/latency telemetry.
#[derive(Debug)]
pub struct SchemaCache {
    max_entries: usize,
    entries: HashMap<SchemaCacheKey, CachedSchema>,
    order: VecDeque<SchemaCacheKey>,
    pub hits: u64,
    pub misses: u64,
    pub last_compile_us: u64,
}

impl Default for SchemaCache {
    fn default() -> Self {
        Self::new(128)
    }
}

impl SchemaCache {
    pub fn new(max_entries: usize) -> Self {
        Self {
            max_entries: max_entries.max(1),
            entries: HashMap::new(),
            order: VecDeque::new(),
            hits: 0,
            misses: 0,
            last_compile_us: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Return a cached `llguidance`-validated schema or compile and cache it.
    pub fn get_or_compile(
        &mut self,
        doc: &TrackedDocument,
        tokenizer_hash: [u8; 32],
        allowed_kinds: &[&str],
        max_ops: usize,
    ) -> Result<CachedSchema, DeltaLockError> {
        let key = SchemaCacheKey::compute(doc, tokenizer_hash, allowed_kinds, max_ops);
        if let Some(hit) = self.entries.get(&key) {
            self.hits = self.hits.saturating_add(1);
            return Ok(hit.clone());
        }

        let start = Instant::now();
        let schema = build_patch_schema(doc, allowed_kinds, max_ops);
        validate_llguidance_subset(&schema)?;
        let serialized = serde_json::to_vec(&schema)
            .map_err(|e| DeltaLockError::InvalidJson(e.to_string()))?;
        let schema_blake3 = *blake3::hash(&serialized).as_bytes();
        self.last_compile_us = start.elapsed().as_micros() as u64;
        self.misses = self.misses.saturating_add(1);

        let entry = CachedSchema {
            key,
            schema,
            schema_blake3,
        };
        if self.entries.len() >= self.max_entries {
            if let Some(oldest) = self.order.pop_front() {
                self.entries.remove(&oldest);
            }
        }
        self.order.push_back(key);
        self.entries.insert(key, entry.clone());
        Ok(entry)
    }
}
