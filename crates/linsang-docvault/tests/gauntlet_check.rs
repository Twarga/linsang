use std::fs;
use std::path::PathBuf;

use linsang_docvault::{parse_extracted_document, score_against_ground_truth, verify_document};
use serde::Deserialize;

#[derive(Deserialize)]
struct GauntletEntry {
    id: String,
    ground_truth: serde_json::Value,
}

#[test]
fn all_200_docvault_gauntlet_records_pass_verifier_and_score_perfect() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../evals/docvault_gauntlet_200.jsonl");
    let raw = fs::read_to_string(&path).expect("read docvault_gauntlet_200.jsonl");
    let lines: Vec<&str> = raw.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(lines.len(), 200, "expected exactly 200 locked gauntlet records");

    for line in lines {
        let entry: GauntletEntry = serde_json::from_str(line).expect("parse gauntlet line");
        let gt_str = serde_json::to_string(&entry.ground_truth).expect("serialize gt");
        let doc = parse_extracted_document(&gt_str)
            .unwrap_or_else(|e| panic!("{} failed parse_extracted_document: {e}", entry.id));
        let report = verify_document(&doc);
        assert!(
            report.passed && report.math_consistent && (report.score - 1.0).abs() < f32::EPSILON,
            "{} failed DocVerifier: {:?}",
            entry.id,
            report.errors
        );
        let score = score_against_ground_truth(&doc, &doc);
        assert!(
            (score.composite_score - 1.0).abs() < f32::EPSILON,
            "{} failed self-score: {score:?}",
            entry.id
        );
    }
}
