//! Deterministic 10,000-passage benchmark comparing BM25-only vs BM25 + 1-bit Binary RRF.

use std::time::Instant;

use linsang_microindex::chunk::whitespace_word_count;
use linsang_microindex::{MicroIndex, MicroIndexConfig, Passage, SearchMode};

struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn next_usize(&mut self, upper: usize) -> usize {
        (self.next_u64() as usize) % upper
    }
}

const TOPICS: usize = 100;
const PASSAGES_PER_TOPIC: usize = 100;
const TOTAL_PASSAGES: usize = TOPICS * PASSAGES_PER_TOPIC;
const NUM_QUERIES: usize = 100;
const TOP_K: usize = 20;

const FILLER_VOCAB: &[&str] = &[
    "system", "data", "process", "model", "memory", "buffer", "record", "signal", "stream",
    "index", "layer", "packet", "cache", "format", "frame", "window", "state", "token",
    "vector", "table", "query", "value", "entry", "field", "block", "chunk", "score", "bound",
    "check", "trace", "guard", "route", "limit", "depth", "width", "phase", "cycle", "clock",
    "timer", "bytes", "words", "count", "stage", "graph", "queue", "stack", "slice", "range",
    "table", "alpha", "beta", "gamma", "delta", "local", "clean", "fast", "small", "fixed",
];

fn topic_terms(topic: usize) -> [String; 4] {
    [
        format!("topic{topic}core"),
        format!("topic{topic}spec"),
        format!("topic{topic}algo"),
        format!("topic{topic}meta"),
    ]
}

fn generate_corpus() -> (Vec<Passage>, Vec<(String, Vec<String>)>) {
    let mut rng = SplitMix64::new(0x2026_1226_CAFE_BABE);
    let mut passages = Vec::with_capacity(TOTAL_PASSAGES);
    let mut queries = Vec::with_capacity(NUM_QUERIES);

    for topic in 0..TOPICS {
        let terms = topic_terms(topic);
        let mut relevant = Vec::with_capacity(5);
        for slot in 0..PASSAGES_PER_TOPIC {
            let mut words = Vec::with_capacity(48);
            // First 5 passages in each topic carry a dense, distinct subset of topic keywords.
            if slot < 5 {
                let id = format!("t{topic:03}:0:{slot:03}");
                relevant.push(id);
                words.push(terms[0].clone());
                words.push(terms[1].clone());
                words.push(terms[2].clone());
                words.push(terms[3].clone());
                words.push(terms[slot % 4].clone());
                words.push(format!("topic{topic}key{slot}"));
            } else {
                // Remaining 95 passages share 1-2 topic terms plus filler noise.
                words.push(terms[slot % 4].clone());
                if slot % 3 == 0 {
                    words.push(terms[(slot + 1) % 4].clone());
                }
            }
            while words.len() < 48 {
                let idx = rng.next_usize(FILLER_VOCAB.len());
                words.push(FILLER_VOCAB[idx].to_string());
            }
            let text = words.join(" ");
            let token_count = u32::try_from(whitespace_word_count(&text)).unwrap_or(u32::MAX);
            passages.push(Passage {
                passage_id: format!("t{topic:03}:0:{slot:03}"),
                article_id: format!("article-{topic:03}"),
                section_title: format!("Section {}", slot / 10),
                text,
                token_count,
            });
        }
        // Query combines the 4 topic terms (plus one partial decoy term).
        let q = format!("{} {} {} {}", terms[0], terms[1], terms[2], terms[3]);
        queries.push((q, relevant));
    }

    (passages, queries)
}

struct Metrics {
    recall_at_20: f64,
    mrr: f64,
    p95_us: f64,
    serialized_bytes: usize,
}

