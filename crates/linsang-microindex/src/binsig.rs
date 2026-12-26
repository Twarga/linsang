//! Optional gated 256-bit 1-bit binary signature index.
//!
//! Documents and queries are projected into `[u64; 4]` (32-byte / 256-bit)
//! signatures via deterministic IDF-weighted signed feature hashing (SimHash
//! style). Retrieval scans signatures with `(a ^ b).count_ones()` and fuses
//! ranked lists with Reciprocal Rank Fusion (`k = 60`).

use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap};

use crate::analyze::analyze_term_counts;
use crate::bm25::{Bm25Hit, Bm25Index};
use crate::chunk::Passage;
use crate::MicroIndexError;

/// Number of 64-bit words in a binary signature.
pub const BINSIG_WORDS: usize = 4;

/// Number of bits in a binary signature (256 bits / 32 bytes).
pub const BINSIG_BITS: usize = BINSIG_WORDS * 64;

/// Reciprocal Rank Fusion constant (`k = 60`).
pub const RRF_K: f32 = 60.0;

/// 256-bit binary signature stored as four little-endian 64-bit words.
pub type BinarySignature = [u64; BINSIG_WORDS];

/// Optional 256-bit signature index aligned with BM25 document IDs.
#[derive(Debug, Clone, PartialEq)]
pub struct BinarySigIndex {
    signatures: Vec<BinarySignature>,
}

/// A binary signature search hit ordered by ascending Hamming distance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BinaryHit {
    /// Internal passage/document index.
    pub doc_id: u32,
    /// Hamming distance from the query signature (0..=256).
    pub hamming_distance: u32,
    /// Normalized Hamming similarity (`1.0 - distance / 256.0`).
    pub similarity: f32,
}

/// A fused Reciprocal Rank Fusion hit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RrfHit {
    /// Internal passage/document index.
    pub doc_id: u32,
    /// Sum of `1 / (k + rank)` contributions (1-based ranks, `k = 60`).
    pub score: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ScoredDoc {
    distance: u32,
    doc_id: u32,
}

impl Ord for ScoredDoc {
    fn cmp(&self, other: &Self) -> Ordering {
        self.distance
            .cmp(&other.distance)
            .then_with(|| self.doc_id.cmp(&other.doc_id))
    }
}

impl PartialOrd for ScoredDoc {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn feature_mask(term: &str) -> BinarySignature {
    let hash = blake3::hash(term.as_bytes());
    let bytes = hash.as_bytes();
    let mut mask = [0u64; BINSIG_WORDS];
    for (word, chunk) in mask.iter_mut().zip(bytes.chunks_exact(8)) {
        *word = u64::from_le_bytes([
            chunk[0], chunk[1], chunk[2], chunk[3], chunk[4], chunk[5], chunk[6], chunk[7],
        ]);
    }
    mask
}

fn build_signature(
    counts: &[(String, u32)],
    bm25: &Bm25Index,
    masks: Option<&[BinarySignature]>,
) -> Option<BinarySignature> {
    let mut accum = [0.0f32; BINSIG_BITS];
    let mut total_weight = 0.0f32;
    let mut known_terms = 0usize;

    for (term, tf) in counts {
        let Some(term_index) = bm25.find_term(term) else {
            continue;
        };
        let idf = bm25.idf_for_term_index(term_index);
        let tf_f32 = *tf as f32;
        let weight = idf * (1.0 + tf_f32.ln());
        if weight <= 0.0 || !weight.is_finite() {
            continue;
        }
        let mask = match masks {
            Some(cached) => cached[term_index],
            None => feature_mask(term),
        };
        total_weight += weight;
        known_terms += 1;
        for (word_index, &word) in mask.iter().enumerate() {
            let base = word_index * 64;
            let mut bits = word;
            while bits != 0 {
                let bit = bits.trailing_zeros() as usize;
                accum[base + bit] += weight;
                bits &= bits - 1;
            }
        }
    }

    if known_terms == 0 || total_weight <= 0.0 {
        return None;
    }

    let threshold = total_weight * 0.5;
    let mut signature = [0u64; BINSIG_WORDS];
    for (word_index, word) in signature.iter_mut().enumerate() {
        let base = word_index * 64;
        let mut word_bits = 0u64;
        for bit in 0..64 {
            if accum[base + bit] > threshold {
                word_bits |= 1u64 << bit;
            }
        }
        *word = word_bits;
    }
    Some(signature)
}

impl BinarySigIndex {
    /// Build signatures for passages aligned 1:1 with `bm25` document IDs.
    pub fn build(passages: &[Passage], bm25: &Bm25Index) -> Result<Self, MicroIndexError> {
        if passages.len() != bm25.doc_count() {
            return Err(MicroIndexError::InvalidData(
                "passage count does not match BM25 document count",
            ));
        }
        let masks: Vec<BinarySignature> = bm25
            .terms()
            .iter()
            .map(|term| feature_mask(term))
            .collect();
        let mut signatures = Vec::with_capacity(passages.len());
        for passage in passages {
            let counts = analyze_term_counts(&passage.text);
            let signature =
                build_signature(&counts, bm25, Some(&masks)).unwrap_or([0u64; BINSIG_WORDS]);
            signatures.push(signature);
        }
        Ok(Self { signatures })
    }

