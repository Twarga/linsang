use crate::{
    autogear::{self, AutoGearProfile},
    backend::{BackendCheckpoint, ModelBackend},
    err,
    prefix_freeze::{Digest, PrefixFreeze},
    probe::Probe,
    tokenjump::{DecodeTelemetry, Decoder},
    Result,
};
use linsang_deltalock::{self as delta, PatchBatch, PatchHistory};
use linsang_docvault as doc;
use linsang_microindex::{MicroIndex, SearchMode};
use linsang_siteforge::{self as site, SiteDocument};
use linsang_zeropack::{ImmutablePackStore, SectionType as S, ZeroPackError, ZeroPackPack};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

#[derive(Default)]
struct Lens {
    mounted: bool,
    adapter: Option<(PathBuf, Digest)>,
    system: Option<String>,
    schema: Option<Value>,
    probe: Option<Probe>,
    index: Option<MicroIndex>,
    pack: Option<ZeroPackPack>,
}
fn section(pack: &ZeroPackPack, t: S) -> Result<Option<&[u8]>> {
    match pack.raw_section(t) {
        Ok(b) => Ok(Some(b)),
        Err(ZeroPackError::Missing(_)) => Ok(None),
        Err(e) => Err(e.into()),
    }
}
impl Lens {
    fn read(pack: ZeroPackPack, base: Digest) -> Result<Self> {
        let types: Vec<_> = pack.sections().iter().map(|e| e.section_type).collect();
        pack.kind()
            .validate_base_model_lock(&types, pack.header().base_model_blake3)?;
        let lock = pack.header().base_model_blake3;
        if pack.kind().requires_base_model_lock(&types) {
            if lock != base {
                return Err(err("pack requires a different base GGUF"));
            }
        } else if lock != [0; 32] && lock != base {
            return Err(err("pack requires a different base GGUF"));
        }
        let system = section(&pack, S::PromptSystem)?
            .map(|b| std::str::from_utf8(b).map(str::to_owned))
            .transpose()
            .map_err(err)?;
        let schema = section(&pack, S::GrammarSchema)?
            .map(serde_json::from_slice::<Value>)
            .transpose()?;
        if let Some(s) = &schema {
            delta::validate_llguidance_subset(s)?
        }
        let probe = section(&pack, S::ProbeHead)?
            .map(Probe::from_bytes)
            .transpose()?;
        let index = section(&pack, S::MicroIndexDb)?
            .map(MicroIndex::from_bytes)
            .transpose()?;
        let has_index = index.is_some();
        Ok(Self {
            mounted: true,
            system,
            schema,
            probe,
            index,
            // Only retain the owned pack handle for KB packs that lazily decompress blocks.
            pack: if has_index { Some(pack) } else { None },
            adapter: None,
        })
    }
}
pub fn system_prompt(s: &str) -> String {
    format!("<|im_start|>system\n{s}<|im_end|>\n")
}
pub fn turn_prompt(s: &str) -> String {
    format!("<|im_start|>user\n{s}<|im_end|>\n<|im_start|>assistant\n<think></think>")
}
fn clean(s: &str) -> &str {
    s.trim().trim_start_matches("</think>").trim()
}
pub const DOCVAULT_SYSTEM: &str = "You extract documents into strict JSON ONLY (no markdown, no prose, no duplicate keys). Use exact integer cents (*_cents) and milli-units (quantity_milli: 1.0 = 1000, 0.5 = 500). Dates must be YYYY-MM-DD. Currency must be uppercase ISO-4217 (e.g. USD, EUR, GBP, MAD). Schemas:\n1) {\"doc_type\":\"invoice\",\"vendor_name\":str,\"vendor_tax_id\":str|null,\"invoice_number\":str,\"invoice_date\":str,\"due_date\":str|null,\"currency\":str,\"line_items\":[{\"description\":str,\"quantity_milli\":int,\"unit_price_cents\":int,\"line_total_cents\":int}],\"subtotal_cents\":int,\"tax_cents\":int,\"discount_cents\":int,\"total_cents\":int,\"payment_terms\":str|null}\n2) {\"doc_type\":\"receipt\",\"merchant_name\":str,\"receipt_date\":str,\"currency\":str,\"items\":[{\"description\":str,\"quantity_milli\":int,\"unit_price_cents\":int,\"line_total_cents\":int}],\"tax_cents\":int,\"tip_cents\":int,\"total_cents\":int,\"payment_method\":str|null}\n3) {\"doc_type\":\"contract_summary\",\"title\":str,\"parties\":[str,...],\"effective_date\":str,\"expiration_date\":str|null,\"currency\":str|null,\"contract_value_cents\":int|null,\"auto_renew\":bool,\"governing_law\":str|null,\"key_obligations\":[str,...]}";
pub const SITEFORGE_GEN_SYSTEM: &str = "You emit a strict SiteDocument JSON object ONLY (no markdown, no prose, no duplicate keys). Top-level fields: schema_version (1), revision (0), lang (\"en\"), page_title, meta_description, theme {\"ramp\":\"warm|graphite|ink\",\"mode\":\"dark|light\",\"accent_hex\":\"#RRGGBB\",\"font_pairing\":\"technical|warm_human|editorial|bold_craft\"}, blocks [{\"id\":\"blk_...\",\"block\":{\"kind\":\"<kind>\",...}}]. Allowed block kinds: nav_quiet, hero_split, hero_editorial, metric_strip, logo_bar, feature_asymmetric, feature_grid, architecture_diagram, benchmark_table, code_showcase, workflow_steps, comparison_split, testimonial_quote, pricing_tiers, faq_accordion, cta_band, changelog_feed, footer_minimal. Include exactly 1 hero block and 1 footer_minimal block. No emojis, no exclamation marks in chrome, no hype words (supercharge, revolutionize, game-changing, unlock the power, seamless magic).";
pub const SITEFORGE_PATCH_SYSTEM: &str = "You emit a strict DeltaLock PatchBatch JSON object ONLY (no markdown, no prose, no duplicate keys). Format: {\"base_revision\":<int>,\"ops\":[...]}. Allowed ops:\n- {\"op\":\"update\",\"target_id\":\"blk_...\",\"fields\":{...}}\n- {\"op\":\"insert_after\",\"after_id\":\"blk_...\"|null,\"node\":{\"id\":\"blk_...\",\"kind\":\"<kind>\",\"props\":{...}}}\n- {\"op\":\"remove\",\"target_id\":\"blk_...\"}\n- {\"op\":\"move\",\"target_id\":\"blk_...\",\"after_id\":\"blk_...\"|null}\n- {\"op\":\"set_meta\",\"key\":str,\"value\":any}\nUse the exact base_revision provided and never modify untouched section IDs.";
pub const HUMANVOICE_SYSTEM: &str = "Write one natural, authentic tweet matching the prompt. Output only the tweet text with no quotes, hashtags spam, or preamble.";
pub const ROUTE_MAX_TOKENS: usize = 48;