fn evaluate(
    index: &MicroIndex,
    queries: &[(String, Vec<String>)],
    mode: SearchMode,
) -> Metrics {
    // Warm up once before timing.
    let _ = index.search(&queries[0].0, TOP_K, mode).expect("warmup");

    let mut recall_sum = 0.0f64;
    let mut mrr_sum = 0.0f64;
    let mut latencies_us = Vec::with_capacity(queries.len());

    for (query, relevant) in queries {
        let start = Instant::now();
        let hits = index.search(query, TOP_K, mode).expect("search");
        latencies_us.push(start.elapsed().as_secs_f64() * 1_000_000.0);

        let mut found = 0usize;
        let mut first_rr = 0.0f64;
        for (rank, hit) in hits.iter().enumerate() {
            if relevant.iter().any(|id| id == &hit.passage_id) {
                found += 1;
                if first_rr == 0.0 {
                    first_rr = 1.0 / (rank + 1) as f64;
                }
            }
        }
        recall_sum += found as f64 / relevant.len() as f64;
        mrr_sum += first_rr;
    }

    latencies_us.sort_by(f64::total_cmp);
    let p95_idx = ((latencies_us.len() as f64) * 0.95).ceil() as usize;
    let p95_us = latencies_us[p95_idx.saturating_sub(1).min(latencies_us.len() - 1)];
    let serialized_bytes = index.to_bytes().len();

    Metrics {
        recall_at_20: recall_sum / queries.len() as f64,
        mrr: mrr_sum / queries.len() as f64,
        p95_us,
        serialized_bytes,
    }
}

fn main() {
    let (passages, queries) = generate_corpus();
    println!(
        "Corpus: {TOTAL_PASSAGES} passages ({TOPICS} topics x {PASSAGES_PER_TOPIC}), {NUM_QUERIES} queries, top-{TOP_K}"
    );

    let bm25_index = MicroIndex::from_passages(
        passages.clone(),
        MicroIndexConfig {
            max_chunk_tokens: 120,
            enable_binary_branch: false,
        },
    )
    .expect("build bm25 index");

    let hybrid_index = MicroIndex::from_passages(
        passages,
        MicroIndexConfig {
            max_chunk_tokens: 120,
            enable_binary_branch: true,
        },
    )
    .expect("build hybrid index");

    let bm25 = evaluate(&bm25_index, &queries, SearchMode::Bm25Only);
    let hybrid = evaluate(&hybrid_index, &queries, SearchMode::Bm25PlusBinaryRrf);

    println!();
    println!(
        "| {:<24} | {:>9} | {:>8} | {:>10} | {:>16} |",
        "Mode", "Recall@20", "MRR", "p95 (us)", "Serialized Bytes"
    );
    println!(
        "|{:-<26}|{:-<11}|{:-<10}|{:-<12}|{:-<18}|",
        "", "", "", "", ""
    );
    println!(
        "| {:<24} | {:>8.2}% | {:>8.4} | {:>10.1} | {:>10} ({:.2} MiB) |",
        "BM25-only (default)",
        bm25.recall_at_20 * 100.0,
        bm25.mrr,
        bm25.p95_us,
        bm25.serialized_bytes,
        bm25.serialized_bytes as f64 / (1024.0 * 1024.0)
    );
    println!(
        "| {:<24} | {:>8.2}% | {:>8.4} | {:>10.1} | {:>10} ({:.2} MiB) |",
        "BM25 + 1-bit Binary RRF",
        hybrid.recall_at_20 * 100.0,
        hybrid.mrr,
        hybrid.p95_us,
        hybrid.serialized_bytes,
        hybrid.serialized_bytes as f64 / (1024.0 * 1024.0)
    );

    let delta_recall = (hybrid.recall_at_20 - bm25.recall_at_20) * 100.0;
    let delta_mrr = hybrid.mrr - bm25.mrr;
    let delta_bytes = hybrid.serialized_bytes as isize - bm25.serialized_bytes as isize;
    println!();
    println!(
        "Delta (RRF - BM25): Recall@20 = {delta_recall:+.2} pp, MRR = {delta_mrr:+.4}, size = {delta_bytes:+} bytes"
    );
    if delta_recall >= 1.0 && hybrid.p95_us <= 1000.0 {
        println!("Gate Verdict: PASS — binary branch yields >= +1.0 pp Recall@20 within 1 ms p95.");
    } else {
        println!(
            "Gate Verdict: KEEP OFF BY DEFAULT — binary branch did not clear incremental recall bar over BM25-only."
        );
    }
}
