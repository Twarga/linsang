//! ZeroPack (`.lnsg`) binary header wire codec and mount validation invariants.
//!
//! Hardened against the Phase 0 GPT-6.3 Astra architecture audit:
//! - Explicitly 64-bit only in Phase 1 (`size_of::<usize>() == 8`).
//! - Explicit little-endian byte encode/decode (`to_le_bytes` / `from_le_bytes`)
//!   with zero `#[repr(C)]` pointer-cast assumptions.
//! - `header_dir_blake3` covers canonical header fields (excluding only the
//!   32-byte digest slot itself) plus the full section directory.
//! - Checked arithmetic validates directory bounds, alignment, size limits,
//!   flags, and reserved bytes before exposing any section metadata.

const _: () = assert!(
    core::mem::size_of::<usize>() == 8,
    "Linsang Phase 1 ZeroPack requires a 64-bit target (usize == 8)."
);

/// Magic identifier for ZeroPack v1.0 files (`"LNSG\0\0\0\x01"`).
pub const ZEROPACK_MAGIC: [u8; 8] = *b"LNSG\0\0\0\x01";

/// Format specification version encoded in `ZeroPackHeader::version`.
pub const ZEROPACK_VERSION: u16 = 1;

/// Required byte alignment for payload sections and padded file length.
pub const ZEROPACK_SECTION_ALIGN: u64 = 64;

/// Fixed wire length of the serialized `ZeroPackHeader`.
pub const ZEROPACK_HEADER_LEN: usize = 128;

/// Fixed wire length of each serialized `SectionEntry`.
pub const ZEROPACK_SECTION_ENTRY_LEN: u64 = 64;

/// Hard upper bound on section entries in a single `.lnsg` file.
pub const ZEROPACK_MAX_SECTIONS: u32 = 1024;

/// The 8 snap-on module types supported by the universal `.lnsg` mount.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModuleKind {
    /// LoRA skill lens + portable grammar + verifier + visual workspace assets.
    Skill = 1,
    /// Compressed offline knowledge pack stored on SSD (`MicroIndex` + `zstd`).
    Knowledge = 2,
    /// Optional sensory pack (vision, STT, TTS).
    Sense = 3,
    /// Speculative decoding turbo pack (e.g., `LFM3-1.7B-DFlash2`).
    Turbo = 4,
    /// Judge / safety verifier pack (e.g., `HumanPulse`, `d1-2B`).
    Judge = 5,
    /// Native language / dialect LoRA pack.
    Language = 6,
    /// Permission-gated Luau bridge (web, folder jail, MCP).
    Bridge = 7,
    /// Lightweight tone / voice preset micro-LoRA.
    Tone = 8,
}

impl ModuleKind {
    /// Decode a raw header byte into a `ModuleKind`.
    #[must_use]
    pub const fn from_u8(value: u8) -> Option<Self> {
        match value {
            1 => Some(Self::Skill),
            2 => Some(Self::Knowledge),
            3 => Some(Self::Sense),
            4 => Some(Self::Turbo),
            5 => Some(Self::Judge),
            6 => Some(Self::Language),
            7 => Some(Self::Bridge),
            8 => Some(Self::Tone),
            _ => None,
        }
    }

