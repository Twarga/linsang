use super::*;
use libloading::Library;
use std::{
    collections::HashMap,
    ffi::{c_char, c_void, CString},
    fs::File,
    slice,
};

type Handle = *mut c_void;
type I = i32;
// Keep the complete ABI in one table, including ownership of the library.
macro_rules! api {
    ($($name:ident($($arg:ty),*) $(-> $ret:ty)?;)+) => {
        struct Api {
            $($name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)+
            _library: Library,
        }

        impl Api {
            fn open(path: &Path) -> Result<Self> {
                // SAFETY: the operator supplies a trusted native ABI-1 library.
                // Each symbol has the signature declared by the C shim.
                unsafe {
                    let lib = Library::new(path)
                        .map_err(|e| err(format!("shim {}: {e}", path.display())))?;
                    let version = lib.get::<unsafe extern "C" fn() -> I>(b"ls_abi_version")
                        .map_err(err)?;
                    if version() != 1 {
                        return Err(err("expected linsang shim ABI 1"));
                    }
                    Ok(Self {
                        $($name: *lib.get(concat!("ls_", stringify!($name)).as_bytes())
                            .map_err(err)?,)+
                        _library: lib,
                    })
                }
            }
        }
    }
}
api! {
    init();
    shutdown();
    supports_gpu_offload() -> I;
    model_load(*const c_char, I) -> Handle;
    model_free(Handle);
    ctx_new(Handle, I, I) -> Handle;
    ctx_free(Handle);
    n_vocab(Handle) -> I;
    n_embd(Handle) -> I;
    special_tokens(Handle, *mut I, *mut I, *mut I) -> I;
    token_info(Handle, I, *mut u8, I, *mut I, *mut I) -> I;
    tokenize(Handle, *const u8, I, *mut I, I, I, I) -> I;
    lora_load(Handle, *const c_char) -> Handle;
    lora_free(Handle);
    lora_apply(Handle, *mut Handle, *mut f32, I) -> I;
    decode_tokens(Handle, *const I, I, I) -> I;
    get_logits(Handle, *mut I) -> *const f32;
    set_embeddings(Handle, I);
    get_embeddings(Handle, *mut I) -> *const f32;
    state_size(Handle) -> usize;
    state_save(Handle, *mut u8, usize) -> usize;
    state_restore(Handle, *const u8, usize) -> I;
    memory_clear(Handle);
}

