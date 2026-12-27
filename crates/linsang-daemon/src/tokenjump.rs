use crate::{
    backend::{ModelBackend, Tokenizer, VocabSnapshot},
    err, Result,
};
use llguidance::{
    api::TopLevelGrammar,
    toktrie::{TokEnv, TokRxInfo, TokTrie, TokenizerEnv},
    Matcher, ParserFactory,
};
use serde_json::Value;
use std::{cell::RefCell, collections::VecDeque, sync::Arc, time::Instant};

struct Environment {
    trie: TokTrie,
    tokenize: Tokenizer,
}
impl TokenizerEnv for Environment {
    fn tok_trie(&self) -> &TokTrie {
        &self.trie
    }
    fn tokenize_bytes(&self, b: &[u8]) -> Vec<u32> {
        // Only the parser asks for canonical tokenization. Never tokenize a
        // fast-forward result again, including when a piece ends mid-codepoint.
        (self.tokenize)(b, false, false).unwrap_or_default()
    }
    fn tokenize_bytes_special(&self, b: &[u8]) -> Vec<u32> {
        (self.tokenize)(b, false, true).unwrap_or_default()
    }
    fn tokenize_is_canonical(&self) -> bool {
        true
    }
}
pub fn tok_env(v: &VocabSnapshot, tokenize: Tokenizer) -> Result<TokEnv> {
    let n = u32::try_from(v.pieces.len()).map_err(err)?;
    if v.special.eos >= n {
        return Err(err("EOS outside vocabulary"));
    }
    let mut info = TokRxInfo::new(n, v.special.eos);
    info.tok_bos = v.special.bos;
    info.tok_end_of_turn = v.special.eot;
    let words: Vec<_> = v
        .pieces
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let mut bytes = Vec::new();
            if p.control || v.is_end(i as u32) || Some(i as u32) == v.special.bos {
                bytes.push(0xff)
            }
            bytes.extend_from_slice(&p.bytes);
            bytes
        })
        .collect();
    Ok(Arc::new(Environment {
        trie: TokTrie::from(&info, &words),
        tokenize,
    }))
}