    /// Compute the 256-bit signature for a query using the corpus IDF table.
    pub fn query_signature(query: &str, bm25: &Bm25Index) -> Option<BinarySignature> {
        let counts = analyze_term_counts(query);
        build_signature(&counts, bm25, None)
    }

    /// Number of indexed signatures.
    pub fn len(&self) -> usize {
        self.signatures.len()
    }

    /// Whether the signature index is empty.
    pub fn is_empty(&self) -> bool {
        self.signatures.is_empty()
    }

    /// Access a document signature by internal document index.
    pub fn signature(&self, doc_id: usize) -> Option<&BinarySignature> {
        self.signatures.get(doc_id)
    }

    /// Scan all signatures and return the closest `top_k` documents.
    pub fn search_binary(
        &self,
        query_signature: &BinarySignature,
        top_k: usize,
    ) -> Vec<BinaryHit> {
        if top_k == 0 || self.signatures.is_empty() {
            return Vec::new();
        }
        let mut heap: BinaryHeap<ScoredDoc> =
            BinaryHeap::with_capacity(top_k.min(self.signatures.len()));
        for (doc_index, signature) in self.signatures.iter().enumerate() {
            if *signature == [0u64; BINSIG_WORDS] {
                continue;
            }
            let distance = hamming_distance(query_signature, signature);
            let candidate = ScoredDoc {
                distance,
                doc_id: u32::try_from(doc_index).unwrap_or(u32::MAX),
            };
            if heap.len() < top_k {
                heap.push(candidate);
            } else if matches!(heap.peek(), Some(worst) if candidate < *worst) {
                heap.pop();
                heap.push(candidate);
            }
        }
        let mut hits: Vec<BinaryHit> = heap
            .into_iter()
            .map(|candidate| BinaryHit {
                doc_id: candidate.doc_id,
                hamming_distance: candidate.distance,
                similarity: 1.0 - candidate.distance as f32 / BINSIG_BITS as f32,
            })
            .collect();
        hits.sort_by(|a, b| {
            a.hamming_distance
                .cmp(&b.hamming_distance)
                .then_with(|| a.doc_id.cmp(&b.doc_id))
        });
        hits
    }

