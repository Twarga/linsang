use super::*;
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use ZeroPackError as Error;

fn temporary(parent: &Path) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    parent.join(format!(
        ".tmp-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}

pub(crate) fn atomic_write(
    path: &Path,
    write: impl FnOnce(&mut File) -> Result<(), Error>,
) -> Result<(), Error> {
    let parent = path.parent().ok_or(Error::InvalidRange)?;
    let (tmp, mut file) = loop {
        let tmp = temporary(parent);
        match File::create_new(&tmp) {
            Ok(file) => break (tmp, file),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    };
    let result = write(&mut file).and_then(|_| Ok(file.sync_all()?));
    drop(file);
    let result = result.and_then(|_| Ok(fs::rename(&tmp, path)?));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

struct Staging(PathBuf);
impl Drop for Staging {
    fn drop(&mut self) {
        // Only private staging names are removed, never published generations.
        #[cfg(windows)]
        for name in ["pack.lnsg", "lora.gguf"] {
            let path = self.0.join(name);
            if let Ok(meta) = path.metadata() {
                let mut permissions = meta.permissions();
                // Windows-only: clear read-only attribute on private staging files before cleanup.
                #[allow(clippy::permissions_set_readonly_false)]
                permissions.set_readonly(false);
                let _ = fs::set_permissions(path, permissions);
            }
        }
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Debug, Clone)]
pub struct InstalledPack {
    pub generation: String,
    pub pack_path: PathBuf,
    pub lora_path: Option<PathBuf>,
}

/// The root is a protected directory owned exclusively by the store.
/// Published generations are retained so existing readers remain valid.
///
/// The safe [`ImmutablePackStore::new`] constructor reads packs into bounded
/// owned memory (zero `unsafe`). Callers requiring zero-copy mmap for multi-GB
/// `.lnsg-kb` packs must opt into [`ImmutablePackStore::new_mmap_unchecked`].
pub struct ImmutablePackStore {
    root: PathBuf,
    use_mmap: bool,
}

fn matches_file(path: &Path, data: &[u8]) -> Result<bool, Error> {
    let mut file = File::open(path)?;
    if file.metadata()?.len() != data.len() as u64 {
        return Ok(false);
    }
    let mut buf = [0; 65536];
    for chunk in data.chunks(buf.len()) {
        file.read_exact(&mut buf[..chunk.len()])?;
        if &buf[..chunk.len()] != chunk {
            return Ok(false);
        }
    }
    Ok(true)
}

fn seal(file: File) -> Result<(), Error> {
    let mut perms = file.metadata()?.permissions();
    perms.set_readonly(true);
    file.set_permissions(perms)?;
    file.sync_all()?;
    Ok(())
}

impl ImmutablePackStore {
    /// Create a safe pack store backed by bounded owned memory (no `unsafe` mmap).
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            use_mmap: false,
        }
    }

    /// Create a zero-copy mmap-backed pack store.
    ///
    /// # Safety
    /// The caller must guarantee that `root` is exclusively controlled so no
    /// published or staged `.lnsg` file is ever modified, truncated, or
    /// replaced in place for the lifetime of this store and every pack clone
    /// opened from it.
    pub unsafe fn new_mmap_unchecked(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            use_mmap: true,
        }
    }

    fn open_pack(&self, path: &Path) -> Result<ZeroPackPack, Error> {
        if self.use_mmap {
            // SAFETY: guaranteed by `ImmutablePackStore::new_mmap_unchecked`.
            unsafe { ZeroPackPack::open_mmap_unchecked(path) }
        } else {
            ZeroPackPack::open(path)
        }
    }

    fn home(&self, id: &str) -> Result<PathBuf, Error> {
        if id.is_empty()
            || id.starts_with('.')
            || id.ends_with('.')
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        {
            return Err(Error::InvalidPackId);
        }
        Ok(self.root.join("packs").join(id))
    }

    pub fn install(&self, src_path: &Path, pack_id: &str) -> Result<InstalledPack, Error> {
        self.install_validated(src_path, pack_id, |_, _| Ok(()))
    }

    /// Copy `src_path` once into private staging, verify integrity, run `validate`
    /// on that exact sealed snapshot, and only then publish the generation and swap
    /// the `active` pointer atomically.
    pub fn install_validated<F, E>(
        &self,
        src_path: &Path,
        pack_id: &str,
        validate: F,
    ) -> Result<InstalledPack, E>
    where
        F: FnOnce(&ZeroPackPack, Option<&Path>) -> Result<(), E>,
        E: From<Error>,
    {
        let home = self.home(pack_id)?;
        fs::create_dir_all(&home).map_err(Error::from)?;
        let stage = loop {
            let path = temporary(&home);
            match fs::create_dir(&path) {
                Ok(()) => break Staging(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(Error::from(e).into()),
            }
        };
        let path = stage.0.join("pack.lnsg");
        let mut copy = File::create_new(&path).map_err(Error::from)?;
        let mut src = File::open(src_path).map_err(Error::from)?;
        std::io::copy(&mut src, &mut copy).map_err(Error::from)?;
        seal(copy)?;
        let pack = self.open_pack(&path)?;
        pack.verify_all_sections()?;
        let digest = pack.header().header_dir_blake3;
        let generation = blake3::Hash::from(digest).to_hex().to_string();
        let dir = home.join(&generation);
        let pack_path = dir.join("pack.lnsg");
        let (staged_lora, lora_path) = match pack.raw_section(SectionType::LoraGguf) {
            Ok(data) => {
                let staged = stage.0.join("lora.gguf");
                let mut adapter = File::create_new(&staged).map_err(Error::from)?;
                adapter.write_all(data).map_err(Error::from)?;
                seal(adapter)?;
                if !matches_file(&staged, data)? {
                    return Err(Error::SectionDigest(SectionType::LoraGguf).into());
                }
                (Some(staged), Some(dir.join("lora.gguf")))
            }
            Err(Error::Missing(_)) => (None, None),
            Err(e) => return Err(e.into()),
        };
        // Semantic validation runs on the exact staged snapshot BEFORE rename or active swap.
        validate(&pack, staged_lora.as_deref())?;
        drop(pack);
        // A concurrent install of the same digest may have won the rename.
        if let Err(err) = fs::rename(&stage.0, &dir) {
            if !dir.is_dir() {
                return Err(Error::from(err).into());
            }
            if !pack_path
                .metadata()
                .map_err(Error::from)?
                .permissions()
                .readonly()
            {
                return Err(Error::InvalidGeneration.into());
            }
            let existing = self.open_pack(&pack_path)?;
            if existing.header().header_dir_blake3 != digest {
                return Err(Error::InvalidGeneration.into());
            }
            existing.verify_all_sections()?;
            if let Some(adapter) = &lora_path {
                if !adapter
                    .metadata()
                    .map_err(Error::from)?
                    .permissions()
                    .readonly()
                    || !matches_file(adapter, existing.raw_section(SectionType::LoraGguf)?)?
                {
                    return Err(Error::InvalidGeneration.into());
                }
            }
        }
        atomic_write(&home.join("active"), |out| {
            Ok(out.write_all(generation.as_bytes())?)
        })?;
        Ok(InstalledPack {
            generation,
            pack_path,
            lora_path,
        })
    }

    pub fn open_active(&self, pack_id: &str) -> Result<ZeroPackPack, Error> {
        let home = self.home(pack_id)?;
        let mut id = String::new();
        File::open(home.join("active"))?
            .take(65)
            .read_to_string(&mut id)?;
        let hash = blake3::Hash::from_hex(&id).map_err(|_| Error::InvalidGeneration)?;
        let path = home.join(id).join("pack.lnsg");
        if !path.metadata()?.permissions().readonly() {
            return Err(Error::InvalidGeneration);
        }
        let pack = self.open_pack(&path)?;
        if hash.as_bytes() != &pack.header().header_dir_blake3 {
            return Err(Error::InvalidGeneration);
        }
        Ok(pack)
    }
}
