//! Sequential transactional patch engine with optimistic concurrency and bounded history.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::strict_json::validate_no_duplicate_keys;
use crate::DeltaLockError;

/// Hard ceiling on micro-repair retries per Astra architecture audit (§4.5).
pub const MAX_MICRO_REPAIR_RETRIES: usize = 2;

/// Bounded execution limits for applying a [`PatchBatch`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PatchLimits {
    pub max_ops_per_batch: usize,
    pub max_nodes: usize,
    pub max_string_bytes: usize,
    pub max_json_bytes: usize,
    pub max_json_depth: usize,
}

impl Default for PatchLimits {
    fn default() -> Self {
        Self {
            max_ops_per_batch: 16,
            max_nodes: 128,
            max_string_bytes: 8192,
            max_json_bytes: 256 * 1024,
            max_json_depth: 32,
        }
    }
}

/// Bounded retry policy enforcing `max_retries <= 2`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    max_retries: usize,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_retries: MAX_MICRO_REPAIR_RETRIES,
        }
    }
}

impl RetryPolicy {
    /// Construct a retry policy rejecting values above [`MAX_MICRO_REPAIR_RETRIES`].
    pub fn new(max_retries: usize) -> Result<Self, DeltaLockError> {
        if max_retries > MAX_MICRO_REPAIR_RETRIES {
            return Err(DeltaLockError::InvalidOperation(format!(
                "retry count {max_retries} exceeds hard cap {MAX_MICRO_REPAIR_RETRIES}"
            )));
        }
        Ok(Self { max_retries })
    }

    /// Return the validated retry limit (`<= 2`).
    pub fn max_retries(&self) -> usize {
        self.max_retries
    }
}

/// One stable-ID node inside a [`TrackedDocument`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocNode {
    pub id: String,
    pub kind: String,
    pub props: Map<String, Value>,
}

/// Structured revisioned document edited sequentially by [`PatchBatch`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrackedDocument {
    pub schema_version: u32,
    pub revision: u64,
    pub nodes: Vec<DocNode>,
    pub meta: Map<String, Value>,
}

/// Atomic batch of sequential operations guarded by `base_revision`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PatchBatch {
    pub base_revision: u64,
    pub ops: Vec<PatchOp>,
}

/// One sequential document mutation inside a [`PatchBatch`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum PatchOp {
    Update {
        target_id: String,
        fields: Map<String, Value>,
    },
    InsertAfter {
        after_id: Option<String>,
        node: DocNode,
    },
    Remove {
        target_id: String,
    },
    Move {
        target_id: String,
        after_id: Option<String>,
    },
    SetMeta {
        key: String,
        value: Value,
    },
}

