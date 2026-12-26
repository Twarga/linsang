use linsang_zeropack::*;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};
use Compression::*;
use SectionType::*;
use ZeroPackError as Error;

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static ID: AtomicUsize = AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!(
            "lnsg-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn path(&self) -> PathBuf {
        self.0.join("test.lnsg")
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn tone(path: &Path, adapter: &[u8]) {
    let mut w = ZeroPackWriter::new(ModuleKind::Tone);
    w.add_section(ManifestJson, Raw, b"{}").unwrap();
    w.add_section(LoraGguf, Raw, adapter).unwrap();
    w.write(path).unwrap();
}

fn resign(b: &mut [u8], end: usize) {
    let hash = blake3::Hasher::new()
        .update(&b[..24])
        .update(&b[56..end])
        .finalize();
    b[24..56].copy_from_slice(hash.as_bytes());
}

#[test]
fn section_wire() {
    for (id, t) in (1u32..).zip(SectionType::ALL) {
        let e = SectionEntry {
            section_type: t,
            compression: Zstd,
            offset: 0x1234567890abcdef,
            stored_size: 25,
            logical_size: 52,
            section_blake3: [42; 32],
        };
        let b = e.to_le_bytes();
        assert_eq!(&b[..4], &id.to_le_bytes());
        assert_eq!(&b[4..8], &[1, 0, 0, 0]);
        assert_eq!(&b[8..16], &[0xef, 0xcd, 0xab, 0x90, 0x78, 0x56, 0x34, 0x12]);
        assert_eq!(&b[16..24], &25u64.to_le_bytes());
        assert_eq!(&b[24..32], &52u64.to_le_bytes());
        assert_eq!(&b[32..], &[42; 32]);
        assert_eq!(SectionEntry::from_le_bytes(&b), Ok(e));
    }
}

#[test]
fn module_round_trips() {
    use ModuleKind::*;
    let tmp = Temp::new();
    for (kind, required) in [
        (Skill, vec![LoraGguf, GrammarSchema]),
        (Knowledge, vec![MicroIndexDb, KbZstdBlocks]),
        (Sense, vec![ExtraWeights]),
        (Turbo, vec![ExtraWeights]),
        (Judge, vec![ProbeHead]),
        (Judge, vec![ExtraWeights]),
        (Language, vec![LoraGguf]),
        (Bridge, vec![LuauScript]),
        (Tone, vec![LoraGguf]),
    ] {
        let mut w = ZeroPackWriter::new(kind);
        w.base_model_blake3 = [77; 32];
        w.add_section(ManifestJson, Raw, b"{}").unwrap();
        assert!(w.write(tmp.path()).is_err());
        for t in required {
            w.add_section(t, if t == KbZstdBlocks { Zstd } else { Raw }, b"model")
                .unwrap();
        }
        if kind != Sense {
            w.add_section(EvalSuite, Zstd, b"eval").unwrap();
        }
        let h = w.write(tmp.path()).unwrap();
        let p = ZeroPackPack::open(tmp.path()).unwrap();
        assert_eq!(*p.header(), h);
        assert_eq!(p.kind(), kind);
        let mut bytes = fs::read(tmp.path()).unwrap();
        resign(
            &mut bytes,
            128usize
                .checked_add(p.sections().len().checked_mul(64).unwrap())
                .unwrap(),
        );
        assert_eq!(&bytes[24..56], &h.header_dir_blake3);
        assert_eq!(bytes.len() % 64, 0);
        let mut last = 0;
        for e in p.sections() {
            assert_eq!(e.offset % 64, 0);
            last = e.offset.checked_add(e.stored_size).unwrap() as usize;
            assert_eq!(
                &e.section_blake3,
                blake3::hash(&bytes[e.offset as usize..last]).as_bytes()
            );
            let t = e.section_type;
            let expected: &[u8] = match t {
                ManifestJson => b"{}",
                EvalSuite => b"eval",
                _ => b"model",
            };
            if e.compression == Raw {
                assert_eq!(p.raw_section(t).unwrap(), expected);
                assert!(p.decode_zstd(t).is_err());
            } else {
                assert_eq!(p.decode_zstd(t).unwrap(), expected);
                assert!(p.raw_section(t).is_err());
            }
        }
        assert!(bytes[last..].iter().all(|&b| b == 0));
        p.verify_all_sections().unwrap();
    }
}

#[test]
fn header_directory_and_padding_corruption() {
    let tmp = Temp::new();
    tone(&tmp.path(), b"abc");
    let bytes = fs::read(tmp.path()).unwrap();
    let mut inter = bytes.clone();
    inter[258] = 1;
    fs::write(tmp.path(), &inter).unwrap();
    assert_eq!(
        ZeroPackPack::open(tmp.path()).unwrap_err(),
        Error::InvalidPadding
    );
    for pos in [56, 24, 160] {
        let mut b = bytes.clone();
        b[pos] ^= 1;
        fs::write(tmp.path(), b).unwrap();
        assert_eq!(
            ZeroPackPack::open(tmp.path()).unwrap_err(),
            Error::HeaderDigest
        );
    }
    for len in [0, 127, 256, 383] {
        fs::write(tmp.path(), &bytes[..len]).unwrap();
        assert!(ZeroPackPack::open(tmp.path()).is_err());
    }
    let mut b = bytes;
    b[383] = 1;
    fs::write(tmp.path(), &b).unwrap();
    assert_eq!(
        ZeroPackPack::open(tmp.path()).unwrap_err(),
        Error::InvalidPadding
    );
    b[16..24].copy_from_slice(&383u64.to_le_bytes());
    fs::write(tmp.path(), &b[..383]).unwrap();
    assert_eq!(
        ZeroPackPack::open(tmp.path()).unwrap_err(),
        Error::UnalignedFileSize(383)
    );
}

#[test]
fn resigned_invalid_directories() {
    let tmp = Temp::new();
    tone(&tmp.path(), b"abc");
    let bytes = fs::read(tmp.path()).unwrap();
    for (at, value, error) in [
        (136, 257u64, Error::InvalidRange),
        (136, 128, Error::InvalidRange),
        (136, 384, Error::InvalidRange),
        (144, u64::MAX, Error::InvalidRange),
        (200, 256, Error::Overlap),
        (152, 3, Error::SizeMismatch),
        (192, 1, Error::Duplicate(ManifestJson)),
        (192, 0, Error::InvalidSectionType(0)),
        (192, 7, Error::Missing(LoraGguf)),
        (192, 2 | (2 << 32), Error::InvalidCompression(2)),
        (192, 2 | (1 << 32), Error::InvalidEncoding(LoraGguf)),
    ] {
        let mut b = bytes.clone();
        b[at..][..8].copy_from_slice(&value.to_le_bytes());
        resign(&mut b, 256);
        fs::write(tmp.path(), b).unwrap();
        assert_eq!(ZeroPackPack::open(tmp.path()).unwrap_err(), error);
    }
}

#[test]
fn bounded_zstd() {
    let tmp = Temp::new();
    let mut w = ZeroPackWriter::new(ModuleKind::Bridge);
    w.add_section(ManifestJson, Raw, b"{}").unwrap();
    w.add_section(LuauScript, Raw, b"return").unwrap();
    assert_eq!(
        w.add_section(EvalSuite, Zstd, [0; 8192]),
        Err(Error::CompressionLimit)
    );
    w.add_section(EvalSuite, Zstd, b"payload").unwrap();
    w.write(tmp.path()).unwrap();
    let bytes = fs::read(tmp.path()).unwrap();
    for len in [1, 8, 5000, MAX_DECOMPRESSED_SECTION + 1] {
        let mut b = bytes.clone();
        b[280..288].copy_from_slice(&len.to_le_bytes());
        resign(&mut b, 320);
        fs::write(tmp.path(), b).unwrap();
        let result = ZeroPackPack::open(tmp.path());
        if len > 8 {
            assert_eq!(result.unwrap_err(), Error::CompressionLimit);
        } else {
            assert_eq!(
                result.unwrap().decode_zstd(EvalSuite),
                Err(Error::SizeMismatch)
            );
        }
    }
}

#[test]
fn generation_swap_and_failed_install() {
    let tmp = Temp::new();
    let store = ImmutablePackStore::new(&tmp.0);
    tone(&tmp.path(), b"first");
    for id in ["", "..", "../escape", "a/b", "a\\b", "C:drive"] {
        assert_eq!(
            store.install(&tmp.path(), id).unwrap_err(),
            Error::InvalidPackId
        );
    }
    let first = store.install(&tmp.path(), "sample").unwrap();
    assert_eq!(
        first.pack_path,
        tmp.0
            .join("packs/sample")
            .join(&first.generation)
            .join("pack.lnsg")
    );
    let adapter = first.lora_path.unwrap();
    assert!(adapter.metadata().unwrap().permissions().readonly());
    assert_eq!(fs::read(adapter).unwrap(), b"first");
    let old = store.open_active("sample").unwrap().clone();
    assert_eq!(
        store.install(&tmp.path(), "sample").unwrap().generation,
        first.generation
    );
    let mut bad = fs::read(tmp.path()).unwrap();
    bad[320] ^= 1;
    fs::write(tmp.path(), bad).unwrap();
    assert_eq!(
        ZeroPackPack::open(tmp.path())
            .unwrap()
            .verify_all_sections(),
        Err(Error::SectionDigest(LoraGguf))
    );
    assert_eq!(
        store.install(&tmp.path(), "sample").unwrap_err(),
        Error::SectionDigest(LoraGguf)
    );
    assert_eq!(store.open_active("sample").unwrap().header(), old.header());
    tone(&tmp.path(), b"second");
    let next = store.install(&tmp.path(), "sample").unwrap();
    assert_ne!(first.generation, next.generation);
    assert_eq!(old.raw_section(LoraGguf).unwrap(), b"first");
    assert_eq!(
        store
            .open_active("sample")
            .unwrap()
            .raw_section(LoraGguf)
            .unwrap(),
        b"second"
    );
    assert_eq!(fs::read(next.lora_path.unwrap()).unwrap(), b"second");
}

#[test]
fn cli_pack_inspect_verify() {
    let tmp = Temp::new();
    fs::write(tmp.0.join("manifest"), b"{}").unwrap();
    fs::write(tmp.0.join("script"), b"return").unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_linsang-pack"))
            .current_dir(&tmp.0)
            .args(args)
            .output()
            .unwrap()
    };
    let output = run(&[
        "pack",
        "--kind",
        "bridge",
        "--out",
        "test.lnsg",
        "--section",
        "MANIFEST_JSON:raw:manifest",
        "--section",
        "luau_script:raw:script",
        "--section",
        "eval_suite:zstd:manifest",
    ]);
    assert!(output.status.success(), "{:?}", output.stderr);
    let result = run(&["inspect", "test.lnsg"]);
    assert!(result.status.success());
    assert!(String::from_utf8(result.stdout).unwrap().contains("Bridge"));
    let result = run(&["verify", "test.lnsg"]);
    assert!(result.status.success());
    let mut bytes = fs::read(tmp.path()).unwrap();
    assert!(String::from_utf8(result.stdout)
        .unwrap()
        .contains(&blake3::hash(&bytes).to_string()));
    bytes[320] ^= 1;
    fs::write(tmp.path(), bytes).unwrap();
    assert!(!run(&["verify", "test.lnsg"]).status.success());
}

