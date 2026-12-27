//! Deterministic CLI scorer for the locked `SiteForge 50` eval gauntlet.
//!
//! Usage:
//!   cargo run -p linsang-siteforge --example score_gauntlet -- \
//!     evals/siteforge_gauntlet_50.jsonl preds.jsonl [out_summary.json]

use std::collections::{BTreeMap, HashMap, HashSet};
use std::env;
use std::fs;
use std::process;

use linsang_deltalock::validate_no_duplicate_keys;
use linsang_siteforge::{
    compile_site, verify_site, BenchmarkRow, BlockSpec, DiagramNode, FaqItem, FeatureItem,
    FontPairing, NavLink, SiteBlock, SiteDocument, SiteTheme, ThemeMode, ThemeRamp,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Deserialize)]
struct ThemeTarget {
    ramp: ThemeRamp,
    mode: ThemeMode,
    accent_hex: String,
    font_pairing: FontPairing,
}

#[derive(Debug, Deserialize)]
struct GauntletRow {
    id: String,
    mode: String,
    #[serde(default)]
    required_blocks: Vec<String>,
    #[serde(default)]
    theme_target: Option<ThemeTarget>,
    #[serde(default)]
    base_revision: u64,
    #[serde(default)]
    starting_live_ids: Vec<String>,
    #[serde(default)]
    expected_op: Option<String>,
    #[serde(default)]
    target_id: Option<String>,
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
struct GenerateBucket {
    count: usize,
    missing_count: usize,
    parse_valid_count: usize,
    duplicate_key_errors: usize,
    compile_ok_count: usize,
    verifier_pass_count: usize,
    required_blocks_all_count: usize,
    required_blocks_coverage_sum: f64,
    theme_match_count: usize,
    score_sum: f64,
    latency_ms_sum: f64,
    latency_samples: usize,
    tokens_sum: u64,
    tokens_samples: usize,
    error_codes: BTreeMap<String, usize>,
}

#[derive(Debug, Serialize)]
struct GenerateSummary {
    count: usize,
    missing_count: usize,
    parse_valid_count: usize,
    parse_valid_rate: f64,
    duplicate_key_errors: usize,
    compile_ok_count: usize,
    compile_ok_rate: f64,
    verifier_pass_count: usize,
    verifier_pass_rate: f64,
    required_blocks_all_count: usize,
    required_blocks_all_rate: f64,
    mean_required_blocks_coverage: f64,
    theme_match_count: usize,
    theme_match_rate: f64,
    mean_verifier_score: f64,
    mean_latency_ms: Option<f64>,
    mean_output_tokens: Option<f64>,
    error_codes: BTreeMap<String, usize>,
}

#[derive(Debug, Default)]
struct PatchBucket {
    count: usize,
    missing_count: usize,
    parse_valid_count: usize,
    duplicate_key_errors: usize,
    apply_ok_count: usize,
    expected_op_match_count: usize,
    untouched_ids_preserved_count: usize,
    post_patch_verifier_pass_count: usize,
    post_patch_score_sum: f64,
    latency_ms_sum: f64,
    latency_samples: usize,
    tokens_sum: u64,
    tokens_samples: usize,
    error_codes: BTreeMap<String, usize>,
}

#[derive(Debug, Serialize)]
struct PatchSummary {
    count: usize,
    missing_count: usize,
    parse_valid_count: usize,
    parse_valid_rate: f64,
    duplicate_key_errors: usize,
    apply_ok_count: usize,
    apply_ok_rate: f64,
    expected_op_match_count: usize,
    expected_op_match_rate: f64,
    untouched_ids_preserved_count: usize,
    untouched_ids_preserved_rate: f64,
    post_patch_verifier_pass_count: usize,
    post_patch_verifier_pass_rate: f64,
    mean_post_patch_verifier_score: f64,
    mean_latency_ms: Option<f64>,
    mean_output_tokens: Option<f64>,
    error_codes: BTreeMap<String, usize>,
}

#[derive(Debug, Serialize)]
struct SiteForgeSummary {
    suite: &'static str,
    gauntlet_path: String,
    preds_path: String,
    total_count: usize,
    overall_verifier_pass_count: usize,
    overall_verifier_pass_rate: f64,
    overall_mean_verifier_score: f64,
    generate: GenerateSummary,
    patch: PatchSummary,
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

fn inc(map: &mut BTreeMap<String, usize>, key: &str) {
    *map.entry(key.to_string()).or_insert(0) += 1;
}

/// Deterministic valid `SiteDocument` containing all standard patch-gauntlet section IDs.
fn build_patch_base_doc(base_revision: u64, starting_live_ids: &[String]) -> SiteDocument {
    let blocks_by_id: HashMap<&str, BlockSpec> = HashMap::from([
        (
            "blk_nav_01",
            BlockSpec::NavQuiet {
                brand: "Linsang".into(),
                links: vec![
                    NavLink {
                        label: "Architecture".into(),
                        href: "#blk_arch_01".into(),
                    },
                    NavLink {
                        label: "Benchmarks".into(),
                        href: "#blk_bench_01".into(),
                    },
                    NavLink {
                        label: "Reference".into(),
                        href: "#blk_faq_01".into(),
                    },
                ],
                action: Some(NavLink {
                    label: "Download".into(),
                    href: "#blk_cta_01".into(),
                }),
            },
        ),
        (
            "blk_hero_01",
            BlockSpec::HeroEditorial {
                eyebrow: "Twarga AI Labs · v1.0 preview".into(),
                headline: "One compact local AI brain paired with snap-on verified lenses".into(),
                subhead: "Run private workflows offline on standard laptops with deterministic Rust guardrails.".into(),
                primary_cta: NavLink {
                    label: "Inspect architecture".into(),
                    href: "#blk_arch_01".into(),
                },
                secondary_cta: Some(NavLink {
                    label: "View source".into(),
                    href: "https://github.com/Twarga/linsang".into(),
                }),
                caption: "Windows, Linux, and macOS · MIT OR Apache-2.0".into(),
            },
        ),
        (
            "blk_logos_01",
            BlockSpec::LogoBar {
                caption: "Core stack".into(),
                names: vec![
                    "Rust".into(),
                    "BLAKE3".into(),
                    "Zstd".into(),
                    "llguidance".into(),
                ],
            },
        ),
        (
            "blk_grid_01",
            BlockSpec::FeatureGrid {
                title: "Snap-on capabilities".into(),
                subhead: "Load only the cartridge needed for the current workflow.".into(),
                items: vec![
                    FeatureItem {
                        title: "Skill lenses".into(),
                        body: "Compact LoRA adapters paired with strict schemas.".into(),
                        icon: "bolt".into(),
                    },
                    FeatureItem {
                        title: "Knowledge packs".into(),
                        body: "Memory-mapped offline passages with zero idle RAM.".into(),
                        icon: "file".into(),
                    },
                    FeatureItem {
                        title: "Deterministic checks".into(),
                        body: "Rust verifiers catch math, date, and layout faults.".into(),
                        icon: "shield".into(),
                    },
                ],
            },
        ),
        (
            "blk_arch_01",
            BlockSpec::ArchitectureDiagram {
                title: "Runtime pipeline".into(),
                subhead: "Every step runs locally without external API calls.".into(),
                nodes: vec![
                    DiagramNode {
                        meta: "01 · pack".into(),
                        title: "ZeroPack".into(),
                        detail: "Verified mmap container".into(),
                        highlight: false,
                    },
                    DiagramNode {
                        meta: "02 · model".into(),
                        title: "LFM3-1.7B".into(),
                        detail: "Base local weights".into(),
                        highlight: true,
                    },
                    DiagramNode {
                        meta: "03 · patch".into(),
                        title: "DeltaLock".into(),
                        detail: "Transactional edits".into(),
                        highlight: false,
                    },
                ],
                caption: "Speculative decoding stays disabled unless benchmarks prove speedup.".into(),
            },
        ),
        (
            "blk_bench_01",
            BlockSpec::BenchmarkTable {
                title: "Retrieval baseline".into(),
                subhead: "Deterministic 10,000-passage local benchmark.".into(),
                columns: vec!["Recall@20".into(), "MRR".into(), "p95 (us)".into()],
                rows: vec![
                    BenchmarkRow {
                        model: "BM25-only".into(),
                        values: vec!["100.00%".into(), "1.0000".into(), "11.7".into()],
                        highlight: true,
                    },
                    BenchmarkRow {
                        model: "BM25 + 1-bit RRF".into(),
                        values: vec!["100.00%".into(), "0.9750".into(), "78.2".into()],
                        highlight: false,
                    },
                ],
                footnote: "Measured on synthetic corpus.".into(),
            },
        ),
        (
            "blk_faq_01",
            BlockSpec::FaqAccordion {
                title: "Questions".into(),
                items: vec![FaqItem {
                    question: "Does this require a GPU?".into(),
                    answer: "No. Standard 64-bit laptop CPUs are supported first.".into(),
                }],
            },
        ),
        (
            "blk_cta_01",
            BlockSpec::CtaBand {
                headline: "Inspect the open specification".into(),
                body: "Read the container format and run the deterministic test suite offline.".into(),
                primary_cta: NavLink {
                    label: "Read docs".into(),
                    href: "https://github.com/Twarga/linsang".into(),
                },
                secondary_cta: None,
            },
        ),
        (
            "blk_footer_01",
            BlockSpec::FooterMinimal {
                brand: "Linsang".into(),
                note: "Open-source local AI system by Twarga AI Labs.".into(),
                links: vec![NavLink {
                    label: "GitHub".into(),
                    href: "https://github.com/Twarga/linsang".into(),
                }],
                copyright: "Twarga AI Labs".into(),
            },
        ),
    ]);

    let mut blocks = Vec::with_capacity(starting_live_ids.len());
    for id in starting_live_ids {
        let spec = blocks_by_id
            .get(id.as_str())
            .unwrap_or_else(|| panic!("unknown starting_live_id '{id}'"))
            .clone();
        blocks.push(SiteBlock {
            id: id.clone(),
            block: spec,
        });
    }

    let doc = SiteDocument {
        schema_version: 1,
        revision: base_revision,
        lang: "en".into(),
        page_title: "Linsang — Local AI system".into(),
        meta_description: "Base document for DeltaLock patch evaluation.".into(),
        theme: SiteTheme::default(),
        blocks,
    };
    let report = verify_site(&doc);
    assert!(
        report.passed,
        "patch base doc must verify cleanly: {:?}",
        report.errors
    );
    doc
}

fn check_expected_op_match(raw_json: &str, expected_op: &str, target_id: &str) -> bool {
    let Ok(val) = serde_json::from_str::<Value>(raw_json) else {
        return false;
    };
    let Some(ops) = val.get("ops").and_then(Value::as_array) else {
        return false;
    };
    ops.iter().any(|op| {
        let kind = op.get("op").and_then(Value::as_str);
        if kind != Some(expected_op) {
            return false;
        }
        if expected_op == "insert_after" {
            op.get("after_id").and_then(Value::as_str) == Some(target_id)
        } else {
            op.get("target_id").and_then(Value::as_str) == Some(target_id)
        }
    })
}

fn check_untouched_ids(
    starting: &[String],
    updated: &[SiteBlock],
    expected_op: Option<&str>,
    target_id: Option<&str>,
) -> bool {
    let start_set: HashSet<&str> = starting.iter().map(String::as_str).collect();
    let end_set: HashSet<&str> = updated.iter().map(|b| b.id.as_str()).collect();
    match (expected_op, target_id) {
        (Some("remove"), Some(tid)) => {
            !end_set.contains(tid)
                && end_set.len() + 1 == start_set.len()
                && start_set
                    .iter()
                    .all(|id| *id == tid || end_set.contains(id))
        }
        (Some("insert_after"), _) => {
            updated.len() == starting.len() + 1
                && end_set.len() == start_set.len() + 1
                && start_set.is_subset(&end_set)
        }
        (Some("update"), _) | (Some("move"), _) => start_set == end_set,
        _ => start_set.is_subset(&end_set) || end_set.is_subset(&start_set),
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 || args.len() > 4 {
        eprintln!("usage: score_gauntlet <gauntlet_50.jsonl> <preds.jsonl> [out_summary.json]");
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

    let mut gen = GenerateBucket::default();
    let mut pat = PatchBucket::default();

    for item in &gauntlet {
        if item.mode == "generate" {
            gen.count += 1;
            let Some(pred) = preds_by_id.get(&item.id) else {
                gen.missing_count += 1;
                inc(&mut gen.error_codes, "missing_prediction");
                continue;
            };
            if let Some(ms) = pred.latency_ms {
                gen.latency_ms_sum += ms;
                gen.latency_samples += 1;
            }
            if let Some(toks) = pred.output_tokens {
                gen.tokens_sum += toks;
                gen.tokens_samples += 1;
            }

            let candidate = extract_json_object(&pred.raw_output);
            if let Err(err) = validate_no_duplicate_keys(candidate, 32, 256 * 1024) {
                if err.to_string().to_ascii_lowercase().contains("duplicate") {
                    gen.duplicate_key_errors += 1;
                    inc(&mut gen.error_codes, "duplicate_key");
                } else {
                    inc(&mut gen.error_codes, "strict_json_error");
                }
                continue;
            }
            let Ok(doc) = serde_json::from_str::<SiteDocument>(candidate) else {
                inc(&mut gen.error_codes, "schema_or_json_parse");
                continue;
            };
            gen.parse_valid_count += 1;

            if compile_site(&doc).is_ok() {
                gen.compile_ok_count += 1;
            } else {
                inc(&mut gen.error_codes, "compile_error");
            }

            let present: HashSet<&str> =
                doc.blocks.iter().map(|b| b.block.kind().as_str()).collect();
            if !item.required_blocks.is_empty() {
                let hits = item
                    .required_blocks
                    .iter()
                    .filter(|req| present.contains(req.as_str()))
                    .count();
                gen.required_blocks_coverage_sum += hits as f64 / item.required_blocks.len() as f64;
                if hits == item.required_blocks.len() {
                    gen.required_blocks_all_count += 1;
                }
            } else {
                gen.required_blocks_coverage_sum += 1.0;
                gen.required_blocks_all_count += 1;
            }

            if let Some(target) = &item.theme_target {
                if doc.theme.ramp == target.ramp
                    && doc.theme.mode == target.mode
                    && doc.theme.font_pairing == target.font_pairing
                    && doc.theme.accent_hex.eq_ignore_ascii_case(&target.accent_hex)
                {
                    gen.theme_match_count += 1;
                }
            }

            let report = verify_site(&doc);
            gen.score_sum += f64::from(report.score);
            if report.passed {
                gen.verifier_pass_count += 1;
            } else {
                for issue in &report.errors {
                    inc(&mut gen.error_codes, &issue.code);
                }
            }
        } else if item.mode == "patch" {
            pat.count += 1;
            let Some(pred) = preds_by_id.get(&item.id) else {
                pat.missing_count += 1;
                inc(&mut pat.error_codes, "missing_prediction");
                continue;
            };
            if let Some(ms) = pred.latency_ms {
                pat.latency_ms_sum += ms;
                pat.latency_samples += 1;
            }
            if let Some(toks) = pred.output_tokens {
                pat.tokens_sum += toks;
                pat.tokens_samples += 1;
            }

            let base_doc = build_patch_base_doc(item.base_revision, &item.starting_live_ids);
            let candidate = extract_json_object(&pred.raw_output);
            if let Err(err) = validate_no_duplicate_keys(candidate, 32, 256 * 1024) {
                if err.to_string().to_ascii_lowercase().contains("duplicate") {
                    pat.duplicate_key_errors += 1;
                    inc(&mut pat.error_codes, "duplicate_key");
                } else {
                    inc(&mut pat.error_codes, "strict_json_error");
                }
                continue;
            }
            pat.parse_valid_count += 1;

            match base_doc.apply_patch_json(candidate, None) {
                Err(err) => {
                    let msg = err.to_string().to_ascii_lowercase();
                    if msg.contains("revision") {
                        inc(&mut pat.error_codes, "revision_mismatch");
                    } else if msg.contains("missing") || msg.contains("target") {
                        inc(&mut pat.error_codes, "missing_target");
                    } else if msg.contains("duplicate") {
                        pat.duplicate_key_errors += 1;
                        inc(&mut pat.error_codes, "duplicate_key");
                    } else {
                        inc(&mut pat.error_codes, "patch_apply_error");
                    }
                }
                Ok(updated) => {
                    pat.apply_ok_count += 1;
                    if let (Some(op), Some(tid)) =
                        (item.expected_op.as_deref(), item.target_id.as_deref())
                    {
                        if check_expected_op_match(candidate, op, tid) {
                            pat.expected_op_match_count += 1;
                        }
                    }
                    if check_untouched_ids(
                        &item.starting_live_ids,
                        &updated.blocks,
                        item.expected_op.as_deref(),
                        item.target_id.as_deref(),
                    ) {
                        pat.untouched_ids_preserved_count += 1;
                    }
                    let report = verify_site(&updated);
                    pat.post_patch_score_sum += f64::from(report.score);
                    if report.passed {
                        pat.post_patch_verifier_pass_count += 1;
                    } else {
                        for issue in &report.errors {
                            inc(&mut pat.error_codes, &issue.code);
                        }
                    }
                }
            }
        }
    }

    let g_denom = gen.count.max(1) as f64;
    let p_denom = pat.count.max(1) as f64;
    let total_count = gen.count + pat.count;
    let total_denom = total_count.max(1) as f64;
    let overall_pass = gen.verifier_pass_count + pat.post_patch_verifier_pass_count;

    let preds_display = std::path::Path::new(preds_path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(preds_path)
        .to_string();
    let summary = SiteForgeSummary {
        suite: "siteforge_gauntlet_50",
        gauntlet_path: gauntlet_path.clone(),
        preds_path: preds_display,
        total_count,
        overall_verifier_pass_count: overall_pass,
        overall_verifier_pass_rate: overall_pass as f64 / total_denom,
        overall_mean_verifier_score: (gen.score_sum + pat.post_patch_score_sum) / total_denom,
        generate: GenerateSummary {
            count: gen.count,
            missing_count: gen.missing_count,
            parse_valid_count: gen.parse_valid_count,
            parse_valid_rate: gen.parse_valid_count as f64 / g_denom,
            duplicate_key_errors: gen.duplicate_key_errors,
            compile_ok_count: gen.compile_ok_count,
            compile_ok_rate: gen.compile_ok_count as f64 / g_denom,
            verifier_pass_count: gen.verifier_pass_count,
            verifier_pass_rate: gen.verifier_pass_count as f64 / g_denom,
            required_blocks_all_count: gen.required_blocks_all_count,
            required_blocks_all_rate: gen.required_blocks_all_count as f64 / g_denom,
            mean_required_blocks_coverage: gen.required_blocks_coverage_sum / g_denom,
            theme_match_count: gen.theme_match_count,
            theme_match_rate: gen.theme_match_count as f64 / g_denom,
            mean_verifier_score: gen.score_sum / g_denom,
            mean_latency_ms: (gen.latency_samples > 0)
                .then(|| gen.latency_ms_sum / gen.latency_samples as f64),
            mean_output_tokens: (gen.tokens_samples > 0)
                .then(|| gen.tokens_sum as f64 / gen.tokens_samples as f64),
            error_codes: gen.error_codes,
        },
        patch: PatchSummary {
            count: pat.count,
            missing_count: pat.missing_count,
            parse_valid_count: pat.parse_valid_count,
            parse_valid_rate: pat.parse_valid_count as f64 / p_denom,
            duplicate_key_errors: pat.duplicate_key_errors,
            apply_ok_count: pat.apply_ok_count,
            apply_ok_rate: pat.apply_ok_count as f64 / p_denom,
            expected_op_match_count: pat.expected_op_match_count,
            expected_op_match_rate: pat.expected_op_match_count as f64 / p_denom,
            untouched_ids_preserved_count: pat.untouched_ids_preserved_count,
            untouched_ids_preserved_rate: pat.untouched_ids_preserved_count as f64 / p_denom,
            post_patch_verifier_pass_count: pat.post_patch_verifier_pass_count,
            post_patch_verifier_pass_rate: pat.post_patch_verifier_pass_count as f64 / p_denom,
            mean_post_patch_verifier_score: pat.post_patch_score_sum / p_denom,
            mean_latency_ms: (pat.latency_samples > 0)
                .then(|| pat.latency_ms_sum / pat.latency_samples as f64),
            mean_output_tokens: (pat.tokens_samples > 0)
                .then(|| pat.tokens_sum as f64 / pat.tokens_samples as f64),
            error_codes: pat.error_codes,
        },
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