    /// Encode this `ModuleKind` as its stable wire byte.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

mod pack;
mod store;
mod wire;

pub use pack::*;
pub use store::*;
pub use wire::*;

/// Wire, integrity and filesystem errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZeroPackError {
    Io(std::io::ErrorKind),
    InvalidSectionType(u32),
    InvalidCompression(u32),
    InvalidEncoding(SectionType),
    InvalidRange,
    Overlap,
    Duplicate(SectionType),
    Missing(SectionType),
    UnexpectedSection(ModuleKind, SectionType),
    MissingJudgeWeights,
    HeaderDigest,
    SectionDigest(SectionType),
    InvalidPadding,
    SizeMismatch,
    CompressionLimit,
    InvalidFrame,
    InvalidPackId,
    InvalidGeneration,
    MissingBaseModelLock(ModuleKind),
    UnexpectedBaseModelLock(ModuleKind),
    /// Header magic bytes do not match [`ZEROPACK_MAGIC`].
    InvalidMagic,
    /// Wire format version is unsupported.
    UnsupportedVersion(u16),
    /// Module kind byte is not in `1..=8`.
    InvalidModuleKind(u8),
    /// Header flags contain unsupported bits (`flags != 0` in v1.0).
    UnsupportedFlags(u8),
    /// Reserved header bytes must all be zero.
    NonZeroReserved,
    /// Section count exceeds [`ZEROPACK_MAX_SECTIONS`].
    TooManySections(u32),
    /// Header `total_size` disagrees with observed file length.
    FileSizeMismatch {
        header: u64,
        actual: u64,
    },
    /// `total_size` is not a multiple of [`ZEROPACK_SECTION_ALIGN`].
    UnalignedFileSize(u64),
    /// `total_size` exceeds `isize::MAX` (unsafe for contiguous slice/mmap).
    FileTooLarge(u64),
    /// Header + section directory exceeds `total_size` (or overflows `u64`).
    DirectoryOutOfBounds {
        dir_end: u64,
        total_size: u64,
    },
}

impl From<std::io::Error> for ZeroPackError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error.kind())
    }
}

impl std::fmt::Display for ZeroPackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ZeroPack error: {self:?}")
    }
}

impl std::error::Error for ZeroPackError {}

/// Fixed 128-byte little-endian header at offset `0` of every `.lnsg` file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZeroPackHeader {
    /// Must equal [`ZEROPACK_MAGIC`].
    pub magic: [u8; 8],
    /// Wire format version (must equal [`ZEROPACK_VERSION`]).
    pub version: u16,
    /// Encoded [`ModuleKind`] discriminant.
    pub kind: u8,
    /// Bitflags (MUST be `0` in v1.0).
    pub flags: u8,
    /// Number of 64-byte section entries immediately following this header.
    pub section_count: u32,
    /// Total file size in bytes (multiple of [`ZEROPACK_SECTION_ALIGN`]).
    pub total_size: u64,
    /// BLAKE3 digest over canonical header bytes `[0..24] || [56..128]`
    /// concatenated with the full section directory `[128..dir_end]`.
    pub header_dir_blake3: [u8; 32],
    /// BLAKE3 digest of the target base model GGUF (required non-zero for locked kinds).
    pub base_model_blake3: [u8; 32],
    /// Reserved bytes (MUST be zero-filled in v1.0).
    pub reserved: [u8; 40],
}

impl ZeroPackHeader {
    /// Construct a new zero-initialized v1.0 header for the given module kind.
    #[must_use]
    pub const fn new(kind: ModuleKind, section_count: u32, total_size: u64) -> Self {
        Self {
            magic: ZEROPACK_MAGIC,
            version: ZEROPACK_VERSION,
            kind: kind.as_u8(),
            flags: 0,
            section_count,
            total_size,
            header_dir_blake3: [0u8; 32],
            base_model_blake3: [0u8; 32],
            reserved: [0u8; 40],
        }
    }

    /// Encode this header explicitly in little-endian wire order (128 bytes).
    #[must_use]
    pub fn to_le_bytes(&self) -> [u8; ZEROPACK_HEADER_LEN] {
        let mut out = [0u8; ZEROPACK_HEADER_LEN];
        out[0..8].copy_from_slice(&self.magic);
        out[8..10].copy_from_slice(&self.version.to_le_bytes());
        out[10] = self.kind;
        out[11] = self.flags;
        out[12..16].copy_from_slice(&self.section_count.to_le_bytes());
        out[16..24].copy_from_slice(&self.total_size.to_le_bytes());
        out[24..56].copy_from_slice(&self.header_dir_blake3);
        out[56..88].copy_from_slice(&self.base_model_blake3);
        out[88..128].copy_from_slice(&self.reserved);
        out
    }

