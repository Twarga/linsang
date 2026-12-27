//! Only the daemon-owned cache directory is a source of native state.
use crate::{err, Result};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
pub type Digest = [u8; 32];
#[derive(Clone, Default)]
pub struct Metadata {
    pub llama_cpp_commit: String,
    pub state_abi_version: u32,
    pub base_gguf_blake3: Digest,
    pub tokenizer_blake3: Digest,
    pub ctx_config: Vec<u8>,
    pub kv_quant_types: Vec<u8>,
    pub rope_and_sliding_window_config: Vec<u8>,
    pub backend_build_flags: Vec<u8>,
}
impl Metadata {
    /// Section 9 uses byte lengths. Encode each as LE u64, then fixed-width
    /// adapter records (digest, LE f32) and LE u32 token IDs in original order.
    pub fn key(&self, loras: &[(Digest, f32)], ids: &[u32]) -> Digest {
        let mut hash = blake3::Hasher::new();
        let mut field = |data: &[u8]| {
            hash.update(&(data.len() as u64).to_le_bytes());
            hash.update(data);
        };
        field(self.llama_cpp_commit.as_bytes());
        field(&self.state_abi_version.to_le_bytes());
        field(&self.base_gguf_blake3);
        field(&self.tokenizer_blake3);
        let mut adapters = Vec::new();
        for (digest, scale) in loras {
            adapters.extend_from_slice(digest);
            adapters.extend(scale.to_le_bytes())
        }
        field(&adapters);
        field(&ids.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<_>>());
        field(&self.ctx_config);
        field(&self.kv_quant_types);
        field(&self.rope_and_sliding_window_config);
        field(&self.backend_build_flags);
        *hash.finalize().as_bytes()
    }
}
const MAGIC: &[u8; 8] = b"LPFZ\0\0\0\x01";
const HEADER: u64 = 80;
pub struct PrefixFreeze {
    dir: PathBuf,
    max: u64,
}
impl PrefixFreeze {
    pub fn new(root: &Path, max: u64) -> Self {
        Self {
            dir: root.join("prefix_freeze"),
            max,
        }
    }
    fn path(&self, k: Digest) -> PathBuf {
        self.dir.join(format!("{}.pfz", blake3::Hash::from(k)))
    }
    pub fn load(&self, k: Digest) -> Result<Option<Vec<u8>>> {
        let mut f = match File::open(self.path(k)) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let mut h = [0; 80];
        f.read_exact(&mut h)?;
        let len = u64::from_le_bytes(h[40..48].try_into().unwrap());
        let total = f.metadata()?.len();
        if &h[..8] != MAGIC
            || h[8..40] != k
            || total > self.max
            || len == 0
            || len.checked_add(HEADER) != Some(total)
        {
            return Err(err("invalid prefix header"));
        }
        let mut data = Vec::new();
        data.try_reserve_exact(len as usize).map_err(err)?;
        data.resize(len as usize, 0);
        f.read_exact(&mut data)?;
        if h[48..] != *blake3::hash(&data).as_bytes() {
            return Err(err("prefix checksum mismatch"));
        }
        Ok(Some(data))
    }
    pub fn save(&self, k: Digest, data: &[u8]) -> Result<()> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let len = data.len() as u64;
        if len == 0 || len.checked_add(HEADER).is_none_or(|n| n > self.max) {
            return Err(err("prefix outside cache budget"));
        }
        fs::create_dir_all(&self.dir)?;
        let tmp = self.dir.join(format!(
            ".{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut f = File::create_new(&tmp)?;
        let result = (|| -> Result<()> {
            f.write_all(MAGIC)?;
            f.write_all(&k)?;
            f.write_all(&len.to_le_bytes())?;
            f.write_all(blake3::hash(data).as_bytes())?;
            f.write_all(data)?;
            f.sync_all()?;
            drop(f);
            fs::rename(&tmp, self.path(k))?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result?;
        let mut files = Vec::new();
        let mut total = 0u64;
        for entry in fs::read_dir(&self.dir)? {
            let e = entry?;
            let p = e.path();
            if p.extension().is_some_and(|x| x == "pfz") && e.file_type()?.is_file() {
                let m = e.metadata()?;
                total = total
                    .checked_add(m.len())
                    .ok_or_else(|| err("cache size overflow"))?;
                files.push((m.modified()?, p == self.path(k), p, m.len()));
            }
        }
        files.sort();
        for (_, _, path, len) in files {
            if total <= self.max {
                break;
            }
            fs::remove_file(path)?;
            total = total
                .checked_sub(len)
                .ok_or_else(|| err("cache size underflow"))?
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sensitivity() {
        let m = Metadata::default();
        let a = ([1; 32], 1.);
        let b = ([2; 32], 1.);
        assert_ne!(m.key(&[a, b], &[]), m.key(&[b, a], &[]));
        assert_ne!(m.key(&[a], &[1]), m.key(&[a], &[2]));
        assert_ne!(m.key(&[a], &[]), m.key(&[([1; 32], 0.5)], &[]))
    }
    #[test]
    fn cache() -> Result<()> {
        let root = std::env::temp_dir().join(format!("pfz-test-{}", std::process::id()));
        let c = PrefixFreeze::new(&root, 84);
        let k = [1; 32];
        c.save(k, b"test")?;
        assert_eq!(c.load(k)?.unwrap(), b"test");
        let mut bytes = fs::read(c.path(k))?;
        bytes[80] ^= 1;
        fs::write(c.path(k), bytes)?;
        assert!(c.load(k).is_err());
        c.save([2; 32], b"next")?;
        assert!(c.load(k)?.is_none());
        assert!(c.load([2; 32])?.is_some());
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