#[test]
fn kb_independent_checksums() {
    let tmp = Temp::new();
    let mut data = vec![0; 1024 * 1024 + 32];
    blake3::Hasher::new().finalize_xof().fill(&mut data);
    let mut w = ZeroPackWriter::new(ModuleKind::Knowledge);
    w.add_section(ManifestJson, Raw, b"{}").unwrap();
    w.add_section(MicroIndexDb, Raw, b"index").unwrap();
    w.add_section(KbZstdBlocks, Zstd, &data).unwrap();
    w.write(tmp.path()).unwrap();
    let p = ZeroPackPack::open(tmp.path()).unwrap();
    let (first, next) = p.kb_block(0).unwrap();
    assert_eq!(first, &data[..1024 * 1024]);
    let (second, end) = p.kb_block(next).unwrap();
    assert_eq!(second, &data[1024 * 1024..]);
    assert_eq!(end, p.sections()[2].stored_size);
    assert_eq!(p.decode_zstd(KbZstdBlocks).unwrap(), data);
    let checksum = p.sections()[2]
        .offset
        .checked_add(end)
        .unwrap()
        .checked_sub(1)
        .unwrap();
    drop(p);
    let mut bytes = fs::read(tmp.path()).unwrap();
    bytes[checksum as usize] ^= 1;
    fs::write(tmp.path(), bytes).unwrap();
    let p = ZeroPackPack::open(tmp.path()).unwrap();
    assert!(p.kb_block(0).is_ok());
    assert!(p.kb_block(next).is_err());
}

#[test]
fn oversized_zstd_window() {
    let tmp = Temp::new();
    let mut w = ZeroPackWriter::new(ModuleKind::Bridge);
    w.add_section(ManifestJson, Raw, b"{}").unwrap();
    w.add_section(LuauScript, Raw, b"return").unwrap();
    w.add_section(EvalSuite, Zstd, b"x").unwrap();
    w.write(tmp.path()).unwrap();
    let mut b = fs::read(tmp.path()).unwrap();
    // Valid non-single-segment frame, window log 28, final raw block of one byte.
    let frame = [0x28, 0xb5, 0x2f, 0xfd, 0, 0x90, 9, 0, 0, b'x'];
    b[448..].fill(0);
    b[448..][..frame.len()].copy_from_slice(&frame);
    b[272..280].copy_from_slice(&(frame.len() as u64).to_le_bytes());
    b[288..320].copy_from_slice(blake3::hash(&frame).as_bytes());
    resign(&mut b, 320);
    fs::write(tmp.path(), b).unwrap();
    assert!(ZeroPackPack::open(tmp.path())
        .unwrap()
        .decode_zstd(EvalSuite)
        .is_err());
}
