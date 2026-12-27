//! Deterministic batch verifier for `SiteForge` SFT/DPO candidate JSONL datasets.
//!
//! Usage:
//!   cargo run --release -p linsang-siteforge --example siteforge_verify_dataset -- \
//!     <in.jsonl> <out_verified.jsonl> [stats.json]

use std::collections::{BTreeMap, HashSet};
use std::env;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::process;

use linsang_deltalock::validate_no_duplicate_keys;
use linsang_siteforge::{compile_site, verify_site, SiteDocument};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Deserialize)]
struct CandidateRow {
    mode: String,
    target_json: String,
    #[serde(default)]
    base_doc: Option<Value>,
    #[serde(default)]
    required_blocks: Vec<String>,
}

#[derive(Debug, Serialize)]
struct VerifyStats {
    suite: &'static str,
    total_rows: usize,
    passed_rows: usize,
    rejected_rows: usize,
    pass_rate: f64,
    generate_passed: usize,
    generate_rejected: usize,
    patch_passed: usize,
    patch_rejected: usize,
    block_kind_counts: BTreeMap<String, usize>,
    patch_op_counts: BTreeMap<String, usize>,
    reject_reasons: BTreeMap<String, usize>,
}

fn inc(map: &mut BTreeMap<String, usize>, key: &str) {
    *map.entry(key.to_string()).or_insert(0) += 1;
}

fn verify_row(
    row: &CandidateRow,
    block_counts: &mut BTreeMap<String, usize>,
    op_counts: &mut BTreeMap<String, usize>,
) -> Result<(), String> {
    if row.mode == "generate" {
        validate_no_duplicate_keys(&row.target_json, 32, 256 * 1024)
            .map_err(|e| format!("gen_strict_json:{e}"))?;
        let doc: SiteDocument = serde_json::from_str(&row.target_json)
            .map_err(|e| format!("gen_parse:{e}"))?;
        compile_site(&doc).map_err(|e| format!("gen_compile:{e}"))?;
        let report = verify_site(&doc);
        if !report.passed || (report.score - 1.0).abs() > 1e-6 {
            let code = report
                .errors
                .first()
                .map(|i| i.code.as_str())
                .unwrap_or("score_lt_1");
            return Err(format!("gen_verify:{code}"));
        }
        let present: HashSet<&str> =
            doc.blocks.iter().map(|b| b.block.kind().as_str()).collect();
        for req in &row.required_blocks {
            if !present.contains(req.as_str()) {
                return Err(format!("gen_missing_required:{req}"));
            }
        }
        for kind in present {
            inc(block_counts, kind);
        }
        Ok(())
    } else if row.mode == "patch" {
        let base_val = row
            .base_doc
            .as_ref()
            .ok_or_else(|| "patch_missing_base_doc".to_string())?;
        let base_doc: SiteDocument = serde_json::from_value(base_val.clone())
            .map_err(|e| format!("patch_base_parse:{e}"))?;
        let base_report = verify_site(&base_doc);
        if !base_report.passed {
            let code = base_report
                .errors
                .first()
                .map(|i| i.code.as_str())
                .unwrap_or("base_invalid");
            return Err(format!("patch_base_verify:{code}"));
        }
        let updated = base_doc
            .apply_patch_json(&row.target_json, None)
            .map_err(|e| {
                let s = e.to_string().to_ascii_lowercase();
                if s.contains("duplicate") {
                    "patch_duplicate_key".to_string()
                } else if s.contains("revision") {
                    "patch_revision_mismatch".to_string()
                } else {
                    "patch_apply_error".to_string()
                }
            })?;
        if updated.revision != base_doc.revision.saturating_add(1) {
            return Err("patch_bad_revision_bump".to_string());
        }
        let report = verify_site(&updated);
        if !report.passed || (report.score - 1.0).abs() > 1e-6 {
            let code = report
                .errors
                .first()
                .map(|i| i.code.as_str())
                .unwrap_or("score_lt_1");
            return Err(format!("patch_post_verify:{code}"));
        }
        if let Ok(val) = serde_json::from_str::<Value>(&row.target_json) {
            if let Some(ops) = val.get("ops").and_then(Value::as_array) {
                for op in ops {
                    if let Some(kind) = op.get("op").and_then(Value::as_str) {
                        inc(op_counts, kind);
                    }
                }
            }
        }
        Ok(())
    } else {
        Err(format!("unknown_mode:{}", row.mode))
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 || args.len() > 4 {
        eprintln!("usage: siteforge_verify_dataset <in.jsonl> <out_verified.jsonl> [stats.json]");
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
    let mut gen_ok = 0usize;
    let mut gen_bad = 0usize;
    let mut pat_ok = 0usize;
    let mut pat_bad = 0usize;
    let mut block_counts = BTreeMap::new();
    let mut op_counts = BTreeMap::new();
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
        let is_gen = row.mode == "generate";
        match verify_row(&row, &mut block_counts, &mut op_counts) {
            Ok(()) => {
                passed += 1;
                if is_gen {
                    gen_ok += 1;
                } else {
                    pat_ok += 1;
                }
                writeln!(writer, "{trimmed}").unwrap_or_else(|e| {
                    eprintln!("error: write output: {e}");
                    process::exit(1);
                });
            }
            Err(reason) => {
                rejected += 1;
                if is_gen {
                    gen_bad += 1;
                } else {
                    pat_bad += 1;
                }
                let tag = reason.split(':').take(2).collect::<Vec<_>>().join(":");
                inc(&mut reject_reasons, &tag);
            }
        }
    }
    writer.flush().unwrap_or_else(|e| {
        eprintln!("error: flush output: {e}");
        process::exit(1);
    });

    let stats = VerifyStats {
        suite: "siteforge_dataset",
        total_rows: total,
        passed_rows: passed,
        rejected_rows: rejected,
        pass_rate: passed as f64 / total.max(1) as f64,
        generate_passed: gen_ok,
        generate_rejected: gen_bad,
        patch_passed: pat_ok,
        patch_rejected: pat_bad,
        block_kind_counts: block_counts,
        patch_op_counts: op_counts,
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