#[derive(Default, Clone, Debug, serde::Serialize)]
pub struct DecodeTelemetry {
    pub prompt_tokens: usize,
    pub generated_tokens: usize,
    pub forced_tokens: usize,
    pub decode_calls: usize,
    pub tokenjump_pct: f64,
    pub ttft_ms: f64,
    pub total_ms: f64,
    pub tok_per_sec: f64,
    pub prefix_freeze_hit: bool,
}
pub struct Generation {
    pub ids: Vec<u32>,
    pub text: String,
    pub telemetry: DecodeTelemetry,
}
pub struct Decoder {
    factory: ParserFactory,
    // A decoder is bound to one tokenizer. Schema bytes include live IDs.
    templates: RefCell<VecDeque<(blake3::Hash, Matcher)>>,
}
impl Decoder {
    pub fn new(b: &dyn ModelBackend) -> Result<Self> {
        let env = tok_env(b.vocab(), b.tokenizer())?;
        Ok(Self {
            templates: RefCell::default(),
            factory: ParserFactory::new_simple(&env).map_err(err)?,
        })
    }
    fn matcher(&self, schema: &Value) -> Result<Matcher> {
        linsang_deltalock::validate_llguidance_subset(schema)?;
        let bytes = serde_json::to_vec(schema)?;
        if bytes.len() > 256 * 1024 {
            return Err(err("grammar exceeds 256 KiB"));
        }
        let key = blake3::hash(&bytes);
        let mut templates = self.templates.borrow_mut();
        if let Some((_, m)) = templates.iter().find(|(hash, _)| *hash == key) {
            return Ok(m.deep_clone());
        }
        let m = Matcher::new(
            self.factory
                .create_parser(TopLevelGrammar::from_json_schema(schema.clone())),
        );
        if let Some(e) = m.get_error() {
            return Err(err(e));
        }
        if templates.len() >= 8 {
            templates.pop_front();
        }
        templates.push_back((key, m.deep_clone()));
        Ok(m)
    }
    pub fn decode(
        &self,
        b: &mut dyn ModelBackend,
        schema: Option<&Value>,
        jump: bool,
        max_tokens: usize,
        mut t: DecodeTelemetry,
        start: Instant,
    ) -> Result<Generation> {
        let mut matcher = schema.map(|s| self.matcher(s)).transpose()?;
        let mut ids = Vec::new();
        loop {
            if ids.len() >= max_tokens {
                break;
            }
            if let Some(m) = matcher.as_ref() {
                if let Some(e) = m.get_error() {
                    return Err(err(e));
                }
                if m.is_stopped() {
                    break;
                }
            }
            let pos = t
                .prompt_tokens
                .checked_add(ids.len())
                .ok_or_else(|| err("position overflow"))?;
            let mut batch = if jump {
                matcher
                    .as_mut()
                    .map(Matcher::compute_ff_tokens)
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            if batch.is_empty() {
                let mask = matcher
                    .as_mut()
                    .map(Matcher::compute_mask_or_eos)
                    .transpose()
                    .map_err(err)?;
                let n = b.vocab().pieces.len();
                let logits = b.logits()?;
                if logits.len() != n {
                    return Err(err("logit dimension mismatch"));
                }
                let tok = logits
                    .iter()
                    .enumerate()
                    .filter(|(i, x)| {
                        x.is_finite() && mask.as_ref().is_none_or(|m| m.is_allowed(*i as u32))
                    })
                    .max_by(|a, b| a.1.total_cmp(b.1))
                    .ok_or_else(|| err("no allowed token"))?
                    .0 as u32;
                if b.vocab().is_end(tok) {
                    break;
                }
                batch.push(tok);
            } else {
                t.forced_tokens = t
                    .forced_tokens
                    .checked_add(batch.len())
                    .ok_or_else(|| err("token count overflow"))?;
            }
            if pos
                .checked_add(batch.len())
                .is_none_or(|end| end > b.capacity())
            {
                return Err(err("context exhausted"));
            }
            if let Some(m) = &mut matcher {
                for &tok in &batch {
                    m.consume_token(tok).map_err(err)?
                }
            }
            if ids.is_empty() {
                t.ttft_ms = start.elapsed().as_secs_f64() * 1000.
            }
            b.decode_tokens(&batch, pos)?;
            t.decode_calls += 1;
            ids.extend(batch);
            // The next sampling branch reads logits only after this decode.
        }
        let mut bytes = vec![];
        for &id in &ids {
            let p = b
                .vocab()
                .pieces
                .get(id as usize)
                .ok_or_else(|| err("unknown token"))?;
            if !p.control {
                bytes.extend_from_slice(&p.bytes)
            }
        }
        let text = String::from_utf8(bytes).map_err(err)?;
        if schema.is_some() {
            serde_json::from_str::<Value>(&text)?;
        }
        t.generated_tokens = ids.len();
        t.tokenjump_pct = 100. * t.forced_tokens as f64 / ids.len().max(1) as f64;
        t.total_ms = start.elapsed().as_secs_f64() * 1000.;
        t.tok_per_sec = 1000. * ids.len() as f64 / t.total_ms.max(0.001);
        Ok(Generation {
            ids,
            text,
            telemetry: t,
        })
    }
}
pub fn decode_constrained(
    b: &mut dyn ModelBackend,
    schema: &Value,
    prompt_tokens: usize,
    enable_tokenjump: bool,
) -> Result<Generation> {
    Decoder::new(b)?.decode(
        b,
        Some(schema),
        enable_tokenjump,
        512,
        DecodeTelemetry {
            prompt_tokens,
            ..Default::default()
        },
        Instant::now(),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::MockBackend;
    use serde_json::json;
    #[test]
    fn differential() -> Result<()> {
        let schema = json!({"type":"object","properties":{"long_literal_key":{"type":"string","enum":["alpha","beta"]}},"required":["long_literal_key"],"additionalProperties":false});
        let expected = r#"{"long_literal_key":"beta"}"#;
        let run = |jump| -> Result<Generation> {
            let mut b = MockBackend::scripted(expected.as_bytes());
            let g = decode_constrained(&mut b, &schema, 0, jump)?;
            assert_eq!(g.ids, b.history);
            assert_eq!(g.telemetry.decode_calls, b.decode_calls);
            Ok(g)
        };
        let a = run(false)?;
        let b = run(true)?;
        assert_eq!(a.text, expected);
        assert_eq!(a.ids, b.ids);
        assert_eq!(a.text, b.text);
        assert!(b.telemetry.forced_tokens > 0);
        assert!(b.telemetry.decode_calls < a.telemetry.decode_calls);
        Ok(())
    }
    #[test]
    fn utf8_and_capacity() -> Result<()> {
        let mut b = MockBackend::scripted("été".as_bytes());
        let d = Decoder::new(&b)?;
        assert_eq!(
            d.decode(&mut b, None, false, 64, Default::default(), Instant::now())?
                .text,
            "été"
        );
        b.memory_clear();
        b.capacity = 1;
        assert!(d
            .decode(&mut b, None, false, 64, Default::default(), Instant::now())
            .is_err());
        Ok(())
    }
}
