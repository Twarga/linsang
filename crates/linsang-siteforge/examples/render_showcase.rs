//! Renders two complete `unslop`-verified showcase pages covering all 18 `SiteForge` blocks.

use std::{env, fs, path::PathBuf};

use linsang_siteforge::{
    compile_site, verify_site, BenchmarkRow, BlockKind, BlockSpec, ChangelogEntry, DiagramNode,
    FaqItem, FeatureItem, FontPairing, MetricItem, NavLink, PricingPlan, SiteBlock, SiteDocument,
    SiteTheme, StepItem, ThemeMode, ThemeRamp,
};

fn nav() -> SiteBlock {
    SiteBlock {
        id: "blk_nav_01".into(),
        block: BlockSpec::NavQuiet {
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
                    label: "Workflow".into(),
                    href: "#blk_steps_01".into(),
                },
            ],
            action: Some(NavLink {
                label: "Download".into(),
                href: "#blk_cta_01".into(),
            }),
        },
    }
}

fn footer() -> SiteBlock {
    SiteBlock {
        id: "blk_footer_01".into(),
        block: BlockSpec::FooterMinimal {
            brand: "Linsang".into(),
            note: "Open-source local AI system by Twarga AI Labs.".into(),
            links: vec![
                NavLink {
                    label: "GitHub".into(),
                    href: "https://github.com/Twarga/linsang".into(),
                },
                NavLink {
                    label: "Spec".into(),
                    href: "#blk_arch_01".into(),
                },
            ],
            copyright: "MIT OR Apache-2.0".into(),
        },
    }
}