    pub(crate) fn to_raw_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.signatures.len() * (BINSIG_BITS / 8));
        for signature in &self.signatures {
            for word in signature {
                out.extend_from_slice(&word.to_le_bytes());
            }
        }
        out
    }

    pub(crate) fn from_raw_bytes(bytes: &[u8], doc_count: usize) -> Result<Self, MicroIndexError> {
        let expected = doc_count
            .checked_mul(BINSIG_BITS / 8)
            .ok_or(MicroIndexError::InvalidData(
                "binary signature byte length overflow",
            ))?;
        if bytes.len() != expected {
            return Err(MicroIndexError::InvalidData(
                "binary signature section length mismatch",
            ));
        }
        let mut signatures = Vec::with_capacity(doc_count);
        for raw in bytes.chunks_exact(BINSIG_BITS / 8) {
            let mut signature = [0u64; BINSIG_WORDS];
            for (word_index, word) in signature.iter_mut().enumerate() {
                let start = word_index * 8;
                *word = u64::from_le_bytes([
                    raw[start],
                    raw[start + 1],
                    raw[start + 2],
                    raw[start + 3],
                    raw[start + 4],
                    raw[start + 5],
                    raw[start + 6],
                    raw[start + 7],
                ]);
            }
            signatures.push(signature);
        }
        Ok(Self { signatures })
    }
}

/// Hardware-popcount Hamming distance between two 256-bit signatures.
pub fn hamming_distance(a: &BinarySignature, b: &BinarySignature) -> u32 {
    a.iter()
        .zip(b.iter())
        .map(|(left, right)| (*left ^ *right).count_ones())
        .sum()
}

