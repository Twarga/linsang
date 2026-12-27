use super::*;
use ZeroPackError as Error;

pub const MAX_DECOMPRESSED_SECTION: u64 = 256 * 1024 * 1024;
pub const MAX_COMPRESSION_RATIO: u64 = 64;
pub const MAX_ZSTD_WINDOW_LOG: u32 = 27;

pub(crate) fn directory_end(count: u32) -> Result<u64, Error> {
    u64::from(count)
        .checked_mul(ZEROPACK_SECTION_ENTRY_LEN)
        .and_then(|len| len.checked_add(ZEROPACK_HEADER_LEN as u64))
        .ok_or(Error::InvalidRange)
}

pub(crate) fn digest(header: &[u8; 128], directory: &[u8]) -> [u8; 32] {
    *blake3::Hasher::new()
        .update(&header[..24])
        .update(&header[56..])
        .update(directory)
        .finalize()
        .as_bytes()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum SectionType {
    ManifestJson = 1,
    LoraGguf = 2,
    PromptSystem = 3,
    GrammarSchema = 4,
    ProbeHead = 5,
    AssetsTar = 6,
    LuauScript = 7,
    MicroIndexDb = 8,
    KbZstdBlocks = 9,
    EvalSuite = 10,
    ExtraWeights = 11,
}
use SectionType::*;

impl SectionType {
    pub const ALL: [Self; 11] = [
        ManifestJson,
        LoraGguf,
        PromptSystem,
        GrammarSchema,
        ProbeHead,
        AssetsTar,
        LuauScript,
        MicroIndexDb,
        KbZstdBlocks,
        EvalSuite,
        ExtraWeights,
    ];

    pub fn from_u32(id: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|t| *t as u32 == id)
    }

    pub(crate) fn check_encoding(self, codec: Compression) -> Result<(), Error> {
        let allowed = match self {
            AssetsTar => true,
            KbZstdBlocks | EvalSuite => codec == Compression::Zstd,
            _ => codec == Compression::Raw,
        };
        if allowed {
            Ok(())
        } else {
            Err(Error::InvalidEncoding(self))
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Compression {
    Raw = 0,
    Zstd = 1,
}

impl ModuleKind {
    /// Unconditional requirements. Judge additionally needs either weights or a probe.
    pub const fn required_sections(self) -> &'static [SectionType] {
        match self {
            Self::Skill => &[ManifestJson, LoraGguf, GrammarSchema],
            Self::Knowledge => &[ManifestJson, MicroIndexDb, KbZstdBlocks],
            Self::Sense | Self::Turbo => &[ManifestJson, ExtraWeights],
            Self::Judge => &[ManifestJson],
            Self::Language | Self::Tone => &[ManifestJson, LoraGguf],
            Self::Bridge => &[ManifestJson, LuauScript],
        }
    }

    pub const fn optional_sections(self) -> &'static [SectionType] {
        match self {
            Self::Skill => &[PromptSystem, AssetsTar, LuauScript, EvalSuite],
            Self::Knowledge => &[EvalSuite],
            Self::Sense => &[LuauScript],
            Self::Turbo => &[EvalSuite],
            Self::Judge => &[ExtraWeights, ProbeHead, EvalSuite],
            Self::Language => &[PromptSystem, EvalSuite],
            Self::Bridge => &[EvalSuite],
            Self::Tone => &[PromptSystem, EvalSuite],
        }
    }

    pub fn validate_sections(self, types: &[SectionType]) -> Result<(), Error> {
        let req = self.required_sections();
        let opt = self.optional_sections();
        for (i, &t) in types.iter().enumerate() {
            if types[..i].contains(&t) {
                return Err(Error::Duplicate(t));
            }
            if !req.contains(&t) && !opt.contains(&t) {
                return Err(Error::UnexpectedSection(self, t));
            }
        }
        for &t in req {
            if !types.contains(&t) {
                return Err(Error::Missing(t));
            }
        }
        if self == Self::Judge && !types.contains(&ExtraWeights) && !types.contains(&ProbeHead) {
            return Err(Error::MissingJudgeWeights);
        }
        Ok(())
    }

    /// Whether `LNSG-SPEC.md` §5 mandates a non-zero `base_model_blake3` lock.
    pub fn requires_base_model_lock(self, types: &[SectionType]) -> bool {
        match self {
            Self::Skill | Self::Turbo | Self::Language | Self::Tone => true,
            Self::Judge => types.contains(&ProbeHead),
            Self::Knowledge | Self::Sense | Self::Bridge => false,
        }
    }

    /// Validate kind-specific `base_model_blake3` requirements.
    pub fn validate_base_model_lock(
        self,
        types: &[SectionType],
        base_model_blake3: [u8; 32],
    ) -> Result<(), Error> {
        let is_zero = base_model_blake3 == [0; 32];
        if self.requires_base_model_lock(types) {
            if is_zero {
                return Err(Error::MissingBaseModelLock(self));
            }
        } else if self != Self::Judge && !is_zero {
            return Err(Error::UnexpectedBaseModelLock(self));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SectionEntry {
    pub section_type: SectionType,
    pub compression: Compression,
    pub offset: u64,
    pub stored_size: u64,
    pub logical_size: u64,
    pub section_blake3: [u8; 32],
}

impl SectionEntry {
    pub fn to_le_bytes(&self) -> [u8; 64] {
        let mut b = [0; 64];
        b[..4].copy_from_slice(&(self.section_type as u32).to_le_bytes());
        b[4..8].copy_from_slice(&(self.compression as u32).to_le_bytes());
        b[8..16].copy_from_slice(&self.offset.to_le_bytes());
        b[16..24].copy_from_slice(&self.stored_size.to_le_bytes());
        b[24..32].copy_from_slice(&self.logical_size.to_le_bytes());
        b[32..].copy_from_slice(&self.section_blake3);
        b
    }

    pub fn from_le_bytes(b: &[u8; 64]) -> Result<Self, Error> {
        let id = u32::from_le_bytes(b[..4].try_into().unwrap());
        Ok(Self {
            section_type: SectionType::from_u32(id).ok_or(Error::InvalidSectionType(id))?,
            compression: match u32::from_le_bytes(b[4..8].try_into().unwrap()) {
                0 => Compression::Raw,
                1 => Compression::Zstd,
                c => return Err(Error::InvalidCompression(c)),
            },
            offset: u64::from_le_bytes(b[8..16].try_into().unwrap()),
            stored_size: u64::from_le_bytes(b[16..24].try_into().unwrap()),
            logical_size: u64::from_le_bytes(b[24..32].try_into().unwrap()),
            section_blake3: b[32..].try_into().unwrap(),
        })
    }

    pub(crate) fn end(&self) -> Result<u64, Error> {
        self.offset
            .checked_add(self.stored_size)
            .ok_or(Error::InvalidRange)
    }

    pub(crate) fn validate_sizes(&self) -> Result<(), Error> {
        self.section_type.check_encoding(self.compression)?;
        match self.compression {
            Compression::Raw if self.logical_size != self.stored_size => Err(Error::SizeMismatch),
            Compression::Zstd
                if self.stored_size == 0
                    || self.logical_size.div_ceil(MAX_COMPRESSION_RATIO) > self.stored_size
                    || (self.section_type != KbZstdBlocks
                        && self.logical_size > MAX_DECOMPRESSED_SECTION) =>
            {
                Err(Error::CompressionLimit)
            }
            _ => Ok(()),
        }
    }
}
