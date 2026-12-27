use super::*;
use memmap2::Mmap;
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
    sync::Arc,
};
use SectionType::KbZstdBlocks;
use ZeroPackError as Error;

fn encode_frame(dst: &mut Vec<u8>, data: &[u8], level: i32) -> Result<(), Error> {
    let start = dst.len();
    let mut encoder = zstd::Encoder::new(&mut *dst, level)?;
    encoder.window_log(MAX_ZSTD_WINDOW_LOG)?;
    encoder.include_checksum(true)?;
    encoder.set_pledged_src_size(Some(data.len() as u64))?;
    encoder.write_all(data)?;
    encoder.finish()?;
    if (data.len() as u64).div_ceil(MAX_COMPRESSION_RATIO) > dst[start..].len() as u64 {
        return Err(Error::CompressionLimit);
    }
    Ok(())
}

pub struct ZeroPackWriter {
    kind: ModuleKind,
    pub base_model_blake3: [u8; 32],
    pub level: i32,
    sections: Vec<(SectionEntry, Vec<u8>)>,
}

impl ZeroPackWriter {
    pub fn new(kind: ModuleKind) -> Self {
        Self {
            kind,
            base_model_blake3: [0; 32],
            level: zstd::DEFAULT_COMPRESSION_LEVEL,
            sections: Vec::new(),
        }
    }

    /// Supply logical bytes. KB sections are sequences of checksummed Zstd frames.
    pub fn add_section(
        &mut self,
        section_type: SectionType,
        compression: Compression,
        data: impl AsRef<[u8]>,
    ) -> Result<(), Error> {
        section_type.check_encoding(compression)?;
        if self
            .sections
            .iter()
            .any(|(e, _)| e.section_type == section_type)
        {
            return Err(Error::Duplicate(section_type));
        }
        let data = data.as_ref();
        let logical_size = data.len() as u64;
        let stored = match compression {
            Compression::Raw => data.to_vec(),
            Compression::Zstd => {
                let mut bytes = Vec::new();
                if section_type == KbZstdBlocks && !data.is_empty() {
                    for block in data.chunks(1024 * 1024) {
                        encode_frame(&mut bytes, block, self.level)?;
                    }
                } else {
                    if logical_size > MAX_DECOMPRESSED_SECTION {
                        return Err(Error::CompressionLimit);
                    }
                    encode_frame(&mut bytes, data, self.level)?;
                }
                bytes
            }
        };
        let entry = SectionEntry {
            section_type,
            compression,
            offset: 0,
            stored_size: stored.len() as u64,
            logical_size,
            section_blake3: *blake3::hash(&stored).as_bytes(),
        };
        entry.validate_sizes()?;
        self.sections.push((entry, stored));
        Ok(())
    }

    pub fn write(&self, path: impl AsRef<Path>) -> Result<ZeroPackHeader, Error> {
        let types: Vec<_> = self.sections.iter().map(|(e, _)| e.section_type).collect();
        self.kind.validate_sections(&types)?;
        self.kind
            .validate_base_model_lock(&types, self.base_model_blake3)?;
        // Each type is unique, so the count fits in u32 and is below the format cap.
        let count = self.sections.len() as u32;
        let mut cursor = wire::directory_end(count)?;
        let mut directory = Vec::new();
        for &(mut entry, _) in &self.sections {
            entry.offset = cursor;
            cursor = entry
                .end()?
                .checked_next_multiple_of(ZEROPACK_SECTION_ALIGN)
                .ok_or(Error::InvalidRange)?;
            directory.extend_from_slice(&entry.to_le_bytes());
        }
        let mut header = ZeroPackHeader::new(self.kind, count, cursor);
        header.validate_header(cursor)?;
        header.base_model_blake3 = self.base_model_blake3;
        header.header_dir_blake3 = wire::digest(&header.to_le_bytes(), &directory);
        store::atomic_write(path.as_ref(), |out| {
            out.write_all(&header.to_le_bytes())?;
            out.write_all(&directory)?;
            for (_, bytes) in &self.sections {
                out.write_all(bytes)?;
                let pad = bytes
                    .len()
                    .checked_next_multiple_of(64)
                    .ok_or(Error::InvalidRange)?
                    .checked_sub(bytes.len())
                    .ok_or(Error::InvalidRange)?;
                out.write_all(&[0; 64][..pad])?;
            }
            Ok(())
        })?;
        Ok(header)
    }
}

#[derive(Debug, Clone)]
enum PackBacking {
    Owned(Arc<[u8]>),
    Mapped(Arc<Mmap>),
}

impl AsRef<[u8]> for PackBacking {
    fn as_ref(&self) -> &[u8] {
        match self {
            Self::Owned(bytes) => bytes,
            Self::Mapped(map) => map,
        }
    }
}

