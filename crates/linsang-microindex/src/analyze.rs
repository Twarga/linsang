//! Deterministic pure-Rust text analyzer: Unicode lowercase tokenizer,
//! stopword filter, lightweight suffix stemmer, and stable fingerprint.

use std::sync::OnceLock;

/// Analyzer rule version included in [`analyzer_fingerprint`].
pub const ANALYZER_VERSION: u32 = 1;

/// Sorted English stopword list. Kept strictly sorted for binary search.
const STOPWORDS: &[&str] = &[
    "a", "about", "above", "after", "again", "against", "all", "also", "am", "an", "and",
    "any", "are", "as", "at", "be", "because", "been", "before", "being", "below", "between",
    "both", "but", "by", "can", "cannot", "could", "did", "do", "does", "doing", "done",
    "down", "during", "each", "few", "for", "from", "further", "had", "has", "have", "having",
    "he", "her", "here", "hers", "herself", "him", "himself", "his", "how", "i", "if", "in",
    "into", "is", "it", "its", "itself", "just", "let", "like", "me", "more", "most", "my",
    "myself", "no", "nor", "not", "now", "of", "off", "on", "once", "only", "or", "other",
    "our", "ours", "ourselves", "out", "over", "own", "same", "she", "should", "so", "some",
    "such", "than", "that", "the", "their", "theirs", "them", "themselves", "then", "there",
    "these", "they", "this", "those", "through", "to", "too", "under", "until", "up", "very",
    "was", "we", "were", "what", "when", "where", "which", "while", "who", "whom", "why",
    "will", "with", "would", "you", "your", "yours", "yourself", "yourselves",
];

/// Split text into lowercase alphanumeric tokens.
///
/// Uses a byte fast path for ASCII input and a Unicode-aware path otherwise.
pub fn tokenize(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();

    if text.is_ascii() {
        for &byte in text.as_bytes() {
            if byte.is_ascii_alphanumeric() {
                current.push((byte as char).to_ascii_lowercase());
            } else if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
        }
    } else {
        for ch in text.chars() {
            if ch.is_alphanumeric() {
                for lower in ch.to_lowercase() {
                    current.push(lower);
                }
            } else if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
        }
    }

    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

/// Return whether `token` is in the built-in English stopword list.
pub fn is_stopword(token: &str) -> bool {
    STOPWORDS.binary_search(&token).is_ok()
}

/// Apply the lightweight deterministic suffix stemmer to a single token.
pub fn stem(token: &str) -> String {
    let mut owned = token.to_string();
    stem_in_place(&mut owned);
    owned
}

fn stem_in_place(token: &mut String) {
    let char_len = token.chars().count();
    if char_len <= 3 {
        return;
    }
    if token.ends_with("ies") && char_len > 4 {
        token.truncate(token.len() - 3);
        token.push('y');
        return;
    }
    if token.ends_with("sses") && char_len > 4 {
        token.truncate(token.len() - 2);
        return;
    }
    if char_len > 4 {
        for suffix in ["ches", "shes", "xes", "zes"] {
            if token.ends_with(suffix) {
                token.truncate(token.len() - 2);
                return;
            }
        }
    }
    if token.ends_with('s')
        && !token.ends_with("ss")
        && !token.ends_with("us")
        && !token.ends_with("is")
        && char_len > 3
    {
        token.truncate(token.len() - 1);
        return;
    }
    if token.ends_with("ing") && char_len > 5 {
        token.truncate(token.len() - 3);
        return;
    }
    if token.ends_with("ed") && char_len > 4 {
        token.truncate(token.len() - 2);
        return;
    }
    if token.ends_with("ly") && char_len > 4 {
        token.truncate(token.len() - 2);
    }
}

/// Tokenize, lowercase, drop single-character tokens and stopwords, then stem.
pub fn analyze(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for mut token in tokenize(text) {
        if token.chars().count() < 2 || is_stopword(&token) {
            continue;
        }
        stem_in_place(&mut token);
        out.push(token);
    }
    out
}

/// Analyze text and return sorted unique terms with their term frequencies.
pub fn analyze_term_counts(text: &str) -> Vec<(String, u32)> {
    let mut tokens = analyze(text);
    tokens.sort_unstable();
    let mut counts: Vec<(String, u32)> = Vec::new();
    for token in tokens {
        match counts.last_mut() {
            Some((last_token, count)) if *last_token == token => {
                *count = count.saturating_add(1);
            }
            _ => counts.push((token, 1)),
        }
    }
    counts
}

fn compute_analyzer_fingerprint() -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"linsang-microindex-analyzer");
    hasher.update(&ANALYZER_VERSION.to_le_bytes());
    hasher.update(b"\0tokenizer=unicode-alnum-lowercase-v1");
    hasher.update(b"\0min_token_chars=2");
    hasher.update(b"\0stemmer=lightweight-suffix-v1");
    hasher.update(b"\0stopwords=");
    for word in STOPWORDS {
        hasher.update(word.as_bytes());
        hasher.update(b",");
    }
    *hasher.finalize().as_bytes()
}

/// Stable BLAKE3 fingerprint covering analyzer version and all analyzer rules.
pub fn analyzer_fingerprint() -> [u8; 32] {
    static FINGERPRINT: OnceLock<[u8; 32]> = OnceLock::new();
    *FINGERPRINT.get_or_init(compute_analyzer_fingerprint)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizer_handles_ascii_and_unicode_lowercasing() {
        let tokens = tokenize("Hello, CAFÉ world! 2026");
        assert_eq!(tokens, vec!["hello", "café", "world", "2026"]);
    }

    #[test]
    fn stopword_list_is_strictly_sorted() {
        assert!(STOPWORDS.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(is_stopword("the"));
        assert!(is_stopword("and"));
        assert!(!is_stopword("rust"));
    }

    #[test]
    fn analyzer_strips_stopwords_and_stems() {
        let tokens = analyze("The studies are running quickly");
        assert_eq!(tokens, vec!["study", "runn", "quick"]);
        assert_eq!(stem("studies"), "study");
        assert_eq!(stem("boxes"), "box");
        assert_eq!(stem("match"), "match");
        assert!(analyze("a I x y").is_empty());
    }

    #[test]
    fn term_counts_are_sorted_and_counted() {
        let counts = analyze_term_counts("Bears bear bear! The bears");
        assert_eq!(counts, vec![("bear".to_string(), 4)]);
    }

    #[test]
    fn fingerprint_is_stable_and_nonzero() {
        let first = analyzer_fingerprint();
        let second = analyzer_fingerprint();
        assert_eq!(first, second);
        assert_eq!(first.len(), 32);
        assert_ne!(first, [0u8; 32]);
    }
}
