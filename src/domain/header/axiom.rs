use std::ops::Range;

use crate::domain::header::checksum::{ChecksumStrategy, StandardRollingSum};

/// Stable D2S Header Constants
/// 
/// These constants define the physical layout of the standard D2S save game header.

pub const D2S_MAGIC: u32 = 0xaa55aa55;

pub(crate) fn has_save_magic(bytes: &[u8]) -> bool {
    bytes.starts_with(&D2S_MAGIC.to_le_bytes())
}

pub const MAGIC_OFFSET: usize = 0;
pub const VERSION_OFFSET: usize = 4;

const VERSION_END: usize = VERSION_OFFSET + size_of::<u32>();

#[track_caller]
pub(crate) fn read_header_u32(bytes: &[u8], offset: usize) -> u32 {
    let end = offset + size_of::<u32>();
    u32::from_le_bytes(bytes[offset..end].try_into().unwrap())
}

#[track_caller]
pub(crate) fn read_save_version(bytes: &[u8]) -> u32 {
    read_header_u32(bytes, VERSION_OFFSET)
}

pub(crate) fn try_read_save_version(bytes: &[u8]) -> Option<u32> {
    (bytes.len() >= VERSION_END).then(|| read_save_version(bytes))
}

pub(crate) fn try_read_save_class(bytes: &[u8]) -> Option<u8> {
    bytes.get(CHAR_CLASS_OFFSET).copied()
}

/// Resolves whether a save file uses the Expansion (LOD) progression and waypoint layout.
///
/// Alpha v105 (`version == 105`) is structurally Expansion even when byte 271
/// (`EXPANSION_FLAG_OFFSET`) is `0x00`.
pub fn is_expansion_save(bytes: &[u8]) -> bool {
    if try_read_save_version(bytes) == Some(105) {
        return true;
    }
    bytes
        .get(EXPANSION_FLAG_OFFSET)
        .map(|byte| (byte & 0x20) != 0)
        .unwrap_or(true)
}

/// Returns whether a D2S save file is Hardcore (`CHAR_STATUS_OFFSET` bit `0x04`).
pub fn is_hardcore_save(bytes: &[u8]) -> bool {
    bytes
        .get(CHAR_STATUS_OFFSET)
        .map(|byte| (byte & 0x04) != 0)
        .unwrap_or(false)
}

pub const FILE_SIZE_OFFSET: usize = 8;
pub const CHECKSUM_OFFSET: usize = 12;
pub(crate) const FILE_SIZE_RANGE: Range<usize> =
    FILE_SIZE_OFFSET..FILE_SIZE_OFFSET + size_of::<u32>();
pub(crate) const CHECKSUM_RANGE: Range<usize> =
    CHECKSUM_OFFSET..CHECKSUM_OFFSET + size_of::<u32>();
pub const ACTIVE_WEAPON_OFFSET: usize = 16;
pub const CHAR_STATUS_OFFSET: usize = 20;
pub const CHAR_CLASS_OFFSET: usize = 24;
pub const CHAR_LEVEL_OFFSET: usize = 27;
pub const LAST_PLAYED_OFFSET: usize = 32;
pub const CHAR_NAME_OFFSET: usize = 299;
pub const CHAR_NAME_LEN: usize = 48;
pub const ACTIVE_ACT_OFFSET: usize = 21;
pub const PROGRESS_FLAG_OFFSET: usize = 108;
pub const EXPANSION_FLAG_OFFSET: usize = 271;

/// Minimum header length required to reach the end of the character name field.
pub const MIN_HEADER_LEN: usize = CHAR_NAME_OFFSET + CHAR_NAME_LEN;

/// Axiomatic authority for D2S save header behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeaderAxiom {
    pub version: u32,
}

impl HeaderAxiom {
    pub fn new(version: u32) -> Self {
        Self { version }
    }

    /// Returns the appropriate checksum strategy for this version.
    pub fn checksum_strategy(&self) -> Box<dyn ChecksumStrategy> {
        Box::new(self.rolling_checksum())
    }

    pub(crate) fn rolling_checksum(&self) -> StandardRollingSum {
        // Alpha v105 and Retail (v1.10+) currently use the same rolling sum.
        StandardRollingSum
    }
}