/// Upper bound on safe owned-memory `ZeroPackPack::open()` reads (256 MiB).
/// Larger packs (e.g., multi-GB `.lnsg-kb`) require `open_mmap_unchecked` on an
/// immutable store-owned file.
pub const MAX_OWNED_PACK_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct ZeroPackPack {
    backing: PackBacking,
    header: ZeroPackHeader,
    kind: ModuleKind,
    entries: Vec<SectionEntry>,
}

impl ZeroPackPack {
    /// Open an untrusted or external file into bounded owned memory so
    /// concurrent modification or truncation of `path` cannot cause UB.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, Error> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        if len < ZEROPACK_HEADER_LEN as u64 {
            return Err(Error::DirectoryOutOfBounds {
                dir_end: ZEROPACK_HEADER_LEN as u64,
                total_size: len,
            });
        }
        if len > MAX_OWNED_PACK_BYTES {
            return Err(Error::FileTooLarge(len));
        }
        // Validate fixed 128-byte header before reserving the body buffer.
        let mut hdr_bytes = [0u8; ZEROPACK_HEADER_LEN];
        file.read_exact(&mut hdr_bytes)?;
        let header = ZeroPackHeader::from_le_bytes(&hdr_bytes);
        header.validate_header(len)?;

        let mut buf = Vec::new();
        buf.try_reserve_exact(len as usize)
            .map_err(|_| Error::FileTooLarge(len))?;
        buf.extend_from_slice(&hdr_bytes);
        let remaining = len - ZEROPACK_HEADER_LEN as u64;
        file.take(remaining.saturating_add(1))
            .read_to_end(&mut buf)?;
        if buf.len() as u64 != len {
            return Err(Error::FileSizeMismatch {
                header: len,
                actual: buf.len() as u64,
            });
        }
        Self::from_backing(PackBacking::Owned(Arc::from(buf.into_boxed_slice())))
    }

    /// Map a file read-only without copying.
    ///
    /// # Safety
    /// The caller must guarantee the underlying file is never modified,
    /// truncated, or replaced in place for the lifetime of this pack and
    /// all clones derived from it (e.g., sealed files inside `ImmutablePackStore`).
    pub unsafe fn open_mmap_unchecked(path: impl AsRef<Path>) -> Result<Self, Error> {
        let file = File::open(path)?;
        let len = file.metadata()?.len();
        if len < 128 {
            return Err(Error::DirectoryOutOfBounds {
                dir_end: 128,
                total_size: len,
            });
        }
        if len > isize::MAX as u64 {
            return Err(Error::FileTooLarge(len));
        }
        // SAFETY: guaranteed by caller's immutability contract.
        let map = Arc::new(unsafe { Mmap::map(&file)? });
        Self::from_backing(PackBacking::Mapped(map))
    }

    fn from_backing(backing: PackBacking) -> Result<Self, Error> {
        let map = backing.as_ref();
        let bytes = map
            .get(..128)
            .ok_or(Error::InvalidRange)?
            .try_into()
            .unwrap();
        let header = ZeroPackHeader::from_le_bytes(bytes);
        let kind = header.validate_header(map.len() as u64)?;
        let dir_end = wire::directory_end(header.section_count)?;
        let directory = &map[128..dir_end as usize];
        if wire::digest(bytes, directory) != header.header_dir_blake3 {
            return Err(Error::HeaderDigest);
        }
        let mut entries = Vec::new();
        let mut ranges = Vec::new();
        let (records, remainder) = directory.as_chunks::<64>();
        debug_assert!(remainder.is_empty());
        for record in records {
            let entry = SectionEntry::from_le_bytes(record)?;
            let end = entry.end()?;
            if entry.offset < dir_end || !entry.offset.is_multiple_of(64) || end > header.total_size
            {
                return Err(Error::InvalidRange);
            }
            entry.validate_sizes()?;
            if entry.stored_size != 0 {
                ranges.push((entry.offset, end));
            }
            entries.push(entry);
        }
        let types: Vec<_> = entries.iter().map(|e| e.section_type).collect();
        kind.validate_sections(&types)?;
        kind.validate_base_model_lock(&types, header.base_model_blake3)?;
        ranges.sort_unstable();
        let mut last = dir_end;
        for (start, end) in ranges {
            if start < last {
                return Err(Error::Overlap);
            }
            if map[last as usize..start as usize].iter().any(|&b| b != 0) {
                return Err(Error::InvalidPadding);
            }
            last = end;
        }
        if map[last as usize..].iter().any(|&b| b != 0) {
            return Err(Error::InvalidPadding);
        }
        Ok(Self {
            backing,
            header,
            kind,
            entries,
        })
    }

    pub fn header(&self) -> &ZeroPackHeader {
        &self.header
    }
    pub fn kind(&self) -> ModuleKind {
        self.kind
    }
    pub fn sections(&self) -> &[SectionEntry] {
        &self.entries
    }
    pub fn file_blake3(&self) -> blake3::Hash {
        blake3::hash(self.backing.as_ref())
    }

    fn stored(&self, entry: &SectionEntry) -> Result<&[u8], Error> {
        self.backing
            .as_ref()
            .get(entry.offset as usize..entry.end()? as usize)
            .ok_or(Error::InvalidRange)
    }

    fn lookup(&self, t: SectionType, codec: Compression) -> Result<(&SectionEntry, &[u8]), Error> {
        let e = self
            .entries
            .iter()
            .find(|e| e.section_type == t)
            .ok_or(Error::Missing(t))?;
        if e.compression != codec {
            return Err(Error::InvalidEncoding(t));
        }
        Ok((e, self.stored(e)?))
    }

    pub fn raw_section(&self, t: SectionType) -> Result<&[u8], Error> {
        Ok(self.lookup(t, Compression::Raw)?.1)
    }

    pub fn decode_zstd(&self, t: SectionType) -> Result<Vec<u8>, Error> {
        let (e, data) = self.lookup(t, Compression::Zstd)?;
        if e.logical_size > MAX_DECOMPRESSED_SECTION {
            return Err(Error::CompressionLimit);
        }
        if t == KbZstdBlocks {
            let mut out = Vec::with_capacity(e.logical_size as usize);
            visit_blocks(data, e.logical_size, |block| out.extend_from_slice(block))?;
            Ok(out)
        } else {
            decode(data, e.logical_size)
        }
    }

    /// Decode one checksummed frame at a relative byte offset. Returns the
    /// logical bytes and the next frame offset (stored_size at end).
    pub fn kb_block(&self, offset: u64) -> Result<(Vec<u8>, u64), Error> {
        let (e, data) = self.lookup(KbZstdBlocks, Compression::Zstd)?;
        let (block, len) = frame(
            data.get(offset as usize..).ok_or(Error::InvalidRange)?,
            e.logical_size,
        )?;
        Ok((
            block,
            offset.checked_add(len as u64).ok_or(Error::InvalidRange)?,
        ))
    }

    pub fn verify_all_sections(&self) -> Result<(), Error> {
        let mut sorted = self.entries.clone();
        sorted.sort_by_key(|e| e.offset);
        for e in sorted {
            let data = self.stored(&e)?;
            if blake3::hash(data).as_bytes() != &e.section_blake3 {
                return Err(Error::SectionDigest(e.section_type));
            }
            if e.section_type == KbZstdBlocks {
                visit_blocks(data, e.logical_size, |_| {})?;
            } else if e.compression == Compression::Zstd {
                decode(data, e.logical_size)?;
            }
        }
        Ok(())
    }
}

