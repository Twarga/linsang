use crate::{err, prefix_freeze::Metadata, Result};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
mod ffi;
pub use ffi::LlamaFfiBackend;

#[derive(Clone, Copy, Debug)]
pub struct SpecialTokens {
    pub bos: Option<u32>,
    pub eos: u32,
    pub eot: Option<u32>,
}
#[derive(Clone)]
pub struct Piece {
    pub bytes: Vec<u8>,
    pub eog: bool,
    pub control: bool,
}
#[derive(Clone)]
pub struct VocabSnapshot {
    pub pieces: Vec<Piece>,
    pub special: SpecialTokens,
}
impl VocabSnapshot {
    pub fn is_end(&self, t: u32) -> bool {
        t == self.special.eos
            || Some(t) == self.special.eot
            || self.pieces.get(t as usize).is_some_and(|p| p.eog)
    }
    pub fn bytes() -> Self {
        let mut pieces: Vec<_> = (0..=255)
            .map(|b| Piece {
                bytes: vec![b],
                eog: false,
                control: false,
            })
            .collect();
        pieces.push(Piece {
            bytes: b"<eos>".to_vec(),
            eog: true,
            control: true,
        });
        Self {
            pieces,
            special: SpecialTokens {
                bos: None,
                eos: 256,
                eot: None,
            },
        }
    }
}
pub type Tokenizer = Arc<dyn Fn(&[u8], bool, bool) -> Result<Vec<u32>> + Send + Sync>;
pub enum BackendCheckpoint {
    State(Vec<u8>),
    Replay(Vec<u32>),
}
pub trait ModelBackend {
    fn metadata(&self) -> &Metadata;
    fn vocab(&self) -> &VocabSnapshot;
    fn special_tokens(&self) -> SpecialTokens {
        self.vocab().special
    }
    fn n_embd(&self) -> usize;
    fn capacity(&self) -> usize;
    fn tokenizer(&self) -> Tokenizer;
    fn tokenize(&self, s: &str, add: bool, parse: bool) -> Result<Vec<u32>> {
        self.tokenizer()(s.as_bytes(), add, parse)
    }
    fn decode_tokens(&mut self, tokens: &[u32], pos: usize) -> Result<()>;
    fn logits(&mut self) -> Result<&[f32]>;
    fn embeddings(&mut self) -> Result<&[f32]>;
    fn set_embeddings(&mut self, on: bool);
    fn lora_load(&mut self, path: &Path) -> Result<()>;
    fn lora_apply(&mut self, stack: &[(PathBuf, f32)]) -> Result<()>;
    fn lora_clear(&mut self) -> Result<()> {
        self.lora_apply(&[])
    }
    fn checkpoint(&mut self, prefix: &[u32]) -> BackendCheckpoint;
    fn restore(&mut self, c: &BackendCheckpoint) -> Result<()>;
    fn memory_clear(&mut self);
}
pub struct MockBackend {
    pub history: Vec<u32>,
    pub decode_calls: usize,
    pub script: Vec<Vec<f32>>,
    pub embedding: Vec<f32>,
    pub embedding_mode: bool,
    pub loaded: Vec<PathBuf>,
    pub active: Vec<(PathBuf, f32)>,
    pub capacity: usize,
    metadata: Metadata,
    vocab: VocabSnapshot,
    default_logits: Vec<f32>,
}
impl MockBackend {
    pub fn new(script: Vec<Vec<f32>>) -> Self {
        let mut default_logits = vec![0.; 257];
        default_logits[256] = 1.;
        Self {
            history: vec![],
            decode_calls: 0,
            script,
            embedding: vec![0.; 2],
            embedding_mode: false,
            loaded: vec![],
            active: vec![],
            capacity: 8192,
            metadata: Metadata::default(),
            vocab: VocabSnapshot::bytes(),
            default_logits,
        }
    }
    pub fn scripted(bytes: &[u8]) -> Self {
        Self::new(
            bytes
                .iter()
                .map(|b| {
                    let mut v = vec![-10.; 257];
                    v[*b as usize] = 10.;
                    v
                })
                .collect(),
        )
    }
}
impl ModelBackend for MockBackend {
    fn metadata(&self) -> &Metadata {
        &self.metadata
    }
    fn vocab(&self) -> &VocabSnapshot {
        &self.vocab
    }
    fn capacity(&self) -> usize {
        self.capacity
    }
    fn n_embd(&self) -> usize {
        self.embedding.len()
    }
    fn tokenizer(&self) -> Tokenizer {
        Arc::new(|b, _, _| Ok(b.iter().map(|x| *x as u32).collect()))
    }
    fn decode_tokens(&mut self, t: &[u32], pos: usize) -> Result<()> {
        if t.is_empty()
            || pos != self.history.len()
            || pos.checked_add(t.len()).is_none_or(|n| n > self.capacity)
            || t.iter().any(|&i| i > 256)
        {
            return Err(err("invalid mock decode"));
        }
        self.history.extend_from_slice(t);
        self.decode_calls += 1;
        Ok(())
    }
    fn logits(&mut self) -> Result<&[f32]> {
        Ok(self
            .script
            .get(self.history.len())
            .unwrap_or(&self.default_logits))
    }
    fn embeddings(&mut self) -> Result<&[f32]> {
        if !self.embedding_mode {
            return Err(err("embeddings off"));
        }
        Ok(&self.embedding)
    }
    fn set_embeddings(&mut self, on: bool) {
        self.embedding_mode = on
    }
    fn lora_load(&mut self, path: &Path) -> Result<()> {
        self.loaded.push(path.into());
        Ok(())
    }
    fn lora_apply(&mut self, s: &[(PathBuf, f32)]) -> Result<()> {
        if s.iter().any(|(p, _)| !self.loaded.contains(p)) {
            return Err(err("unknown adapter"));
        }
        self.active = s.to_vec();
        Ok(())
    }
    fn checkpoint(&mut self, _: &[u32]) -> BackendCheckpoint {
        BackendCheckpoint::State(self.history.iter().flat_map(|n| n.to_le_bytes()).collect())
    }
    fn restore(&mut self, c: &BackendCheckpoint) -> Result<()> {
        self.memory_clear();
        match c {
            BackendCheckpoint::Replay(t) => self.decode_tokens(t, 0),
            BackendCheckpoint::State(b) => {
                if !b.len().is_multiple_of(4) {
                    return Err(err("mock state"));
                }
                self.history = b
                    .chunks_exact(4)
                    .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
                    .collect();
                Ok(())
            }
        }
    }
    fn memory_clear(&mut self) {
        self.history.clear()
    }
}