fn dark_showcase() -> SiteDocument {
    SiteDocument {
        schema_version: 1,
        revision: 0,
        lang: "en".into(),
        page_title: "Linsang — Local AI system in 1 GB".into(),
        meta_description: "One 1 GB brain with interchangeable .lnsg lenses.".into(),
        theme: SiteTheme::default(),
        blocks: vec![
            nav(),
            SiteBlock {
                id: "blk_hero_01".into(),
                block: BlockSpec::HeroSplit {
                    eyebrow: "Twarga AI Labs · v1.0 preview".into(),
                    headline: "One 1 GB brain with snap-on lenses".into(),
                    subhead: "Download a complete local AI system with grammar locks, offline knowledge, and deterministic Rust verification.".into(),
                    primary_cta: NavLink {
                        label: "Inspect architecture".into(),
                        href: "#blk_arch_01".into(),
                    },
                    secondary_cta: Some(NavLink {
                        label: "View source".into(),
                        href: "https://github.com/Twarga/linsang".into(),
                    }),
                    preview_title: "linsangd · LFM3-1.7B Q4_K_M".into(),
                    preview_lines: vec![
                        "$ linsang-pack verify siteforge.lnsg".into(),
                        "ok: 6 sections verified (BLAKE3 intact)".into(),
                        "mount: SiteForge rev 4 · schema cache hit".into(),
                        "export: 18 blocks · WCAG 4.66:1 · score 1.00".into(),
                    ],
                    preview_metrics: vec![
                        MetricItem {
                            label: "Model size".into(),
                            value: "1.05 GB".into(),
                            comparison: "Q4_K_M mmap".into(),
                        },
                        MetricItem {
                            label: "Lookup p95".into(),
                            value: "11.7 us".into(),
                            comparison: "10k chunks".into(),
                        },
                        MetricItem {
                            label: "UI RAM".into(),
                            value: "< 45 MB".into(),
                            comparison: "Tauri shell".into(),
                        },
                    ],
                },
            },
            SiteBlock {
                id: "blk_metrics_01".into(),
                block: BlockSpec::MetricStrip {
                    items: vec![
                        MetricItem {
                            label: "Base weights".into(),
                            value: "1.05 GB".into(),
                            comparison: "Fits on any laptop".into(),
                        },
                        MetricItem {
                            label: "BM25 Recall@20".into(),
                            value: "100%".into(),
                            comparison: "10k synthetic corpus".into(),
                        },
                        MetricItem {
                            label: "PureScrape arena".into(),
                            value: "256 KB".into(),
                            comparison: "0 reallocs / 100 pages".into(),
                        },
                        MetricItem {
                            label: "Schema validity".into(),
                            value: "100%".into(),
                            comparison: "Pinned llguidance".into(),
                        },
                    ],
                },
            },
            SiteBlock {
                id: "blk_asym_01".into(),
                block: BlockSpec::FeatureAsymmetric {
                    title: "Built like a camera body, not a chatbot".into(),
                    lead: "Keep one small base model hot in RAM and swap specialized .lnsg cartridges in milliseconds.".into(),
                    primary: FeatureItem {
                        title: "ZeroPack immutable container".into(),
                        body: "Every cartridge ships explicit little-endian headers, BLAKE3 section digests, bounded Zstd frames, and atomic generation swaps.".into(),
                        icon: "layers".into(),
                    },
                    supporting: vec![
                        FeatureItem {
                            title: "DeltaLock surgical edits".into(),
                            body: "Validates patches sequentially against an evolving document clone with duplicate-key rejection.".into(),
                            icon: "shield".into(),
                        },
                        FeatureItem {
                            title: "PureScrape evidence cards".into(),
                            body: "Strips boilerplate and cookie walls inside one fixed 256 KB scratch arena.".into(),
                            icon: "search".into(),
                        },
                    ],
                },
            },
            SiteBlock {
                id: "blk_arch_01".into(),
                block: BlockSpec::ArchitectureDiagram {
                    title: "Four layers from container to verified output".into(),
                    subhead: "Every step runs deterministically on local hardware.".into(),
                    nodes: vec![
                        DiagramNode {
                            meta: "01 · store".into(),
                            title: "ZeroPack".into(),
                            detail: "Immutable mmap pack".into(),
                            highlight: false,
                        },
                        DiagramNode {
                            meta: "02 · engine".into(),
                            title: "LFM3-1.7B".into(),
                            detail: "Reasoning off default".into(),
                            highlight: true,
                        },
                        DiagramNode {
                            meta: "03 · guard".into(),
                            title: "DeltaLock".into(),
                            detail: "Sequential patch check".into(),
                            highlight: false,
                        },
                        DiagramNode {
                            meta: "04 · proof".into(),
                            title: "SiteVerifier".into(),
                            detail: "WCAG + unslop gate".into(),
                            highlight: false,
                        },
                    ],
                    caption: "Optional DFlash2 and binary retrieval stay off until benchmarks prove net gain.".into(),
                },
            },
            SiteBlock {
                id: "blk_bench_01".into(),
                block: BlockSpec::BenchmarkTable {
                    title: "Measured Batch A retrieval baseline".into(),
                    subhead: "Deterministic 10,000-passage Rust release benchmark.".into(),
                    columns: vec!["Recall@20".into(), "MRR".into(), "p95 (us)".into(), "Size".into()],
                    rows: vec![
                        BenchmarkRow {
                            model: "BM25-only (default)".into(),
                            values: vec!["100.00%".into(), "1.0000".into(), "11.7".into(), "5.97 MiB".into()],
                            highlight: true,
                        },
                        BenchmarkRow {
                            model: "BM25 + 1-bit Binary RRF".into(),
                            values: vec!["100.00%".into(), "0.9750".into(), "78.2".into(), "6.28 MiB".into()],
                            highlight: false,
                        },
                    ],
                    footnote: "Binary branch kept off by default because it added latency without recall lift.".into(),
                },
            },
            SiteBlock {
                id: "blk_code_01".into(),
                block: BlockSpec::CodeShowcase {
                    title: "Patch one headline, keep the rest untouched".into(),
                    body: "DeltaLock checks optimistic revision numbers, rejects duplicate keys, and rolls back automatically on invalid state.".into(),
                    filename: "patch.json".into(),
                    language: "json".into(),
                    code: "{\n  \"base_revision\": 0,\n  \"ops\": [\n    {\n      \"op\": \"update\",\n      \"target_id\": \"blk_hero_01\",\n      \"fields\": { \"headline\": \"One 1 GB brain with snap-on lenses\" }\n    }\n  ]\n}".into(),
                },
            },
            SiteBlock {
                id: "blk_steps_01".into(),
                block: BlockSpec::WorkflowSteps {
                    title: "Three steps to ship a verified cartridge".into(),
                    subhead: "Everything builds and tests offline without cloud APIs.".into(),
                    steps: vec![
                        StepItem {
                            number: "01".into(),
                            title: "Define schema".into(),
                            body: "Pin an llguidance-safe JSON Schema subset per skill.".into(),
                        },
                        StepItem {
                            number: "02".into(),
                            title: "Verify deterministically".into(),
                            body: "Score candidate outputs with pure-Rust structural and contrast checks.".into(),
                        },
                        StepItem {
                            number: "03".into(),
                            title: "Pack as .lnsg".into(),
                            body: "Bundle adapter, grammar, and eval suite with BLAKE3 digests.".into(),
                        },
                    ],
                },
            },
            SiteBlock {
                id: "blk_cta_01".into(),
                block: BlockSpec::CtaBand {
                    headline: "Build with small models that stay honest".into(),
                    body: "MIT or Apache-2.0 source code, open benchmarks, and zero cloud lock-in.".into(),
                    primary_cta: NavLink {
                        label: "Read master plan".into(),
                        href: "https://github.com/Twarga/linsang".into(),
                    },
                    secondary_cta: None,
                },
            },
            footer(),
        ],
    }
}