/// Fuse BM25 and binary ranked lists with Reciprocal Rank Fusion (`k = 60`).
pub fn rrf_fuse(bm25_hits: &[Bm25Hit], binary_hits: &[BinaryHit], top_k: usize) -> Vec<RrfHit> {
    if top_k == 0 {
        return Vec::new();
    }
    let mut scores: BTreeMap<u32, f32> = BTreeMap::new();
    for (rank_index, hit) in bm25_hits.iter().enumerate() {
        let contribution = 1.0 / (RRF_K + (rank_index + 1) as f32);
        *scores.entry(hit.doc_id).or_insert(0.0) += contribution;
    }
    for (rank_index, hit) in binary_hits.iter().enumerate() {
        let contribution = 1.0 / (RRF_K + (rank_index + 1) as f32);
        *scores.entry(hit.doc_id).or_insert(0.0) += contribution;
    }
    let mut fused: Vec<RrfHit> = scores
        .into_iter()
        .map(|(doc_id, score)| RrfHit { doc_id, score })
        .collect();
    fused.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.doc_id.cmp(&b.doc_id)));
    fused.truncate(top_k);
    fused
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunk::whitespace_word_count;

    fn make_passage(id: &str, text: &str) -> Passage {
        Passage {
            passage_id: id.to_string(),
            article_id: "article".to_string(),
            section_title: "Section".to_string(),
            text: text.to_string(),
            token_count: u32::try_from(whitespace_word_count(text)).unwrap_or(u32::MAX),
        }
    }

    #[test]
    fn feature_mask_is_deterministic_and_nonzero() {
        assert_eq!(feature_mask("term"), feature_mask("term"));
        assert_ne!(feature_mask("term"), [0u64; BINSIG_WORDS]);
    }

    #[test]
    fn hamming_distance_counts_differing_bits() {
        let zero = [0u64; BINSIG_WORDS];
        let ones = [u64::MAX; BINSIG_WORDS];
        let single = [1u64, 0, 0, 0];
        assert_eq!(hamming_distance(&zero, &zero), 0);
        assert_eq!(hamming_distance(&zero, &ones), BINSIG_BITS as u32);
        assert_eq!(hamming_distance(&zero, &single), 1);
    }

    #[test]
    fn single_term_document_signature_matches_feature_mask() {
        let passages = vec![
            make_passage("p0", "alpha"),
            make_passage("p1", "beta beta"),
        ];
        let bm25 = Bm25Index::build(&passages).expect("bm25");
        let binsig = BinarySigIndex::build(&passages, &bm25).expect("binsig");
        assert_eq!(binsig.len(), 2);
        let alpha_mask = feature_mask("alpha");
        let beta_mask = feature_mask("beta");
        assert_eq!(binsig.signature(0), Some(&alpha_mask));
        assert_eq!(binsig.signature(1), Some(&beta_mask));

        let query_signature =
            BinarySigIndex::query_signature("alpha", &bm25).expect("query signature");
        assert_eq!(query_signature, alpha_mask);
        let hits = binsig.search_binary(&query_signature, 2);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].doc_id, 0);
        assert_eq!(hits[0].hamming_distance, 0);
        assert!((hits[0].similarity - 1.0).abs() < f32::EPSILON);
        assert_eq!(BinarySigIndex::query_signature("unknown", &bm25), None);
    }

    #[test]
    fn search_binary_orders_by_distance_and_skips_zero_signatures() {
        let index = BinarySigIndex {
            signatures: vec![
                [0u64; BINSIG_WORDS],
                [u64::MAX; BINSIG_WORDS],
                [u64::MAX; BINSIG_WORDS],
                [0x0F0F_0F0F_0F0F_0F0F; BINSIG_WORDS],
            ],
        };
        let hits = index.search_binary(&[u64::MAX; BINSIG_WORDS], 2);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].doc_id, 1);
        assert_eq!(hits[0].hamming_distance, 0);
        assert_eq!(hits[1].doc_id, 2);
        assert_eq!(hits[1].hamming_distance, 0);
    }

    #[test]
    fn rrf_fuse_sums_reciprocal_ranks_with_k_60() {
        let bm25_hits = [
            Bm25Hit {
                doc_id: 10,
                score: 5.0,
            },
            Bm25Hit {
                doc_id: 20,
                score: 4.0,
            },
        ];
        let binary_hits = [
            BinaryHit {
                doc_id: 20,
                hamming_distance: 5,
                similarity: 0.9,
            },
            BinaryHit {
                doc_id: 30,
                hamming_distance: 10,
                similarity: 0.8,
            },
        ];
        let fused = rrf_fuse(&bm25_hits, &binary_hits, 3);
        assert_eq!(fused.len(), 3);
        assert_eq!(fused[0].doc_id, 20);
        assert!((fused[0].score - (1.0 / 62.0 + 1.0 / 61.0)).abs() < 1e-5);
        assert_eq!(fused[1].doc_id, 10);
        assert!((fused[1].score - 1.0 / 61.0).abs() < 1e-5);
        assert_eq!(fused[2].doc_id, 30);
        assert!((fused[2].score - 1.0 / 62.0).abs() < 1e-5);
        assert_eq!(rrf_fuse(&bm25_hits, &binary_hits, 1).len(), 1);
        assert!(rrf_fuse(&bm25_hits, &binary_hits, 0).is_empty());
    }

    #[test]
    fn signature_raw_bytes_round_trip_and_length_validation() {
        let passages = vec![
            make_passage("p0", "alpha beta gamma"),
            make_passage("p1", "delta epsilon"),
            make_passage("p2", "alpha delta"),
        ];
        let bm25 = Bm25Index::build(&passages).expect("bm25");
        let binsig = BinarySigIndex::build(&passages, &bm25).expect("binsig");
        let raw = binsig.to_raw_bytes();
        assert_eq!(raw.len(), passages.len() * 32);
        let decoded = BinarySigIndex::from_raw_bytes(&raw, passages.len()).expect("decode");
        assert_eq!(decoded, binsig);
        assert!(BinarySigIndex::from_raw_bytes(&raw, passages.len() + 1).is_err());
        assert!(BinarySigIndex::from_raw_bytes(&raw[..raw.len() - 1], passages.len()).is_err());
        assert!(BinarySigIndex::build(&passages[..1], &bm25).is_err());
    }
}
