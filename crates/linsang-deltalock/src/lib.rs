//! `linsang-deltalock` — sequential transactional patch engine, duplicate-key-rejecting
//! JSON validator, and pinned `llguidance`-subset schema cache.

pub mod patch;
pub mod schema;
pub mod strict_json;

use thiserror::Error;

pub use patch::{
    validate_node_id, DocNode, PatchBatch, PatchHistory, PatchLimits, PatchOp, RetryPolicy,
    TrackedDocument, MAX_MICRO_REPAIR_RETRIES,
};
pub use schema::{
    build_patch_schema, validate_llguidance_subset, CachedSchema, SchemaCache, SchemaCacheKey,
    LLGUIDANCE_FORBIDDEN_KEYWORDS,
};
pub use strict_json::validate_no_duplicate_keys;

/// Errors produced by [`TrackedDocument`], [`strict_json`], and [`SchemaCache`].
#[derive(Debug, Error, PartialEq, Eq)]
pub enum DeltaLockError {
    #[error("payload size {bytes} exceeds limit {max}")]
    PayloadTooLarge { bytes: usize, max: usize },
    #[error("JSON nesting exceeded max depth {0}")]
    MaxDepthExceeded(usize),
    #[error("invalid JSON: {0}")]
    InvalidJson(String),
    #[error("duplicate JSON object key: {0}")]
    DuplicateKey(String),
    #[error("revision mismatch: expected {expected}, got {actual}")]
    RevisionMismatch { expected: u64, actual: u64 },
    #[error("missing target node id: {0}")]
    MissingTarget(String),
    #[error("duplicate node id: {0}")]
    DuplicateNodeId(String),
    #[error("invalid node id: {0}")]
    InvalidNodeId(String),
    #[error("invalid patch operation: {0}")]
    InvalidOperation(String),
    #[error("unsupported JSON Schema keyword for pinned llguidance subset: {0}")]
    UnsupportedSchemaKeyword(String),
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Map};

    fn sample_doc() -> TrackedDocument {
        let mut hero_props = Map::new();
        hero_props.insert("headline".into(), json!("Local AI in one gigabyte"));
        let mut footer_props = Map::new();
        footer_props.insert("copyright".into(), json!("Twarga AI Labs"));
        TrackedDocument {
            schema_version: 1,
            revision: 0,
            nodes: vec![
                DocNode {
                    id: "blk_hero_01".into(),
                    kind: "hero_split".into(),
                    props: hero_props,
                },
                DocNode {
                    id: "blk_footer_01".into(),
                    kind: "footer_minimal".into(),
                    props: footer_props,
                },
            ],
            meta: Map::new(),
        }
    }

    #[test]
    fn rejects_duplicate_keys_including_nested_and_unicode_escaped() {
        let limits = PatchLimits::default();
        assert_eq!(
            validate_no_duplicate_keys(r#"{"a":1,"a":2}"#, limits.max_json_depth, limits.max_json_bytes),
            Err(DeltaLockError::DuplicateKey("a".into()))
        );
        assert_eq!(
            validate_no_duplicate_keys(
                r#"{"outer":{"x":true,"x":false}}"#,
                limits.max_json_depth,
                limits.max_json_bytes
            ),
            Err(DeltaLockError::DuplicateKey("x".into()))
        );
        // \u006fp decodes to "op" — must be caught as duplicate key!
        assert_eq!(
            validate_no_duplicate_keys(
                r#"{"\u006fp":"remove","op":"update"}"#,
                limits.max_json_depth,
                limits.max_json_bytes
            ),
            Err(DeltaLockError::DuplicateKey("op".into()))
        );
    }

    #[test]
    fn rejects_unknown_fields_and_revision_mismatch() {
        let doc = sample_doc();
        let limits = PatchLimits::default();
        let bad_field = r#"{"base_revision":0,"extra":1,"ops":[{"op":"remove","target_id":"blk_hero_01"}]}"#;
        assert!(matches!(
            doc.apply_batch_json(bad_field, &limits),
            Err(DeltaLockError::InvalidJson(_))
        ));

        let stale = r#"{"base_revision":99,"ops":[{"op":"remove","target_id":"blk_hero_01"}]}"#;
        assert_eq!(
            doc.apply_batch_json(stale, &limits),
            Err(DeltaLockError::RevisionMismatch {
                expected: 0,
                actual: 99
            })
        );
    }

    #[test]
    fn validates_sequentially_remove_then_update_fails_insert_then_update_succeeds() {
        let doc = sample_doc();
        let limits = PatchLimits::default();
        let original_hash = doc.content_blake3();

        let remove_then_update = r#"{
            "base_revision": 0,
            "ops": [
                {"op": "remove", "target_id": "blk_hero_01"},
                {"op": "update", "target_id": "blk_hero_01", "fields": {"headline": "Nope"}}
            ]
        }"#;
        assert_eq!(
            doc.apply_batch_json(remove_then_update, &limits),
            Err(DeltaLockError::MissingTarget("blk_hero_01".into()))
        );
        assert_eq!(doc.content_blake3(), original_hash);

        let insert_then_update = r#"{
            "base_revision": 0,
            "ops": [
                {
                    "op": "insert_after",
                    "after_id": "blk_hero_01",
                    "node": {"id": "blk_cta_01", "kind": "cta_band", "props": {"title": "Draft"}}
                },
                {
                    "op": "update",
                    "target_id": "blk_cta_01",
                    "fields": {"title": "Download Linsang"}
                }
            ]
        }"#;
        let updated = doc
            .apply_batch_json(insert_then_update, &limits)
            .expect("insert then update succeeds");
        assert_eq!(updated.revision, 1);
        assert_eq!(updated.nodes.len(), 3);
        assert_eq!(
            updated.find_node("blk_cta_01").unwrap().props["title"],
            json!("Download Linsang")
        );
    }

    #[test]
    fn undo_redo_history_and_retry_policy_cap() {
        let mut history = PatchHistory::new(sample_doc(), 4, PatchLimits::default());
        assert!(!history.can_undo());
        assert!(!history.can_redo());

        history
            .commit_json(
                r#"{"base_revision":0,"ops":[{"op":"update","target_id":"blk_hero_01","fields":{"headline":"Rev 1"}}]}"#,
            )
            .expect("rev 1");
        assert_eq!(history.current().revision, 1);
        assert!(history.can_undo());

        let undone = history.undo().expect("undo");
        assert_eq!(undone.revision, 0);
        assert_eq!(
            undone.find_node("blk_hero_01").unwrap().props["headline"],
            json!("Local AI in one gigabyte")
        );
        let redone = history.redo().expect("redo");
        assert_eq!(redone.revision, 1);

        assert!(RetryPolicy::new(2).is_ok());
        assert!(RetryPolicy::new(3).is_err());
    }

    #[test]
    fn schema_cache_reuses_entries_and_enforces_llguidance_subset() {
        let doc = sample_doc();
        let tok_hash = *blake3::hash(b"lfm3-128k-v1").as_bytes();
        let mut cache = SchemaCache::new(8);
        let kinds = ["hero_split", "cta_band", "footer_minimal"];

        let first = cache
            .get_or_compile(&doc, tok_hash, &kinds, 8)
            .expect("compile schema");
        let second = cache
            .get_or_compile(&doc, tok_hash, &kinds, 8)
            .expect("cache hit");
        assert_eq!(first.schema_blake3, second.schema_blake3);
        assert_eq!(cache.misses, 1);
        assert_eq!(cache.hits, 1);
        assert!(validate_llguidance_subset(&first.schema).is_ok());

        for bad in [
            json!({"oneOf": []}),
            json!({"properties": {"x": {"not": {}}}}),
            json!({"patternProperties": {"^x": {}}}),
        ] {
            assert!(matches!(
                validate_llguidance_subset(&bad),
                Err(DeltaLockError::UnsupportedSchemaKeyword(_))
            ));
        }
    }

    #[test]
    fn rejects_oversized_payload_and_excessive_nesting() {
        let huge = format!("\"{}\"", "x".repeat(512));
        assert!(matches!(
            validate_no_duplicate_keys(&huge, 32, 64),
            Err(DeltaLockError::PayloadTooLarge { .. })
        ));
        let deep = format!("{}{}", "[".repeat(40), "]".repeat(40));
        assert_eq!(
            validate_no_duplicate_keys(&deep, 32, 1024),
            Err(DeltaLockError::MaxDepthExceeded(32))
        );
    }
}