/// Validate a stable node ID (`2..=48` ASCII chars `[a-z0-9_-]`, starting with `[a-z]`).
pub fn validate_node_id(id: &str) -> Result<(), DeltaLockError> {
    let bytes = id.as_bytes();
    if !(2..=48).contains(&bytes.len()) || !bytes[0].is_ascii_lowercase() {
        return Err(DeltaLockError::InvalidNodeId(id.to_string()));
    }
    if !bytes
        .iter()
        .all(|&b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
    {
        return Err(DeltaLockError::InvalidNodeId(id.to_string()));
    }
    Ok(())
}

fn validate_value_strings(
    value: &Value,
    max_bytes: usize,
    depth: usize,
    max_depth: usize,
) -> Result<(), DeltaLockError> {
    if depth > max_depth {
        return Err(DeltaLockError::MaxDepthExceeded(max_depth));
    }
    match value {
        Value::String(s) => {
            if s.len() > max_bytes {
                return Err(DeltaLockError::PayloadTooLarge {
                    bytes: s.len(),
                    max: max_bytes,
                });
            }
            Ok(())
        }
        Value::Array(items) => {
            for item in items {
                validate_value_strings(item, max_bytes, depth + 1, max_depth)?;
            }
            Ok(())
        }
        Value::Object(map) => {
            for (k, v) in map {
                if k.len() > max_bytes {
                    return Err(DeltaLockError::PayloadTooLarge {
                        bytes: k.len(),
                        max: max_bytes,
                    });
                }
                validate_value_strings(v, max_bytes, depth + 1, max_depth)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn hash_canonical_value(hasher: &mut blake3::Hasher, value: &Value) {
    match value {
        Value::Null => {
            hasher.update(b"N");
        }
        Value::Bool(b) => {
            hasher.update(if *b { b"T" } else { b"F" });
        }
        Value::Number(n) => {
            let s = n.to_string();
            hasher.update(b"I");
            hasher.update(&(s.len() as u64).to_le_bytes());
            hasher.update(s.as_bytes());
        }
        Value::String(s) => {
            hasher.update(b"S");
            hasher.update(&(s.len() as u64).to_le_bytes());
            hasher.update(s.as_bytes());
        }
        Value::Array(items) => {
            hasher.update(b"A");
            hasher.update(&(items.len() as u64).to_le_bytes());
            for item in items {
                hash_canonical_value(hasher, item);
            }
        }
        Value::Object(map) => {
            let mut keys: Vec<&str> = map.keys().map(String::as_str).collect();
            keys.sort_unstable();
            hasher.update(b"O");
            hasher.update(&(keys.len() as u64).to_le_bytes());
            for key in keys {
                hasher.update(&(key.len() as u64).to_le_bytes());
                hasher.update(key.as_bytes());
                hash_canonical_value(hasher, &map[key]);
            }
        }
    }
}

impl TrackedDocument {
    /// Look up a node by stable ID.
    pub fn find_node(&self, id: &str) -> Option<&DocNode> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// Borrow all node IDs in document order.
    pub fn node_ids(&self) -> Vec<&str> {
        self.nodes.iter().map(|n| n.id.as_str()).collect()
    }

    /// Sorted, deduplicated live node IDs used for canonical grammar cache keys.
    pub fn canonical_live_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.nodes.iter().map(|n| n.id.clone()).collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    /// Deterministic BLAKE3 digest over canonical document fields and sorted keys.
    pub fn content_blake3(&self) -> [u8; 32] {
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"linsang-deltalock-doc-v1");
        hasher.update(&self.schema_version.to_le_bytes());
        hasher.update(&self.revision.to_le_bytes());
        hasher.update(&(self.nodes.len() as u64).to_le_bytes());
        for node in &self.nodes {
            hasher.update(&(node.id.len() as u64).to_le_bytes());
            hasher.update(node.id.as_bytes());
            hasher.update(&(node.kind.len() as u64).to_le_bytes());
            hasher.update(node.kind.as_bytes());
            hash_canonical_value(&mut hasher, &Value::Object(node.props.clone()));
        }
        hash_canonical_value(&mut hasher, &Value::Object(self.meta.clone()));
        *hasher.finalize().as_bytes()
    }

    /// Validate and execute a [`PatchBatch`] sequentially on a cloned document.
    ///
    /// Original document is never mutated on error.
    pub fn apply_batch(
        &self,
        batch: &PatchBatch,
        limits: &PatchLimits,
    ) -> Result<TrackedDocument, DeltaLockError> {
        if batch.base_revision != self.revision {
            return Err(DeltaLockError::RevisionMismatch {
                expected: self.revision,
                actual: batch.base_revision,
            });
        }
        if batch.ops.is_empty() {
            return Err(DeltaLockError::InvalidOperation(
                "patch batch must contain at least one op".into(),
            ));
        }
        if batch.ops.len() > limits.max_ops_per_batch {
            return Err(DeltaLockError::InvalidOperation(format!(
                "op count {} exceeds max {}",
                batch.ops.len(),
                limits.max_ops_per_batch
            )));
        }

        let mut evolving = self.clone();

        for op in &batch.ops {
            match op {
                PatchOp::Update { target_id, fields } => {
                    if fields.is_empty() {
                        return Err(DeltaLockError::InvalidOperation(
                            "update op fields cannot be empty".into(),
                        ));
                    }
                    for (k, v) in fields {
                        if k.len() > limits.max_string_bytes {
                            return Err(DeltaLockError::PayloadTooLarge {
                                bytes: k.len(),
                                max: limits.max_string_bytes,
                            });
                        }
                        validate_value_strings(v, limits.max_string_bytes, 0, limits.max_json_depth)?;
                    }
                    let node = evolving
                        .nodes
                        .iter_mut()
                        .find(|n| n.id == *target_id)
                        .ok_or_else(|| DeltaLockError::MissingTarget(target_id.clone()))?;
                    for (k, v) in fields {
                        node.props.insert(k.clone(), v.clone());
                    }
                }
                PatchOp::InsertAfter { after_id, node } => {
                    validate_node_id(&node.id)?;
                    if node.kind.is_empty() || node.kind.len() > 64 {
                        return Err(DeltaLockError::InvalidOperation(
                            "node kind must be 1..=64 bytes".into(),
                        ));
                    }
                    validate_value_strings(
                        &Value::Object(node.props.clone()),
                        limits.max_string_bytes,
                        0,
                        limits.max_json_depth,
                    )?;
                    if evolving.nodes.len() >= limits.max_nodes {
                        return Err(DeltaLockError::InvalidOperation(format!(
                            "node count would exceed max {}",
                            limits.max_nodes
                        )));
                    }
                    if evolving.nodes.iter().any(|n| n.id == node.id) {
                        return Err(DeltaLockError::DuplicateNodeId(node.id.clone()));
                    }
                    let insert_idx = match after_id {
                        None => 0,
                        Some(anchor) => {
                            let pos = evolving
                                .nodes
                                .iter()
                                .position(|n| n.id == *anchor)
                                .ok_or_else(|| DeltaLockError::MissingTarget(anchor.clone()))?;
                            pos + 1
                        }
                    };
                    evolving.nodes.insert(insert_idx, node.clone());
                }
                PatchOp::Remove { target_id } => {
                    let pos = evolving
                        .nodes
                        .iter()
                        .position(|n| n.id == *target_id)
                        .ok_or_else(|| DeltaLockError::MissingTarget(target_id.clone()))?;
                    evolving.nodes.remove(pos);
                }
                PatchOp::Move {
                    target_id,
                    after_id,
                } => {
                    if after_id.as_deref() == Some(target_id.as_str()) {
                        return Err(DeltaLockError::InvalidOperation(
                            "cannot move a node after itself".into(),
                        ));
                    }
                    let from_pos = evolving
                        .nodes
                        .iter()
                        .position(|n| n.id == *target_id)
                        .ok_or_else(|| DeltaLockError::MissingTarget(target_id.clone()))?;
                    let node = evolving.nodes.remove(from_pos);
                    let insert_idx = match after_id {
                        None => 0,
                        Some(anchor) => {
                            let pos = evolving
                                .nodes
                                .iter()
                                .position(|n| n.id == *anchor)
                                .ok_or_else(|| DeltaLockError::MissingTarget(anchor.clone()))?;
                            pos + 1
                        }
                    };
                    evolving.nodes.insert(insert_idx, node);
                }
                PatchOp::SetMeta { key, value } => {
                    if key.is_empty() || key.len() > 64 {
                        return Err(DeltaLockError::InvalidOperation(
                            "meta key must be 1..=64 bytes".into(),
                        ));
                    }
                    validate_value_strings(
                        value,
                        limits.max_string_bytes,
                        0,
                        limits.max_json_depth,
                    )?;
                    evolving.meta.insert(key.clone(), value.clone());
                }
            }
        }

        evolving.revision = self
            .revision
            .checked_add(1)
            .ok_or_else(|| DeltaLockError::InvalidOperation("revision overflow".into()))?;
        Ok(evolving)
    }

    /// Strictly validate raw JSON (duplicate keys, depth, size) then apply sequentially.
    pub fn apply_batch_json(
        &self,
        raw_json: &str,
        limits: &PatchLimits,
    ) -> Result<TrackedDocument, DeltaLockError> {
        validate_no_duplicate_keys(raw_json, limits.max_json_depth, limits.max_json_bytes)?;
        let batch: PatchBatch = serde_json::from_str(raw_json)
            .map_err(|e| DeltaLockError::InvalidJson(e.to_string()))?;
        self.apply_batch(&batch, limits)
    }
}

/// Bounded undo/redo history wrapping a [`TrackedDocument`].
#[derive(Debug, Clone)]
pub struct PatchHistory {
    snapshots: Vec<TrackedDocument>,
    cursor: usize,
    max_history: usize,
    limits: PatchLimits,
}

impl PatchHistory {
    pub fn new(initial: TrackedDocument, max_history: usize, limits: PatchLimits) -> Self {
        Self {
            snapshots: vec![initial],
            cursor: 0,
            max_history: max_history.max(1),
            limits,
        }
    }

    pub fn current(&self) -> &TrackedDocument {
        &self.snapshots[self.cursor]
    }

    pub fn can_undo(&self) -> bool {
        self.cursor > 0
    }

    pub fn can_redo(&self) -> bool {
        self.cursor + 1 < self.snapshots.len()
    }

    pub fn commit(&mut self, batch: &PatchBatch) -> Result<&TrackedDocument, DeltaLockError> {
        let next = self.current().apply_batch(batch, &self.limits)?;
        self.push_snapshot(next);
        Ok(self.current())
    }

    pub fn commit_json(&mut self, raw_json: &str) -> Result<&TrackedDocument, DeltaLockError> {
        let next = self.current().apply_batch_json(raw_json, &self.limits)?;
        self.push_snapshot(next);
        Ok(self.current())
    }

    fn push_snapshot(&mut self, next: TrackedDocument) {
        self.snapshots.truncate(self.cursor + 1);
        self.snapshots.push(next);
        if self.snapshots.len() > self.max_history {
            let overflow = self.snapshots.len() - self.max_history;
            self.snapshots.drain(0..overflow);
        }
        self.cursor = self.snapshots.len() - 1;
    }

    pub fn undo(&mut self) -> Option<&TrackedDocument> {
        if self.cursor == 0 {
            return None;
        }
        self.cursor -= 1;
        Some(self.current())
    }

    pub fn redo(&mut self) -> Option<&TrackedDocument> {
        if self.cursor + 1 >= self.snapshots.len() {
            return None;
        }
        self.cursor += 1;
        Some(self.current())
    }
}