fn decode(data: &[u8], expected: u64) -> Result<Vec<u8>, Error> {
    if expected > MAX_DECOMPRESSED_SECTION {
        return Err(Error::CompressionLimit);
    }
    let out = decode_bounded(data, expected)?;
    if out.len() as u64 != expected {
        return Err(Error::SizeMismatch);
    }
    Ok(out)
}

fn decode_bounded(data: &[u8], limit: u64) -> Result<Vec<u8>, Error> {
    let mut decoder = zstd::Decoder::with_buffer(data)?;
    decoder.window_log_max(MAX_ZSTD_WINDOW_LOG)?;
    let mut out = Vec::new();
    decoder.by_ref().take(limit).read_to_end(&mut out)?;
    // Force end-of-frame and checksum validation even for a zero-length section.
    if decoder.read(&mut [0])? != 0 {
        return Err(Error::SizeMismatch);
    }
    Ok(out)
}

fn frame(data: &[u8], remaining: u64) -> Result<(Vec<u8>, usize), Error> {
    // Standard Zstd magic and Frame_Header_Descriptor.Content_Checksum_flag.
    if !data.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) || data.get(4).is_none_or(|b| b & 4 == 0) {
        return Err(Error::InvalidFrame);
    }
    let len = zstd::zstd_safe::find_frame_compressed_size(data).map_err(|_| Error::InvalidFrame)?;
    let bytes = data.get(..len).ok_or(Error::InvalidFrame)?;
    // Zstd permits streaming frames without an embedded content size.
    // Bound output independently of any frame header supplied by the producer.
    let limit = remaining.min(MAX_DECOMPRESSED_SECTION).min(
        (len as u64)
            .checked_mul(MAX_COMPRESSION_RATIO)
            .ok_or(Error::InvalidRange)?,
    );
    Ok((decode_bounded(bytes, limit)?, len))
}

fn visit_blocks(
    mut data: &[u8],
    mut remaining: u64,
    mut visit: impl FnMut(&[u8]),
) -> Result<(), Error> {
    while !data.is_empty() {
        let (block, len) = frame(data, remaining)?;
        remaining = remaining
            .checked_sub(block.len() as u64)
            .ok_or(Error::SizeMismatch)?;
        visit(&block);
        data = &data[len..];
    }
    if remaining != 0 {
        return Err(Error::SizeMismatch);
    }
    Ok(())
}
