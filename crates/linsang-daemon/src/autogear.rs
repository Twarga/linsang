use std::{fs, path::Path};
#[derive(Debug, serde::Serialize)]
pub struct AutoGearProfile {
    pub logical_cores: usize,
    pub threads: usize,
    pub total_mib: u64,
    pub available_mib: u64,
    pub avx2: bool,
    pub avx512: bool,
    pub neon: bool,
    pub gpu: Option<&'static str>,
    pub n_gpu_layers: i32,
    pub reasoning: bool,
    pub dflash2_enabled: bool,
}
fn mib(s: &str, key: &str) -> u64 {
    s.lines()
        .find_map(|l| {
            l.strip_prefix(key)?
                .split_whitespace()
                .next()?
                .parse::<u64>()
                .ok()
        })
        .unwrap_or(0)
        / 1024
}
pub fn rss() -> (u64, u64) {
    let s = fs::read_to_string("/proc/self/status").unwrap_or_default();
    (mib(&s, "VmRSS:"), mib(&s, "VmHWM:"))
}
pub fn detect() -> AutoGearProfile {
    let logical_cores = std::thread::available_parallelism().map_or(1, usize::from);
    let mem = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let cpu = fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    let has = |s| cpu.split_whitespace().any(|f| f == s);
    let gpu = if cfg!(target_os = "macos")
        && Path::new("/System/Library/Frameworks/Metal.framework").exists()
    {
        Some("Metal")
    } else if Path::new("/dev/nvidia0").exists() {
        Some("CUDA")
    } else if Path::new("/dev/dri/renderD128").exists()
        && Path::new("/usr/share/vulkan/icd.d").exists()
    {
        Some("Vulkan")
    } else {
        None
    };
    AutoGearProfile {
        logical_cores,
        threads: logical_cores.div_ceil(2).min(16),
        total_mib: mib(&mem, "MemTotal:"),
        available_mib: mib(&mem, "MemAvailable:"),
        avx2: has("avx2"),
        avx512: has("avx512f"),
        neon: cfg!(target_arch = "aarch64"),
        gpu,
        n_gpu_layers: if gpu.is_some() { 99 } else { 0 },
        reasoning: false,
        dflash2_enabled: false,
    }
}
