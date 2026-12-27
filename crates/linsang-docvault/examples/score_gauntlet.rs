//! Deterministic CLI scorer for the locked `DocVault 200` eval gauntlet.
//!
//! Usage:
//!   cargo run -p linsang-docvault --example score_gauntlet -- \
//!     evals/docvault_gauntlet_200.jsonl preds.jsonl [out_summary.json]

use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs;
use std::process;

use linsang_docvault::{
    parse_extracted_document, score_against_ground_truth, verify_document, DocVaultError,
    ExtractedDocument,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
struct GauntletRow {
    id: String,
    doc_type: String,
    ground_truth: ExtractedDocument,
}

#[derive(Debug, Deserialize)]
struct PredRow {
    id: String,
    raw_output: String,
    #[serde(default)]
    latency_ms: Option<f64>,
    #[serde(default)]
    output_tokens: Option<u64>,
}

#[derive(Debug, Default)]
struct Bucket {
    count: usize,
    missing_count: usize,
    parse_valid_count: usize,
    duplicate_key_errors: usize,
    verifier_pass_count: usize,
    math_consistent_count: usize,
    exact_type_match_count: usize,
    field_accuracy_sum: f64,
    line_item_f1_sum: f64,
    composite_score_sum: f64,
    latency_ms_sum: f64,
    latency_samples: usize,
    tokens_sum: u64,
    tokens_samples: usize,
    error_codes: BTreeMap<String, usize>,
}

#[derive(Debug, Serialize)]
struct BucketSummary {
    count: usize,
    missing_count: usize,
    parse_valid_count: usize,
    parse_valid_rate: f64,
    duplicate_key_errors: usize,
    verifier_pass_count: usize,
    verifier_pass_rate: f64,
    math_consistent_count: usize,
    math_consistent_rate: f64,
    exact_type_match_count: usize,
    exact_type_match_rate: f64,
    mean_field_accuracy: f64,
    mean_line_item_f1: f64,
    mean_composite_score: f64,
    mean_latency_ms: Option<f64>,
    mean_output_tokens: Option<f64>,
    error_codes: BTreeMap<String, usize>,
}

#[derive(Debug, Serialize)]
struct GauntletSummary {
    suite: &'static str,
    gauntlet_path: String,
    preds_path: String,
    overall: BucketSummary,
    by_doc_type: BTreeMap<String, BucketSummary>,
}

impl Bucket {
    fn summarize(&self) -> BucketSummary {
        let denom = self.count.max(1) as f64;
        BucketSummary {
            count: self.count,
            missing_count: self.missing_count,
            parse_valid_count: self.parse_valid_count,
            parse_valid_rate: self.parse_valid_count as f64 / denom,
            duplicate_key_errors: self.duplicate_key_errors,
            verifier_pass_count: self.verifier_pass_count,
            verifier_pass_rate: self.verifier_pass_count as f64 / denom,
            math_consistent_count: self.math_consistent_count,
            math_consistent_rate: self.math_consistent_count as f64 / denom,
            exact_type_match_count: self.exact_type_match_count,
            exact_type_match_rate: self.exact_type_match_count as f64 / denom,
            mean_field_accuracy: self.field_accuracy_sum / denom,
            mean_line_item_f1: self.line_item_f1_sum / denom,
            mean_composite_score: self.composite_score_sum / denom,
            mean_latency_ms: (self.latency_samples > 0)
                .then(|| self.latency_ms_sum / self.latency_samples as f64),
            mean_output_tokens: (self.tokens_samples > 0)
                .then(|| self.tokens_sum as f64 / self.tokens_samples as f64),
            error_codes: self.error_codes.clone(),
        }
    }
}

fn extract_json_object(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(fence_pos) = trimmed.find("```") {
        let after_open = &trimmed[fence_pos + 3..];
        let body = if let Some(nl) = after_open.find('\n') {
            let tag = after_open[..nl].trim();
            if tag.is_empty() || tag.eq_ignore_ascii_case("json") {
                &after_open[nl + 1..]
            } else {
                after_open
            }
        } else {
            after_open
        };
        if let Some(end_pos) = body.find("```") {
            let inner = body[..end_pos].trim();
            if let (Some(s), Some(e)) = (inner.find('{'), inner.rfind('}')) {
                if s <= e {
                    return &inner[s..=e];
                }
            }
            return inner;
        }
    }
    if let (Some(s), Some(e)) = (trimmed.find('{'), trimmed.rfind('}')) {
        if s <= e {
            return &trimmed[s..=e];
        }
    }
    trimmed
}

fn read_jsonl<T: for<'de> Deserialize<'de>>(path: &str) -> Result<Vec<T>, String> {
    let content = fs::read_to_string(path).map_err(|e| format!("read {path}: {e}"))?;
    let mut rows = Vec::new();
    for (idx, line) in content.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let row: T = serde_json::from_str(trimmed)
            .map_err(|e| format!("{path}:{}: {e}", idx + 1))?;
        rows.push(row);
    }
    Ok(rows)
}

