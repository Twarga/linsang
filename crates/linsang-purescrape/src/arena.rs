//! Fixed-capacity reusable scratch arena for zero-reallocation HTML extraction.

use std::ops::Range;

/// Fixed 256 KB scratch arena capacity.
pub const ARENA_CAPACITY: usize = 256 * 1024;

/// Fixed maximum number of extracted block ranges tracked inside [`ArenaScratch`].
pub const MAX_EXTRACTED_BLOCKS: usize = 2048;

/// Reusable fixed-capacity byte buffer guaranteeing zero reallocation on reuse.
///
/// Always stores valid UTF-8. Pushing text that exceeds remaining space
/// truncates cleanly on a UTF-8 character boundary and sets `truncated = true`.
#[derive(Debug, Clone)]
pub struct ArenaScratch {
    buf: Box<[u8]>,
    len: usize,
    high_water: usize,
    truncated: bool,
    blocks: Box<[(usize, usize)]>,
    block_count: usize,
}

impl Default for ArenaScratch {
    fn default() -> Self {
        Self::new()
    }
}

impl ArenaScratch {
    /// Allocate a fixed 256 KB scratch arena and fixed block-range table.
    pub fn new() -> Self {
        Self::with_capacity(ARENA_CAPACITY)
    }

    /// Allocate a fixed scratch arena with an explicit byte capacity.
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            buf: vec![0u8; capacity].into_boxed_slice(),
            len: 0,
            high_water: 0,
            truncated: false,
            blocks: vec![(0, 0); MAX_EXTRACTED_BLOCKS].into_boxed_slice(),
            block_count: 0,
        }
    }

    /// Clear logical contents while retaining backing allocations and telemetry.
    pub fn reset(&mut self) {
        self.len = 0;
        self.truncated = false;
        self.block_count = 0;
    }

    /// Reset peak-usage telemetry to the current logical length.
    pub fn reset_telemetry(&mut self) {
        self.high_water = self.len;
    }

    /// Fixed text buffer capacity in bytes (never changes after construction).
    pub fn capacity(&self) -> usize {
        self.buf.len()
    }

    /// Current logical byte length.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether no bytes are currently stored.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Remaining writable bytes before truncation occurs.
    pub fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.len)
    }

    /// Whether any write or block insertion since the last [`Self::reset`] was truncated.
    pub fn was_truncated(&self) -> bool {
        self.truncated
    }

    /// Highest logical byte length ever observed on this arena instance.
    pub fn high_water_bytes(&self) -> usize {
        self.high_water
    }

    /// Raw pointer to the fixed backing text buffer (useful for zero-reallocation proofs).
    pub fn as_ptr(&self) -> *const u8 {
        self.buf.as_ptr()
    }

    /// Save the current write cursor so a discarded block can be rewound in O(1).
    pub fn mark(&self) -> usize {
        self.len
    }

    /// Rewind the logical write cursor to a previously captured UTF-8 mark.
    pub fn truncate(&mut self, mark: usize) {
        if mark < self.len {
            let mut safe = mark;
            while safe > 0 && !self.as_str().is_char_boundary(safe) {
                safe -= 1;
            }
            self.len = safe;
        }
    }

    /// Append a block range into the fixed pre-allocated slot table.
    pub(crate) fn push_block_range(&mut self, start: usize, end: usize) -> bool {
        if self.block_count >= self.blocks.len() {
            self.truncated = true;
            return false;
        }
        self.blocks[self.block_count] = (start, end);
        self.block_count += 1;
        true
    }

    /// Borrow all recorded block ranges for the current document.
    pub(crate) fn block_ranges(&self) -> &[(usize, usize)] {
        &self.blocks[..self.block_count]
    }

    /// Append a single UTF-8 character if space remains; otherwise mark truncated.
    pub fn push_char(&mut self, ch: char) -> bool {
        let mut tmp = [0u8; 4];
        let encoded = ch.encode_utf8(&mut tmp).as_bytes();
        if encoded.len() > self.remaining() {
            self.truncated = true;
            return false;
        }
        self.buf[self.len..self.len + encoded.len()].copy_from_slice(encoded);
        self.len += encoded.len();
        if self.len > self.high_water {
            self.high_water = self.len;
        }
        true
    }

    /// Append as many complete UTF-8 characters from `s` as fit without reallocating.
    ///
    /// Returns the number of bytes actually written.
    pub fn push_str(&mut self, s: &str) -> usize {
        let rem = self.remaining();
        let src = s.as_bytes();
        if src.len() <= rem {
            self.buf[self.len..self.len + src.len()].copy_from_slice(src);
            self.len += src.len();
            if self.len > self.high_water {
                self.high_water = self.len;
            }
            return src.len();
        }
        self.truncated = true;
        let mut end = rem;
        while end > 0 && !s.is_char_boundary(end) {
            end -= 1;
        }
        if end > 0 {
            self.buf[self.len..self.len + end].copy_from_slice(&src[..end]);
            self.len += end;
            if self.len > self.high_water {
                self.high_water = self.len;
            }
        }
        end
    }

    /// View active bytes in the arena.
    pub fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }

    /// View active UTF-8 text in the arena.
    pub fn as_str(&self) -> &str {
        // Every write goes through push_char / push_str on valid UTF-8 and truncates
        // strictly on char boundaries.
        std::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }

    /// Borrow a sub-range of active UTF-8 text.
    pub fn slice(&self, range: Range<usize>) -> &str {
        self.as_str().get(range).unwrap_or("")
    }
}
