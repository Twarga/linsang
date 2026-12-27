mod bench;
use linsang_daemon::{
    autogear, backend::LlamaFfiBackend, engine::Engine, err, probe::Probe, server, Result,
};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::{Path, PathBuf},
};
#[derive(Default)]
struct Args {
    values: BTreeMap<String, String>,
    flags: BTreeSet<String>,
}
impl Args {
    fn parse(it: impl Iterator<Item = String>) -> Result<Self> {
        let mut args = Self::default();
        let mut it = it.peekable();
        while let Some(k) = it.next() {
            let k = k
                .strip_prefix("--")
                .ok_or_else(|| err("expected --option"))?;
            match k {
                "allow-non-loopback"
                | "disable-tokenjump"
                | "disable-prefix-freeze"
                | "enable-tokenjump"
                | "enable-prefix-freeze" => {
                    args.flags.insert(k.to_owned());
                }
                "shim" | "model" | "host" | "port" | "store" | "cache" | "socket"
                | "route-probe" | "probe" | "docvault-lora" | "siteforge-lora"
                | "humanvoice-lora" | "docvault-gauntlet" | "siteforge-gauntlet" | "n-docvault"
                | "n-siteforge" | "out" | "ctx" | "id" | "pack" => {
                    let v = it
                        .next()
                        .filter(|v| !v.starts_with("--"))
                        .ok_or_else(|| err(format!("missing --{k} value")))?;
                    if args.values.insert(k.into(), v).is_some() {
                        return Err(err(format!("duplicate --{k}")));
                    }
                }
                _ => return Err(err(format!("unknown --{k}"))),
            }
        }
        Ok(args)
    }
    fn get<'a>(&'a self, k: &str, default: &'a str) -> &'a str {
        self.values.get(k).map_or(default, String::as_str)
    }
    fn path(&self, k: &str) -> Result<&Path> {
        self.values
            .get(k)
            .map(Path::new)
            .ok_or_else(|| err(format!("missing --{k}")))
    }
    fn enabled(&self, key: &str) -> bool {
        self.flags.contains(&format!("enable-{key}"))
            && !self.flags.contains(&format!("disable-{key}"))
    }
}
fn run() -> Result<()> {
    let mut args = env::args().skip(1);
    let cmd = args
        .next()
        .ok_or_else(|| err("expected serve, bench, probe-check, install-pack or blake3"))?;
    let a = Args::parse(args)?;
    if cmd == "blake3" {
        let p = a.path("pack")?;
        let mut h = blake3::Hasher::new();
        h.update_reader(fs::File::open(p)?)?;
        println!("{}", h.finalize().to_hex());
        return Ok(());
    }
    if cmd == "probe-check" {
        let data = fs::read(a.path("probe")?)?;
        let p = Probe::from_bytes(&data)?;
        println!(
            "{}",
            json!({"in_dim":p.in_dim,"out_dim":p.out_dim,"temperature":p.temperature,"labels":p.labels,"bytes":data.len()})
        );
        return Ok(());
    }
    if cmd == "install-pack" {
        let store = a.get("store", "store");
        let id = a
            .values
            .get("id")
            .ok_or_else(|| err("missing --id"))?;
        let pack = a.path("pack")?;
        let installed = linsang_zeropack::ImmutablePackStore::new(store).install(pack, id)?;
        println!(
            "{}",
            json!({"id":id,"generation":installed.generation,"has_lora":installed.lora_path.is_some()})
        );
        return Ok(());
    }
    if cmd != "serve" && cmd != "bench" {
        return Err(err("expected serve, bench, probe-check or install-pack"));
    }
    let addr = std::net::SocketAddr::new(
        a.get("host", "127.0.0.1").parse().map_err(err)?,
        a.get("port", "11439").parse().map_err(err)?,
    );
    let allow = a.flags.contains("allow-non-loopback");
    server::check_bind(addr, allow)?;
    let n_ctx: i32 = a.get("ctx", "4096").parse().map_err(err)?;
    if n_ctx < 512 {
        return Err(err("--ctx must be >= 512"));
    }
    let mut profile = autogear::detect();
    let shim = libloading::library_filename("linsang_llama_shim");
    let shim = PathBuf::from(".").join(shim);
    let (shim, model) = if cmd == "bench" {
        profile.n_gpu_layers = 0;
        (a.path("shim")?, a.path("model")?)
    } else {
        (
            a.path("shim").unwrap_or(&shim),
            Path::new(a.get("model", "LFM3-1.7B-Q4_K_M.gguf")),
        )
    };
    // SAFETY: native code comes only from the operator-selected local shim,
    // never an HTTP parameter or a section of a downloaded pack.
    let backend = unsafe {
        LlamaFfiBackend::load(
            shim,
            model,
            n_ctx,
            profile.threads as i32,
            profile.n_gpu_layers,
        )?
    };
    if !backend.supports_gpu_offload() {
        profile.gpu = None;
        profile.n_gpu_layers = 0;
    }
    let mut engine = Engine::new(
        backend,
        a.get("store", "store").into(),
        Path::new(a.get("cache", "cache")),
        profile,
    )?;
    if a.values.contains_key("route-probe") {
        engine.set_probe(a.path("route-probe")?)?
    }
    if cmd == "bench" {
        return bench::run(&a, &mut engine);
    }
    engine.tokenjump = a.enabled("tokenjump");
    engine.freeze = a.enabled("prefix-freeze");
    if let Some(socket) = a.values.get("socket") {
        #[cfg(unix)]
        return server::unix(&mut engine, Path::new(socket));
        #[cfg(not(unix))]
        return Err(err(format!("Unix socket unavailable: {socket}")));
    }
    server::serve(&mut engine, addr, allow)
}
fn main() {
    if let Err(e) = run() {
        eprintln!("linsangd: {e}");
        std::process::exit(1)
    }
}