fn record_error(bucket: &mut Bucket, code: &str) {
    *bucket.error_codes.entry(code.to_string()).or_insert(0) += 1;
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 || args.len() > 4 {
        eprintln!("usage: score_gauntlet <gauntlet_200.jsonl> <preds.jsonl> [out_summary.json]");
        process::exit(2);
    }
    let gauntlet_path = &args[1];
    let preds_path = &args[2];
    let out_path = args.get(3);

    let gauntlet: Vec<GauntletRow> = read_jsonl(gauntlet_path).unwrap_or_else(|e| {
        eprintln!("error: {e}");
        process::exit(1);
    });
    let preds_list: Vec<PredRow> = read_jsonl(preds_path).unwrap_or_else(|e| {
        eprintln!("error: {e}");
        process::exit(1);
    });

    let mut preds_by_id: HashMap<String, PredRow> = HashMap::with_capacity(preds_list.len());
    for row in preds_list {
        preds_by_id.insert(row.id.clone(), row);
    }

    let mut overall = Bucket::default();
    let mut by_type: BTreeMap<String, Bucket> = BTreeMap::new();

    for item in &gauntlet {
        let type_bucket = by_type.entry(item.doc_type.clone()).or_default();
        overall.count += 1;
        type_bucket.count += 1;

        let Some(pred) = preds_by_id.get(&item.id) else {
            overall.missing_count += 1;
            type_bucket.missing_count += 1;
            record_error(&mut overall, "missing_prediction");
            record_error(type_bucket, "missing_prediction");
            continue;
        };

        if let Some(ms) = pred.latency_ms {
            overall.latency_ms_sum += ms;
            overall.latency_samples += 1;
            type_bucket.latency_ms_sum += ms;
            type_bucket.latency_samples += 1;
        }
        if let Some(toks) = pred.output_tokens {
            overall.tokens_sum += toks;
            overall.tokens_samples += 1;
            type_bucket.tokens_sum += toks;
            type_bucket.tokens_samples += 1;
        }

        let candidate = extract_json_object(&pred.raw_output);
        match parse_extracted_document(candidate) {
            Err(DocVaultError::DeltaLock(err)) => {
                let msg = err.to_string();
                let is_dup = msg.to_ascii_lowercase().contains("duplicate");
                if is_dup {
                    overall.duplicate_key_errors += 1;
                    type_bucket.duplicate_key_errors += 1;
                    record_error(&mut overall, "duplicate_key");
                    record_error(type_bucket, "duplicate_key");
                } else {
                    record_error(&mut overall, "deltalock_reject");
                    record_error(type_bucket, "deltalock_reject");
                }
            }
            Err(_) => {
                record_error(&mut overall, "schema_or_json_parse");
                record_error(type_bucket, "schema_or_json_parse");
            }
            Ok(doc) => {
                overall.parse_valid_count += 1;
                type_bucket.parse_valid_count += 1;

                let report = verify_document(&doc);
                if report.passed {
                    overall.verifier_pass_count += 1;
                    type_bucket.verifier_pass_count += 1;
                } else {
                    for issue in &report.errors {
                        record_error(&mut overall, &issue.code);
                        record_error(type_bucket, &issue.code);
                    }
                }
                if report.math_consistent {
                    overall.math_consistent_count += 1;
                    type_bucket.math_consistent_count += 1;
                }

                let score = score_against_ground_truth(&doc, &item.ground_truth);
                if score.exact_type_match {
                    overall.exact_type_match_count += 1;
                    type_bucket.exact_type_match_count += 1;
                } else {
                    record_error(&mut overall, "wrong_doc_type");
                    record_error(type_bucket, "wrong_doc_type");
                }
                overall.field_accuracy_sum += f64::from(score.field_accuracy);
                overall.line_item_f1_sum += f64::from(score.line_item_f1);
                overall.composite_score_sum += f64::from(score.composite_score);
                type_bucket.field_accuracy_sum += f64::from(score.field_accuracy);
                type_bucket.line_item_f1_sum += f64::from(score.line_item_f1);
                type_bucket.composite_score_sum += f64::from(score.composite_score);
            }
        }
    }

    let preds_display = std::path::Path::new(preds_path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(preds_path)
        .to_string();
    let summary = GauntletSummary {
        suite: "docvault_gauntlet_200",
        gauntlet_path: gauntlet_path.clone(),
        preds_path: preds_display,
        overall: overall.summarize(),
        by_doc_type: by_type
            .into_iter()
            .map(|(k, b)| (k, b.summarize()))
            .collect(),
    };

    let json = serde_json::to_string_pretty(&summary).expect("serialize summary");
    if let Some(path) = out_path {
        if let Some(parent) = std::path::Path::new(path).parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).unwrap_or_else(|e| {
                    eprintln!("error: create dir {}: {e}", parent.display());
                    process::exit(1);
                });
            }
        }
        fs::write(path, format!("{json}\n")).unwrap_or_else(|e| {
            eprintln!("error: write {path}: {e}");
            process::exit(1);
        });
    }
    println!("{json}");
}