fn defaults(id: &str) -> (&'static str, Option<Value>) {
    match id {
        "docvault" => (DOCVAULT_SYSTEM, Some(crate::schemas::docvault())),
        "siteforge" => (SITEFORGE_GEN_SYSTEM, Some(crate::schemas::siteforge())),
        _ => (HUMANVOICE_SYSTEM, None),
    }
}
fn default_max_tokens(id: &str) -> usize {
    match id {
        "docvault" => 512,
        "siteforge" => 1408,
        "humanvoice" => 128,
        _ => 512,
    }
}

pub struct Engine<B> {
    pub backend: B,
    pub profile: AutoGearProfile,
    pub tokenjump: bool,
    pub freeze: bool,
    pub last: Option<DecodeTelemetry>,
    pub switch_ms: f64,
    pub force_cold: bool,
    decoder: Decoder,
    cache: PrefixFreeze,
    root: PathBuf,
    lenses: BTreeMap<String, Lens>,
    route_probe: Option<Probe>,
    site: Option<(SiteDocument, PatchHistory)>,
}
impl<B: ModelBackend> Engine<B> {
    pub fn new(backend: B, root: PathBuf, cache: &Path, profile: AutoGearProfile) -> Result<Self> {
        let decoder = Decoder::new(&backend)?;
        let mut e = Self {
            backend,
            profile,
            tokenjump: false,
            freeze: false,
            last: None,
            switch_ms: 0.,
            force_cold: false,
            decoder,
            cache: PrefixFreeze::new(cache, 512 * 1024 * 1024),
            root,
            lenses: BTreeMap::new(),
            route_probe: None,
            site: None,
        };
        let dir = e.root.join("packs");
        if dir.exists() {
            for entry in fs::read_dir(dir)? {
                let p = entry?.path();
                if p.join("active").is_file() {
                    e.mount(
                        p.file_name()
                            .and_then(|s| s.to_str())
                            .ok_or_else(|| err("invalid pack id"))?,
                    )?
                }
            }
        }
        Ok(e)
    }
    pub fn set_probe(&mut self, p: &Path) -> Result<()> {
        let probe = Probe::from_bytes(&fs::read(p)?)?;
        if probe.in_dim != self.backend.n_embd() {
            return Err(err("route probe input mismatch"));
        }
        self.route_probe = Some(probe);
        Ok(())
    }
    pub fn adapter(&mut self, id: &str, path: &Path) -> Result<()> {
        if !path.is_file() {
            return Err(err(format!("missing adapter {}", path.display())));
        }
        let hash = *blake3::Hasher::new()
            .update_reader(fs::File::open(path)?)?
            .finalize()
            .as_bytes();
        self.lenses.entry(id.into()).or_default().adapter = Some((path.into(), hash));
        Ok(())
    }
    fn mount(&mut self, id: &str) -> Result<()> {
        let pack = ImmutablePackStore::new(&self.root).open_active(id)?;
        let generation = blake3::Hash::from(pack.header().header_dir_blake3).to_string();
        let adapter = section(&pack, S::LoraGguf)?.map(|b| {
            (
                self.root
                    .join("packs")
                    .join(id)
                    .join(generation)
                    .join("lora.gguf"),
                *blake3::hash(b).as_bytes(),
            )
        });
        let mut lens = Lens::read(pack, self.backend.metadata().base_gguf_blake3)?;
        if let Some((path, _)) = &adapter {
            if !path.is_file() {
                return Err(err(format!("missing adapter {}", path.display())));
            }
        }
        lens.adapter = adapter;
        self.lenses.insert(id.into(), lens);
        Ok(())
    }
    pub fn install(&mut self, id: &str, path: &Path) -> Result<Value> {
        if !path.is_file() {
            return Err(err("expected a pack file"));
        }
        let base = self.backend.metadata().base_gguf_blake3;
        let p = ImmutablePackStore::new(&self.root).install_validated(
            path,
            id,
            |staged_pack, _staged_lora| -> Result<()> {
                Lens::read(staged_pack.clone(), base)?;
                Ok(())
            },
        )?;
        self.mount(id)?;
        Ok(json!({"id":id,"generation":p.generation}))
    }
    pub fn packs(&self) -> Vec<&str> {
        self.lenses
            .iter()
            .filter(|(_, l)| l.mounted)
            .map(|(k, _)| k.as_str())
            .collect()
    }
    pub fn telemetry(&self) -> Value {
        let (rss, hwm) = autogear::rss();
        json!({"rss_mib":rss,"hwm_mib":hwm,"autogear":self.profile,"active_packs":self.packs(),"last_decode":self.last,"switch_ms":self.switch_ms})
    }
    pub fn route(&mut self, text: &str) -> Result<Value> {
        let p = self
            .route_probe
            .as_ref()
            .or_else(|| self.lenses.get("route").and_then(|l| l.probe.as_ref()))
            .or_else(|| self.lenses.values().find_map(|l| l.probe.as_ref()))
            .ok_or_else(|| err("missing route probe"))?;
        let b = &mut self.backend;
        b.memory_clear();
        b.lora_clear()?;
        b.set_embeddings(true);
        let result = (|| -> Result<Value> {
            let mut ids = b.tokenize(text, true, false)?;
            if ids.is_empty() {
                return Err(err("empty route input"));
            }
            ids.truncate(ROUTE_MAX_TOKENS);
            b.decode_tokens(&ids, 0)?;
            Ok(serde_json::to_value(p.classify(b.embeddings()?)?)?)
        })();
        b.set_embeddings(false);
        b.memory_clear();
        result
    }
    pub fn query(&self, id: Option<&str>, q: &str, budget: usize) -> Result<Value> {
        let lens = match id {
            Some(id) => self.lenses.get(id),
            None => self.lenses.values().find(|l| l.index.is_some()),
        }
        .ok_or_else(|| err("no knowledge pack"))?;
        let index = lens.index.as_ref().ok_or_else(|| err("missing index"))?;
        if let Some(pack) = &lens.pack {
            pack.kb_block(0)?;
        }
        let mut cap = budget.min(450);
        loop {
            let packet = index.build_evidence(q, 8, SearchMode::Bm25Only, cap)?;
            let n = self.backend.tokenize(&packet.rendered, false, false)?.len();
            if n <= budget.min(450) {
                return Ok(serde_json::to_value(packet)?);
            }
            cap = cap
                .checked_div(2)
                .filter(|c| *c > 0)
                .ok_or_else(|| err("evidence exceeds budget"))?;
        }
    }
    pub fn prepare(&mut self, id: &str, user: &str) -> Result<DecodeTelemetry> {
        let start = Instant::now();
        self.last = None;
        let lens = self.lenses.get(id);
        let (system, _) = defaults(id);
        let system = lens.and_then(|l| l.system.as_deref()).unwrap_or(system);
        let b = &mut self.backend;
        b.memory_clear();
        let mut stack = vec![];
        if let Some((path, hash)) = lens.and_then(|l| l.adapter.as_ref()) {
            b.lora_apply(&[(path.clone(), 1.)])?;
            stack.push((*hash, 1.));
        } else {
            b.lora_clear()?
        }
        let prefix = b.tokenize(&system_prompt(system), true, true)?;
        let suffix = b.tokenize(&turn_prompt(user), false, true)?;
        let prompt_tokens = prefix
            .len()
            .checked_add(suffix.len())
            .filter(|n| *n < b.capacity())
            .ok_or_else(|| err("prompt too long"))?;
        let key = b.metadata().key(&stack, &prefix);
        let mut t = DecodeTelemetry {
            prompt_tokens,
            ..Default::default()
        };
        // llama sequence state does not include output logits. Validate the
        // restored state by actually evaluating the uncached suffix.
        if self.freeze && !self.force_cold {
            if let Ok(Some(state)) = self.cache.load(key) {
                if b.restore(&BackendCheckpoint::State(state)).is_ok() {
                    t.decode_calls += 1;
                    t.prefix_freeze_hit = b.decode_tokens(&suffix, prefix.len()).is_ok()
                        && b.logits().is_ok_and(|v| {
                            !v.is_empty()
                                && v.iter().any(|x| x.is_finite())
                                && !v.iter().any(|x| x.is_nan())
                        });
                }
            }
        }
        if !t.prefix_freeze_hit {
            b.memory_clear();
            b.decode_tokens(&prefix, 0)?;
            t.decode_calls += 1;
            if self.freeze {
                if let BackendCheckpoint::State(blob) = b.checkpoint(&prefix) {
                    let _ = self.cache.save(key, &blob);
                }
            }
            b.decode_tokens(&suffix, prefix.len())?;
            t.decode_calls += 1;
        }
        self.switch_ms = start.elapsed().as_secs_f64() * 1000.;
        Ok(t)
    }
    fn generate(&mut self, id: &str, user: &str, grammar: Option<&Value>) -> Result<String> {
        let start = Instant::now();
        let t = self.prepare(id, user)?;
        let lens = self.lenses.get(id);
        let (_, schema) = defaults(id);
        let schema = grammar
            .or_else(|| lens.and_then(|l| l.schema.as_ref()))
            .or(schema.as_ref());
        let g = self.decoder.decode(
            &mut self.backend,
            schema,
            self.tokenjump,
            default_max_tokens(id),
            t,
            start,
        )?;
        self.last = Some(g.telemetry);
        Ok(clean(&g.text).to_owned())
    }
    fn repair<T>(
        &mut self,
        id: &str,
        prompt: &str,
        schema: Option<&Value>,
        verify: impl Fn(&str) -> Result<T>,
    ) -> Result<T> {
        let mut request = prompt.to_owned();
        for attempt in 0..=delta::MAX_MICRO_REPAIR_RETRIES {
            match self
                .generate(id, &request, schema)
                .and_then(|raw| verify(&raw))
            {
                Ok(v) => return Ok(v),
                Err(e) => {
                    self.backend.memory_clear();
                    if attempt == delta::MAX_MICRO_REPAIR_RETRIES {
                        return Err(e);
                    }
                    request = format!(
                        "{prompt}\nCorrect the previous JSON. Verification failed: {e:.512}"
                    );
                }
            }
        }
        unreachable!()
    }
    pub fn write(&mut self, prompt: &str) -> Result<Value> {
        Ok(json!({"text":self.generate("humanvoice",prompt,None)?}))
    }
    pub fn extract(&mut self, prompt: &str, format: &str) -> Result<Value> {
        if !matches!(format, "csv" | "json") {
            return Err(err("expected json or csv"));
        }
        self.repair("docvault", prompt, None, |s| {
            let d = doc::parse_extracted_document(s)?;
            let r = doc::verify_document(&d);
            if !r.passed {
                return Err(err(format!("{:?}", r.errors)));
            }
            if format == "csv" {
                Ok(json!({"csv":doc::to_csv(&[d],true)}))
            } else {
                Ok(serde_json::to_value(d)?)
            }
        })
    }
    pub fn site_generate(&mut self, prompt: &str) -> Result<Value> {
        let (d, out) = self.repair("siteforge", prompt, None, |s| {
            delta::validate_no_duplicate_keys(s, 64, 1024 * 1024)?;
            let d: SiteDocument = serde_json::from_str(s)?;
            let out = render(&d)?;
            Ok((d, out))
        })?;
        let history = PatchHistory::new(d.to_tracked_document()?, 32, Default::default());
        self.site = Some((d, history));
        Ok(out)
    }
    pub fn patch(&mut self, raw: &str) -> Result<Value> {
        let (d, h) = self.site.as_ref().ok_or_else(|| err("no active site"))?;
        let (d, h, out) = patched(d, h, raw)?;
        self.site = Some((d, h));
        Ok(out)
    }
    pub fn site_edit(&mut self, instruction: &str) -> Result<Value> {
        let (d, h) = self.site.clone().ok_or_else(|| err("no active site"))?;
        let schema =
            delta::build_patch_schema(&d.to_tracked_document()?, &site::BlockKind::ALL_NAMES, 16);
        let request = format!(
            "Return a DeltaLock patch for {}.\n{instruction}",
            serde_json::to_string(&d)?
        );
        let (d, h, out) = self.repair("siteforge", &request, Some(&schema), |raw| {
            patched(&d, &h, raw)
        })?;
        self.site = Some((d, h));
        Ok(out)
    }
    pub fn undo(&mut self) -> Result<Value> {
        let (prev, mut h) = self.site.clone().ok_or_else(|| err("no active site"))?;
        let mut d =
            SiteDocument::from_tracked_document(h.undo().ok_or_else(|| err("nothing to undo"))?)?;
        d.revision = prev
            .revision
            .checked_add(1)
            .ok_or_else(|| err("revision overflow"))?;
        let out = render(&d)?;
        self.site = Some((d, h));
        Ok(out)
    }
}
fn patched(
    d: &SiteDocument,
    h: &PatchHistory,
    raw: &str,
) -> Result<(SiteDocument, PatchHistory, Value)> {
    delta::validate_no_duplicate_keys(raw, 64, 256 * 1024)?;
    let mut batch: PatchBatch = serde_json::from_str(raw)?;
    if batch.base_revision != d.revision {
        return Err(err("stale revision"));
    }
    // Undo moves the history cursor back but never rolls back public revisions.
    let mut history = h.clone();
    batch.base_revision = history.current().revision;
    let mut next = SiteDocument::from_tracked_document(history.commit(&batch)?)?;
    next.revision = d
        .revision
        .checked_add(1)
        .ok_or_else(|| err("revision overflow"))?;
    let output = render(&next)?;
    Ok((next, history, output))
}
fn render(d: &SiteDocument) -> Result<Value> {
    let r = site::verify_site(d);
    if !r.passed {
        return Err(err(format!("{:?}", r.errors)));
    }
    let compiled = site::compile_site(d)?;
    Ok(json!({"document":d,"html":compiled.html,"score":r.score}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::MockBackend;
    use linsang_microindex::{ArticleInput, SectionInput};
    use linsang_zeropack::{Compression, ModuleKind, ZeroPackWriter};
    fn root(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!("linsang-{label}-{}", std::process::id()))
    }
    #[test]
    fn prefix_reuse() -> Result<()> {
        let dir = root("prefix");
        let mut e = Engine::new(
            MockBackend::new(vec![]),
            dir.clone(),
            &dir,
            autogear::detect(),
        )?;
        e.freeze = true;
        e.write("first")?;
        assert!(!e.last.as_ref().unwrap().prefix_freeze_hit);
        e.write("second")?;
        let t = e.last.unwrap();
        assert!(t.prefix_freeze_hit);
        assert_eq!(t.decode_calls, 1);
        let text = String::from_utf8(e.backend.history.iter().map(|&x| x as u8).collect()).unwrap();
        assert!(text.starts_with("<|im_start|>system\n"));
        assert!(text.ends_with("<|im_end|>\n<|im_start|>user\nsecond<|im_end|>\n<|im_start|>assistant\n<think></think>"));
        fs::remove_dir_all(dir)?;
        Ok(())
    }
    #[test]
    fn route_cleanup() -> Result<()> {
        let dir = root("route");
        let mut e = Engine::new(
            MockBackend::new(vec![]),
            dir.clone(),
            &dir,
            autogear::detect(),
        )?;
        let mut bytes = b"LPRB\0\0\0\x01".to_vec();
        for n in [2, 1, 1f32.to_bits(), 7] {
            bytes.extend(n.to_le_bytes())
        }
        bytes.extend([0; 6]);
        bytes.extend(br#"["doc"]"#);
        e.route_probe = Some(Probe::from_bytes(&bytes)?);
        e.backend.lora_load(Path::new("a"))?;
        e.backend.lora_apply(&[("a".into(), 1.)])?;
        assert_eq!(e.route("invoice")?["label"], "doc");
        assert!(e.backend.active.is_empty());
        e.backend.embedding.clear();
        assert!(e.route("invoice").is_err());
        assert!(!e.backend.embedding_mode);
        assert!(e.backend.history.is_empty());
        Ok(())
    }
    #[test]
    fn route_truncates_long_input() -> Result<()> {
        let dir = root("route-trunc");
        let mut backend = MockBackend::new(vec![]);
        backend.capacity = 64;
        let mut e = Engine::new(backend, dir.clone(), &dir, autogear::detect())?;
        let mut bytes = b"LPRB\0\0\0\x01".to_vec();
        for n in [2, 1, 1f32.to_bits(), 7] {
            bytes.extend(n.to_le_bytes())
        }
        bytes.extend([0; 6]);
        bytes.extend(br#"["doc"]"#);
        e.route_probe = Some(Probe::from_bytes(&bytes)?);
        let long = "a".repeat(120);
        assert_eq!(e.route(&long)?["label"], "doc");
        assert!(!e.backend.embedding_mode);
        assert!(e.backend.history.is_empty());
        Ok(())
    }
    #[test]
    fn knowledge_restart() -> Result<()> {
        let dir = root("kb");
        fs::create_dir_all(&dir)?;
        let path = dir.join("source");
        let article = ArticleInput {
            article_id: "a".into(),
            sections: vec![SectionInput::new(
                "Title",
                "The invoice lists the total in cents.",
            )],
        };
        let index = MicroIndex::from_articles(&[article], Default::default())?;
        let mut w = ZeroPackWriter::new(ModuleKind::Knowledge);
        w.add_section(S::ManifestJson, Compression::Raw, br#"{"id":"kb"}"#)?;
        w.add_section(S::MicroIndexDb, Compression::Raw, index.to_bytes())?;
        w.add_section(
            S::KbZstdBlocks,
            Compression::Zstd,
            serde_json::to_vec(index.passages())?,
        )?;
        w.write(&path)?;
        let open = || {
            Engine::new(
                MockBackend::new(vec![]),
                dir.clone(),
                &dir,
                autogear::detect(),
            )
        };
        open()?.install("kb", &path)?;
        let e = open()?;
        assert_eq!(e.packs(), ["kb"]);
        let packet = e.query(None, "invoice", 999)?;
        assert!(packet["rendered"].as_str().unwrap().contains("cents"));
        assert_eq!(packet["token_budget"], 450);
        drop(e);
        fs::remove_dir_all(dir)?;
        Ok(())
    }
    #[test]
    fn install_rejects_mismatched_base_without_publishing_active() -> Result<()> {
        let dir = root("bad-base");
        fs::create_dir_all(&dir)?;
        let path = dir.join("tone.lnsg");
        let mut w = ZeroPackWriter::new(ModuleKind::Tone);
        w.base_model_blake3 = [0xAA; 32];
        w.add_section(S::ManifestJson, Compression::Raw, br#"{"id":"tone"}"#)?;
        w.add_section(S::LoraGguf, Compression::Raw, b"adapter")?;
        w.write(&path)?;
        let mut e = Engine::new(
            MockBackend::new(vec![]),
            dir.clone(),
            &dir,
            autogear::detect(),
        )?;
        assert!(e.install("tone", &path).is_err());
        assert!(!dir.join("packs/tone/active").exists());
        assert!(e.packs().is_empty());
        // Fresh restart succeeds because no invalid active pointer was published.
        let restarted = Engine::new(
            MockBackend::new(vec![]),
            dir.clone(),
            &dir,
            autogear::detect(),
        )?;
        assert!(restarted.packs().is_empty());
        drop(restarted);
        drop(e);
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
