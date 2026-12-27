//! Deterministic batch verifier for `DocVault` SFT/DPO candidate JSONL datasets.
//!
//! Usage:
//!   cargo run --release -p linsang-docvault --example docvault_verify_dataset -- \
//!     <in.jsonl> <out_verified.jsonl> [stats.json]

use std::collections::BTreeMap;
use std::env;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::process;

use linsang_docvault::{parse_extracted_document, verify_document, DocVaultError};
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
struct CandidateRow {
    doc_type: String,
    target_json: String,
}

#[derive(Debug, Serialize)]
struct VerifyStats {
    suite: &'static str,
    total_rows: usize,
    passed_rows: usize,
    rejected_rows: usize,
    pass_rate: f64,
    by_doc_type_passed: BTreeMap<String, usize>,
    by_doc_type_rejected: BTreeMap<String, usize>,
    reject_reasons: BTreeMap<String, usize>,
}

fn inc(map: &mut BTreeMap<String, usize>, key: &str) {
    *map.entry(key.to_string()).or_insert(0) += 1;
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 || args.len() > 4 {
        eprintln!("usage: docvault_verify_dataset <in.jsonl> <out_verified.jsonl> [stats.json]");
        process::exit(2);
    }
    let in_path = &args[1];
    let out_path = &args[2];
    let stats_path = args.get(3);

    if let Some(parent) = std::path::Path::new(out_path).parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).unwrap_or_else(|e| {
                eprintln!("error: create dir {}: {e}", parent.display());
                process::exit(1);
            });
        }
    }

    let reader = BufReader::new(File::open(in_path).unwrap_or_else(|e| {
        eprintln!("error: open {in_path}: {e}");
        process::exit(1);
    }));
    let mut writer = BufWriter::new(File::create(out_path).unwrap_or_else(|e| {
        eprintln!("error: create {out_path}: {e}");
        process::exit(1);
    }));

    let mut total = 0usize;
    let mut passed = 0usize;
    let mut rejected = 0usize;
    let mut by_ok = BTreeMap::new();
    let mut by_bad = BTreeMap::new();
    let mut reject_reasons = BTreeMap::new();

    for (idx, line_res) in reader.lines().enumerate() {
        let line = line_res.unwrap_or_else(|e| {
            eprintln!("error: read line {}: {e}", idx + 1);
            process::exit(1);
        });
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        total += 1;
        let row: CandidateRow = match serde_json::from_str(trimmed) {
            Ok(r) => r,
            Err(_) => {
                rejected += 1;
                inc(&mut reject_reasons, "row_json_parse");
                continue;
            }
        };
        let parsed = parse_extracted_document(&row.target_json);
        let doc = match parsed {
            Ok(d) => d,
            Err(DocVaultError::DeltaLock(e)) => {
                rejected += 1;
                inc(&mut by_bad, &row.doc_type);
                let tag = if e.to_string().to_ascii_lowercase().contains("duplicate") {
                    "duplicate_key"
                } else {
                    "deltalock_reject"
                };
                inc(&mut reject_reasons, tag);
                continue;
            }
            Err(_) => {
                rejected += 1;
                inc(&mut by_bad, &row.doc_type);
                inc(&mut reject_reasons, "schema_or_json_parse");
                continue;
            }
        };
        if doc.doc_type() != row.doc_type {
            rejected += 1;
            inc(&mut by_bad, &row.doc_type);
            inc(&mut reject_reasons, "wrong_doc_type");
            continue;
        }
        let report = verify_document(&doc);
        if report.passed && report.math_consistent && (report.score - 1.0).abs() <= 1e-6 {
            passed += 1;
            inc(&mut by_ok, &row.doc_type);
            writeln!(writer, "{trimmed}").unwrap_or_else(|e| {
                eprintln!("error: write output: {e}");
                process::exit(1);
            });
        } else {
            rejected += 1;
            inc(&mut by_bad, &row.doc_type);
            let code = report
                .errors
                .first()
                .map(|i| i.code.as_str())
                .unwrap_or("score_lt_1");
            inc(&mut reject_reasons, code);
        }
    }
    writer.flush().unwrap_or_else(|e| {
        eprintln!("error: flush output: {e}");
        process::exit(1);
    });

    let stats = VerifyStats {
        suite: "docvault_dataset",
        total_rows: total,
        passed_rows: passed,
        rejected_rows: rejected,
        pass_rate: passed as f64 / total.max(1) as f64,
        by_doc_type_passed: by_ok,
        by_doc_type_rejected: by_bad,
        reject_reasons,
    };
    let json = serde_json::to_string_pretty(&stats).expect("serialize stats");
    if let Some(path) = stats_path {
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