fn path_str(p: &Path) -> Result<CString> {
    CString::new(p.to_str().ok_or_else(|| err("non-UTF8 path"))?).map_err(err)
}
pub fn digest(p: &Path) -> Result<[u8; 32]> {
    Ok(*blake3::Hasher::new()
        .update_reader(File::open(p)?)?
        .finalize()
        .as_bytes())
}
struct Model {
    api: Api,
    raw: Handle,
}
// SAFETY: only immutable llama vocabulary tokenization is shared across threads.
// Context and adapters remain confined to LlamaFfiBackend.
unsafe impl Send for Model {}
// SAFETY: llama_tokenize reads immutable vocab, all scratch buffers are per call.
unsafe impl Sync for Model {}
impl Drop for Model {
    fn drop(&mut self) {
        // SAFETY: last model reference, after the context and tokenizer are gone.
        unsafe {
            (self.api.model_free)(self.raw);
            (self.api.shutdown)()
        }
    }
}
impl Model {
    fn tokenize(&self, b: &[u8], add: bool, parse: bool) -> Result<Vec<u32>> {
        let len = I::try_from(b.len()).map_err(err)?;
        let mut out = vec![
            0;
            b.len()
                .checked_add(8)
                .ok_or_else(|| err("tokenizer overflow"))?
        ];
        for _ in 0..2 {
            let cap = I::try_from(out.len()).map_err(err)?;
            // SAFETY: byte and token capacities match the buffers; model is live.
            let n = unsafe {
                (self.api.tokenize)(
                    self.raw,
                    b.as_ptr(),
                    len,
                    out.as_mut_ptr(),
                    cap,
                    add.into(),
                    parse.into(),
                )
            };
            if (0..=cap).contains(&n) {
                out.truncate(n as usize);
                return out
                    .into_iter()
                    .map(|t| u32::try_from(t).map_err(err))
                    .collect();
            }
            let needed = n
                .checked_neg()
                .filter(|x| *x > cap && *x <= 16_777_216)
                .ok_or_else(|| err("tokenization failed"))?;
            out.resize(needed as usize, 0);
        }
        Err(err("tokenization capacity"))
    }
    fn snapshot(&self) -> Result<(VocabSnapshot, usize)> {
        let a = &self.api;
        let (mut bos, mut eos, mut eot) = (-1, -1, -1);
        // SAFETY: live model, exclusive output slots and bounded scratch space.
        unsafe {
            let count = (a.n_vocab)(self.raw);
            let dim = (a.n_embd)(self.raw);
            if !(1..=1_048_576).contains(&count)
                || !(1..=1_048_576).contains(&dim)
                || (a.special_tokens)(self.raw, &mut bos, &mut eos, &mut eot) != 0
                || !(0..count).contains(&eos)
            {
                return Err(err("invalid model vocabulary"));
            }
            let special = SpecialTokens {
                bos: bos.try_into().ok(),
                eos: eos as u32,
                eot: eot.try_into().ok(),
            };
            let mut pieces = Vec::new();
            let mut buf = vec![0; 65536];
            for t in 0..count {
                let (mut end, mut ctrl) = (0, 0);
                let n = (a.token_info)(self.raw, t, buf.as_mut_ptr(), 65536, &mut end, &mut ctrl);
                let bytes = buf
                    .get(..n as usize)
                    .ok_or_else(|| err(format!("invalid token piece {t}")))?
                    .to_vec();
                pieces.push(Piece {
                    bytes,
                    eog: end != 0,
                    control: ctrl != 0,
                });
            }
            Ok((VocabSnapshot { pieces, special }, dim as usize))
        }
    }
}
pub struct LlamaFfiBackend {
    model: Arc<Model>,
    ctx: Handle,
    adapters: HashMap<PathBuf, Handle>,
    metadata: Metadata,
    vocab: VocabSnapshot,
    dim: usize,
    capacity: usize,
    gpu_offload_supported: bool,
    ready: bool,
    embedding_mode: bool,
}
impl Drop for LlamaFfiBackend {
    fn drop(&mut self) {
        // SAFETY: unique context, each adapter owned once; release before Model.
        unsafe {
            let a = &self.model.api;
            (a.ctx_free)(self.ctx);
            for (_, p) in self.adapters.drain() {
                (a.lora_free)(p)
            }
        }
    }
}
impl LlamaFfiBackend {
    /// # Safety
    /// The shim and its transitive libraries must be trusted and implement ABI 1.
    pub unsafe fn load(
        shim: &Path,
        path: &Path,
        capacity: i32,
        threads: i32,
        layers: i32,
    ) -> Result<Self> {
        if !path.is_file() {
            return Err(err(format!("missing model {}", path.display())));
        }
        let api = Api::open(shim)?;
        let name = path_str(path)?;
        let base = digest(path)?;
        // SAFETY: validated ABI, terminated path lives through load, balanced init.
        let (model, gpu_offload_supported, effective_layers) = unsafe {
            (api.init)();
            let gpu_offload_supported = (api.supports_gpu_offload)() != 0;
            let effective_layers = if gpu_offload_supported { layers } else { 0 };
            let raw = (api.model_load)(name.as_ptr(), effective_layers);
            if raw.is_null() {
                (api.shutdown)();
                return Err(err(format!("cannot load model {}", path.display())));
            }
            (
                Arc::new(Model { api, raw }),
                gpu_offload_supported,
                effective_layers,
            )
        };
        let (vocab, dim) = model.snapshot()?;
        let mut h = blake3::Hasher::new();
        for p in &vocab.pieces {
            h.update(&(p.bytes.len() as u64).to_le_bytes());
            h.update(&p.bytes);
            h.update(&[p.control.into(), p.eog.into()]);
        }
        let metadata = Metadata {
            llama_cpp_commit: std::env::var("LINSANG_LLAMA_COMMIT")
                .unwrap_or_else(|_| "827466b".into()),
            state_abi_version: 1,
            base_gguf_blake3: base,
            tokenizer_blake3: *h.finalize().as_bytes(),
            ctx_config: [capacity, threads, effective_layers, 128, 128, 1]
                .into_iter()
                .flat_map(I::to_le_bytes)
                .collect(),
            kv_quant_types: b"default".to_vec(),
            rope_and_sliding_window_config: b"model-default".to_vec(),
            backend_build_flags: [
                digest(shim)?.as_slice(),
                std::env::var("LINSANG_BACKEND_FLAGS")
                    .unwrap_or_default()
                    .as_bytes(),
            ]
            .concat(),
        };
        // SAFETY: model remains owned by backend for context lifetime.
        let ctx = unsafe { (model.api.ctx_new)(model.raw, capacity, threads) };
        if ctx.is_null() {
            return Err(err("llama context creation failed"));
        }
        Ok(Self {
            model,
            ctx,
            adapters: HashMap::new(),
            metadata,
            vocab,
            dim,
            capacity: capacity as usize,
            gpu_offload_supported,
            ready: false,
            embedding_mode: false,
        })
    }
    pub fn supports_gpu_offload(&self) -> bool {
        self.gpu_offload_supported
    }
    fn output(&mut self, embedding: bool) -> Result<&[f32]> {
        if !self.ready || embedding != self.embedding_mode {
            return Err(err("no fresh model output"));
        }
        let a = &self.model.api;
        let mut n = 0;
        let (get, expected) = if embedding {
            (a.get_embeddings, self.dim)
        } else {
            (a.get_logits, self.vocab.pieces.len())
        };
        // SAFETY: successful decode in matching mode. Borrow prevents mutation
        // until the returned native view is dropped.
        unsafe {
            let p = get(self.ctx, &mut n);
            if p.is_null() || n as usize != expected {
                return Err(err("missing llama output"));
            }
            Ok(slice::from_raw_parts(p, expected))
        }
    }
}
impl ModelBackend for LlamaFfiBackend {
    fn metadata(&self) -> &Metadata {
        &self.metadata
    }
    fn vocab(&self) -> &VocabSnapshot {
        &self.vocab
    }
    fn n_embd(&self) -> usize {
        self.dim
    }
    fn capacity(&self) -> usize {
        self.capacity
    }
    fn tokenizer(&self) -> Tokenizer {
        let m = self.model.clone();
        Arc::new(move |b, a, p| m.tokenize(b, a, p))
    }
    fn decode_tokens(&mut self, t: &[u32], pos: usize) -> Result<()> {
        if t.is_empty()
            || pos.checked_add(t.len()).is_none_or(|n| n > self.capacity)
            || t.iter().any(|&x| x as usize >= self.vocab.pieces.len())
        {
            return Err(err("context exhausted or invalid token"));
        }
        let ids: Vec<_> = t.iter().map(|&x| x as I).collect();
        // SAFETY: token IDs and positions bounded by model and i32 context.
        let rc = unsafe {
            (self.model.api.decode_tokens)(self.ctx, ids.as_ptr(), ids.len() as I, pos as I)
        };
        self.ready = rc == 0;
        if !self.ready {
            return Err(err(format!("llama decode failed ({rc})")));
        }
        Ok(())
    }
    fn logits(&mut self) -> Result<&[f32]> {
        self.output(false)
    }
    fn embeddings(&mut self) -> Result<&[f32]> {
        self.output(true)
    }
    fn set_embeddings(&mut self, on: bool) {
        // SAFETY: exclusive live context.
        unsafe { (self.model.api.set_embeddings)(self.ctx, on.into()) }
        self.embedding_mode = on;
        self.ready = false;
    }
    fn lora_load(&mut self, path: &Path) -> Result<()> {
        if self.adapters.contains_key(path) {
            return Ok(());
        }
        let name = path_str(path)?;
        // SAFETY: model owns lifetime of loaded adapter, valid C path.
        let p = unsafe { (self.model.api.lora_load)(self.model.raw, name.as_ptr()) };
        if p.is_null() {
            return Err(err(format!("cannot load adapter {}", path.display())));
        }
        self.adapters.insert(path.into(), p);
        Ok(())
    }
    fn lora_apply(&mut self, s: &[(PathBuf, f32)]) -> Result<()> {
        for (_, scale) in s {
            if !scale.is_finite() {
                return Err(err("invalid scale"));
            }
        }
        self.memory_clear();
        // SAFETY: live context; clearing active adapters before freeing inactive ones.
        let rc = unsafe {
            (self.model.api.lora_apply)(self.ctx, std::ptr::null_mut(), std::ptr::null_mut(), 0)
        };
        if rc != 0 {
            return Err(err("adapter detach failed"));
        }
        if s.is_empty() {
            return Ok(());
        }
        // Free inactive adapters before loading any new one to avoid VmHWM spikes.
        let remove_keys: Vec<PathBuf> = self
            .adapters
            .keys()
            .filter(|path| !s.iter().any(|(req, _)| req == *path))
            .cloned()
            .collect();
        for key in remove_keys {
            if let Some(handle) = self.adapters.remove(&key) {
                // SAFETY: detached above; each adapter handle is owned once.
                unsafe { (self.model.api.lora_free)(handle) };
            }
        }
        for (p, _) in s {
            if !self.adapters.contains_key(p) {
                self.lora_load(p)?;
            }
        }
        let n = I::try_from(s.len()).map_err(err)?;
        let mut handles = Vec::with_capacity(s.len());
        let mut scales = Vec::with_capacity(s.len());
        for (p, scale) in s {
            handles.push(
                *self
                    .adapters
                    .get(p)
                    .ok_or_else(|| err("adapter not loaded"))?,
            );
            scales.push(*scale);
        }
        // SAFETY: both arrays have n entries, all adapters retained by self.
        let rc = unsafe {
            (self.model.api.lora_apply)(self.ctx, handles.as_mut_ptr(), scales.as_mut_ptr(), n)
        };
        if rc != 0 {
            return Err(err("adapter switch failed"));
        }
        Ok(())
    }
    fn checkpoint(&mut self, prefix: &[u32]) -> BackendCheckpoint {
        let a = &self.model.api;
        // SAFETY: sequence 0 is live and output capacity equals allocation.
        unsafe {
            let n = (a.state_size)(self.ctx);
            if (1..=268435456).contains(&n) {
                let mut b = vec![0; n];
                if (a.state_save)(self.ctx, b.as_mut_ptr(), n) == n {
                    return BackendCheckpoint::State(b);
                }
            }
        }
        BackendCheckpoint::Replay(prefix.to_vec())
    }
    fn restore(&mut self, c: &BackendCheckpoint) -> Result<()> {
        self.memory_clear();
        match c {
            BackendCheckpoint::Replay(t) => self.decode_tokens(t, 0),
            BackendCheckpoint::State(b) => {
                // SAFETY: local sequence buffer is borrowed for its exact length.
                if unsafe { (self.model.api.state_restore)(self.ctx, b.as_ptr(), b.len()) } != 0 {
                    return Err(err("state restore failed"));
                }
                Ok(())
            }
        }
    }
    fn memory_clear(&mut self) {
        // SAFETY: exclusive live context, no outstanding output views.
        unsafe { (self.model.api.memory_clear)(self.ctx) }
        self.ready = false;
    }
}