    /// Decode a 128-byte header explicitly from little-endian wire bytes.
    #[must_use]
    pub fn from_le_bytes(bytes: &[u8; ZEROPACK_HEADER_LEN]) -> Self {
        let mut magic = [0u8; 8];
        magic.copy_from_slice(&bytes[0..8]);

        let version = u16::from_le_bytes([bytes[8], bytes[9]]);
        let kind = bytes[10];
        let flags = bytes[11];
        let section_count = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
        let total_size = u64::from_le_bytes([
            bytes[16], bytes[17], bytes[18], bytes[19], bytes[20], bytes[21], bytes[22], bytes[23],
        ]);

        let mut header_dir_blake3 = [0u8; 32];
        header_dir_blake3.copy_from_slice(&bytes[24..56]);

        let mut base_model_blake3 = [0u8; 32];
        base_model_blake3.copy_from_slice(&bytes[56..88]);

        let mut reserved = [0u8; 40];
        reserved.copy_from_slice(&bytes[88..128]);

        Self {
            magic,
            version,
            kind,
            flags,
            section_count,
            total_size,
            header_dir_blake3,
            base_model_blake3,
            reserved,
        }
    }

    /// Validate all header, size, alignment, reserved, and checked directory-bound invariants.
    pub fn validate_header(&self, actual_file_len: u64) -> Result<ModuleKind, ZeroPackError> {
        if self.magic != ZEROPACK_MAGIC {
            return Err(ZeroPackError::InvalidMagic);
        }
        if self.version != ZEROPACK_VERSION {
            return Err(ZeroPackError::UnsupportedVersion(self.version));
        }
        let kind =
            ModuleKind::from_u8(self.kind).ok_or(ZeroPackError::InvalidModuleKind(self.kind))?;
        if self.flags != 0 {
            return Err(ZeroPackError::UnsupportedFlags(self.flags));
        }
        if self.reserved != [0u8; 40] {
            return Err(ZeroPackError::NonZeroReserved);
        }
        if self.section_count > ZEROPACK_MAX_SECTIONS {
            return Err(ZeroPackError::TooManySections(self.section_count));
        }
        if self.total_size != actual_file_len {
            return Err(ZeroPackError::FileSizeMismatch {
                header: self.total_size,
                actual: actual_file_len,
            });
        }
        if self.total_size > isize::MAX as u64 {
            return Err(ZeroPackError::FileTooLarge(self.total_size));
        }
        if self.total_size < ZEROPACK_HEADER_LEN as u64 {
            return Err(ZeroPackError::DirectoryOutOfBounds {
                dir_end: ZEROPACK_HEADER_LEN as u64,
                total_size: self.total_size,
            });
        }
        if !self.total_size.is_multiple_of(ZEROPACK_SECTION_ALIGN) {
            return Err(ZeroPackError::UnalignedFileSize(self.total_size));
        }

        let dir_end = wire::directory_end(self.section_count)?;
        if dir_end > self.total_size {
            return Err(ZeroPackError::DirectoryOutOfBounds {
                dir_end,
                total_size: self.total_size,
            });
        }

        Ok(kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_wire_codec_round_trips_all_module_kinds() {
        let all = [
            ModuleKind::Skill,
            ModuleKind::Knowledge,
            ModuleKind::Sense,
            ModuleKind::Turbo,
            ModuleKind::Judge,
            ModuleKind::Language,
            ModuleKind::Bridge,
            ModuleKind::Tone,
        ];
        for (idx, kind) in all.iter().enumerate() {
            assert_eq!(kind.as_u8(), (idx + 1) as u8);
            assert_eq!(ModuleKind::from_u8(kind.as_u8()), Some(*kind));

            let mut hdr = ZeroPackHeader::new(*kind, 3, 320);
            hdr.header_dir_blake3[0] = idx as u8;
            hdr.header_dir_blake3[31] = 0xA5;
            hdr.base_model_blake3[0] = 0x5A;

            let wire = hdr.to_le_bytes();
            assert_eq!(wire.len(), ZEROPACK_HEADER_LEN);
            assert_eq!(&wire[0..8], &ZEROPACK_MAGIC);
            assert_eq!(&wire[8..10], &ZEROPACK_VERSION.to_le_bytes());

            let decoded = ZeroPackHeader::from_le_bytes(&wire);
            assert_eq!(decoded, hdr);
            assert_eq!(decoded.validate_header(320), Ok(*kind));
        }
    }

    #[test]
    fn valid_header_with_exact_directory_size_passes() {
        // 128-byte header + 3 * 64-byte section entries = 320 bytes.
        let hdr = ZeroPackHeader::new(ModuleKind::Skill, 3, 320);
        assert_eq!(hdr.validate_header(320), Ok(ModuleKind::Skill));
    }

    #[test]
    fn impossible_directory_size_is_rejected() {
        // Regression test for Astra 6.3 audit finding: 3 sections cannot fit in 256 bytes.
        let hdr = ZeroPackHeader::new(ModuleKind::Skill, 3, 256);
        assert_eq!(
            hdr.validate_header(256),
            Err(ZeroPackError::DirectoryOutOfBounds {
                dir_end: 320,
                total_size: 256,
            })
        );
    }

    #[test]
    fn malformed_headers_fail_with_expected_errors() {
        let mut bad_magic = ZeroPackHeader::new(ModuleKind::Skill, 0, 128);
        bad_magic.magic[0] = b'X';
        assert_eq!(
            bad_magic.validate_header(128),
            Err(ZeroPackError::InvalidMagic)
        );

        let mut bad_ver = ZeroPackHeader::new(ModuleKind::Skill, 0, 128);
        bad_ver.version = 2;
        assert_eq!(
            bad_ver.validate_header(128),
            Err(ZeroPackError::UnsupportedVersion(2))
        );

        for raw_kind in [0u8, 9u8, 255u8] {
            let mut bad_kind = ZeroPackHeader::new(ModuleKind::Skill, 0, 128);
            bad_kind.kind = raw_kind;
            assert_eq!(
                bad_kind.validate_header(128),
                Err(ZeroPackError::InvalidModuleKind(raw_kind))
            );
        }

        let mut bad_flags = ZeroPackHeader::new(ModuleKind::Skill, 0, 128);
        bad_flags.flags = 1;
        assert_eq!(
            bad_flags.validate_header(128),
            Err(ZeroPackError::UnsupportedFlags(1))
        );

        let mut bad_reserved = ZeroPackHeader::new(ModuleKind::Skill, 0, 128);
        bad_reserved.reserved[39] = 1;
        assert_eq!(
            bad_reserved.validate_header(128),
            Err(ZeroPackError::NonZeroReserved)
        );

        let too_many = ZeroPackHeader::new(ModuleKind::Skill, ZEROPACK_MAX_SECTIONS + 1, 131_072);
        assert_eq!(
            too_many.validate_header(131_072),
            Err(ZeroPackError::TooManySections(ZEROPACK_MAX_SECTIONS + 1))
        );

        let unaligned = ZeroPackHeader::new(ModuleKind::Skill, 3, 321);
        assert_eq!(
            unaligned.validate_header(321),
            Err(ZeroPackError::UnalignedFileSize(321))
        );

        let mismatch = ZeroPackHeader::new(ModuleKind::Skill, 3, 320);
        assert_eq!(
            mismatch.validate_header(384),
            Err(ZeroPackError::FileSizeMismatch {
                header: 320,
                actual: 384,
            })
        );
    }
}