fn light_showcase() -> SiteDocument {
    SiteDocument {
        schema_version: 1,
        revision: 0,
        lang: "en".into(),
        page_title: "Linsang Field Notes — Editorial Edition".into(),
        meta_description: "Editorial light theme showcasing remaining SiteForge blocks.".into(),
        theme: SiteTheme {
            ramp: ThemeRamp::Warm,
            mode: ThemeMode::Light,
            accent_hex: "#B84A24".into(),
            font_pairing: FontPairing::Editorial,
        },
        blocks: vec![
            nav(),
            SiteBlock {
                id: "blk_hero_01".into(),
                block: BlockSpec::HeroEditorial {
                    eyebrow: "Editorial light theme".into(),
                    headline: "Calm software for focused local work".into(),
                    subhead: "Built for laptops without dedicated GPUs, verified line by line in Rust.".into(),
                    primary_cta: NavLink {
                        label: "Read release notes".into(),
                        href: "#blk_log_01".into(),
                    },
                    secondary_cta: Some(NavLink {
                        label: "Compare models".into(),
                        href: "#blk_cmp_01".into(),
                    }),
                    caption: "MIT OR Apache-2.0 · Windows, Linux, macOS".into(),
                },
            },
            SiteBlock {
                id: "blk_logos_01".into(),
                block: BlockSpec::LogoBar {
                    caption: "Core stack".into(),
                    names: vec![
                        "Rust".into(),
                        "BLAKE3".into(),
                        "Zstd".into(),
                        "llguidance".into(),
                        "Tauri v2".into(),
                    ],
                },
            },
            SiteBlock {
                id: "blk_grid_01".into(),
                block: BlockSpec::FeatureGrid {
                    title: "Eight snap-on cartridge kinds".into(),
                    subhead: "Load only the capability you need right now.".into(),
                    items: vec![
                        FeatureItem {
                            title: "Skill lenses".into(),
                            body: "LoRA adapter, grammar, and verifier for one concrete workflow.".into(),
                            icon: "bolt".into(),
                        },
                        FeatureItem {
                            title: "Knowledge packs".into(),
                            body: "Compressed offline passages with zero idle RAM footprint.".into(),
                            icon: "file".into(),
                        },
                        FeatureItem {
                            title: "Safety judges".into(),
                            body: "Compact scoring heads checking faithfulness before export.".into(),
                            icon: "shield".into(),
                        },
                    ],
                },
            },
            SiteBlock {
                id: "blk_cmp_01".into(),
                block: BlockSpec::ComparisonSplit {
                    title: "System versus naked model".into(),
                    left_label: "Naked 1.7B chatbot".into(),
                    left_points: vec![
                        "Relies on memorized weights for fresh facts".into(),
                        "Breaks JSON syntax on multi-step edits".into(),
                        "Overwrites unrelated sections during updates".into(),
                    ],
                    right_label: "Linsang 1.7B system".into(),
                    right_points: vec![
                        "Reads bounded evidence from MicroIndex or PureScrape".into(),
                        "Locks output to pinned llguidance grammars".into(),
                        "Applies atomic DeltaLock patches with undo".into(),
                    ],
                },
            },
            SiteBlock {
                id: "blk_quote_01".into(),
                block: BlockSpec::TestimonialQuote {
                    quote: "A tight harness turns a compact local model from a novelty into dependable software.".into(),
                    author: "Twarga AI Labs".into(),
                    role: "Architecture Note 01".into(),
                },
            },
            SiteBlock {
                id: "blk_price_01".into(),
                block: BlockSpec::PricingTiers {
                    title: "Simple open distribution".into(),
                    subhead: "Everything in v1.0 runs on your own machine.".into(),
                    plans: vec![
                        PricingPlan {
                            name: "Core runtime".into(),
                            price: "$0".into(),
                            period: "MIT OR Apache-2.0".into(),
                            description: "Daemon, container spec, and Rust crates.".into(),
                            features: vec!["ZeroPack CLI".into(), "MicroIndex BM25".into(), "PureScrape arena".into()],
                            cta: NavLink {
                                label: "Get source".into(),
                                href: "https://github.com/Twarga/linsang".into(),
                            },
                            featured: false,
                        },
                        PricingPlan {
                            name: "Launch bundle".into(),
                            price: "$0".into(),
                            period: "Open weights".into(),
                            description: "Three tuned Skill lenses plus Wiki-Mini.".into(),
                            features: vec!["SiteForge lens".into(), "HumanVoice lens".into(), "DocVault lens".into()],
                            cta: NavLink {
                                label: "Inspect spec".into(),
                                href: "#blk_faq_01".into(),
                            },
                            featured: true,
                        },
                        PricingPlan {
                            name: "Custom lenses".into(),
                            price: "Self-run".into(),
                            period: "Your dataset".into(),
                            description: "Reproducible Colab recipes for your own tasks.".into(),
                            features: vec!["Locked evals".into(), "RLVR verifiers".into(), "GGUF export".into()],
                            cta: NavLink {
                                label: "Read docs".into(),
                                href: "https://github.com/Twarga/linsang".into(),
                            },
                            featured: false,
                        },
                    ],
                },
            },
            SiteBlock {
                id: "blk_faq_01".into(),
                block: BlockSpec::FaqAccordion {
                    title: "Common questions".into(),
                    items: vec![
                        FaqItem {
                            question: "Does Linsang require a dedicated GPU?".into(),
                            answer: "No. Linsang targets standard 64-bit Windows, Linux, and macOS laptops first, using CPU SIMD when no GPU is present.".into(),
                        },
                        FaqItem {
                            question: "Why keep DFlash2 off by default?".into(),
                            answer: "Speculative decoding stays disabled until the backend exposes layers 2, 6, 10, 18, and 22 and beats baseline wall-clock throughput.".into(),
                        },
                    ],
                },
            },
            SiteBlock {
                id: "blk_log_01".into(),
                block: BlockSpec::ChangelogFeed {
                    title: "Recent engineering milestones".into(),
                    entries: vec![
                        ChangelogEntry {
                            date: "2026-12-26".into(),
                            version: "0.1.0-a".into(),
                            summary: "Merged ZeroPack, MicroIndex, and PureScrape with cross-family audits.".into(),
                        },
                        ChangelogEntry {
                            date: "2026-12-26".into(),
                            version: "0.1.0-b".into(),
                            summary: "Added DeltaLock patch engine and 18 SiteForge blocks with SiteVerifier.".into(),
                        },
                    ],
                },
            },
            footer(),
        ],
    }
}

fn main() {
    let out_dir = env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    fs::create_dir_all(&out_dir).expect("create output directory");

    let dark = dark_showcase();
    let light = light_showcase();

    let mut covered = std::collections::HashSet::new();
    for (name, doc) in [("linsang_dark.html", &dark), ("editorial_light.html", &light)] {
        let report = verify_site(doc);
        assert!(report.passed, "{name} failed SiteVerifier: {:?}", report.errors);
        let compiled = compile_site(doc).expect("compile showcase");
        let path = out_dir.join(name);
        fs::write(&path, &compiled.html).expect("write HTML");
        for b in &doc.blocks {
            covered.insert(b.block.kind());
        }
        println!(
            "wrote {} ({} bytes, {} blocks, score {:.2})",
            path.display(),
            compiled.byte_len,
            compiled.block_count,
            report.score
        );
    }
    assert_eq!(covered.len(), BlockKind::ALL.len());
    println!("verified coverage: {}/{} BlockKind variants", covered.len(), BlockKind::ALL.len());
}
