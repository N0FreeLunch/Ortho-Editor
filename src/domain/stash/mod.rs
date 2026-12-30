// This software is licensed under the PolyForm Noncommercial License 1.0.0.
// Required Notice: Copyright 2026 N0FreeLunch (https://github.com/N0FreeLunch/d2r-core)

//! D2R Shared Stash (`.d2i`) container framing, page-type routing, Chronicle parsing,
//! and lossless round-trip serialization.

use std::borrow::Cow;

use crate::domain::item::{HuffmanTree, Item};
use crate::error::{ParsingError, ParsingFailure, ParsingResult};
use serde::Serialize;

/// Fixed magic bytes at the start of every D2R shared stash page header.
pub const SHARED_STASH_PAGE_MAGIC: [u8; 4] = [0x55, 0xAA, 0x55, 0xAA];

/// Fixed byte length of a D2R shared stash page header (`0x40`).
pub const SHARED_STASH_HEADER_LEN: usize = 64;

/// Fixed magic bytes at the start of a `page_type = 2` Chronicle page body (`+0x40`).
pub const CHRONICLE_PAGE_MAGIC: [u8; 4] = [0xC0, 0xED, 0xEA, 0xC0];

/// Fixed header length of a Chronicle page body (4B magic + 2B version + 3 * 2B counts + 8B reserved).
pub const CHRONICLE_HEADER_LEN: usize = 20;

/// Fixed byte length of each Chronicle entry (4B item_id + 2B source_id + 4B timestamp_minutes).
pub const CHRONICLE_ENTRY_LEN: usize = 10;

/// Fixed trailing buffer length observed at the end of both empty and populated Chronicle pages.
pub const CHRONICLE_TRAILING_BUFFER_LEN: usize = 64;

/// Width in cells of a D2R shared stash tab grid.
pub const SHARED_STASH_GRID_WIDTH: u8 = 10;

/// Height in cells of a D2R shared stash tab grid.
pub const SHARED_STASH_GRID_HEIGHT: u8 = 10;

/// Returns the `(width, height)` grid footprint of an item code from `d2r-data` SSoT.
/// Defaults to `(1, 1)` when no template is registered for the code.
pub fn item_footprint(code: &str) -> (u8, u8) {
    crate::data::DataRepository::get_item_template(code.trim())
        .map(|t| (t.width.max(1), t.height.max(1)))
        .unwrap_or((1, 1))
}

/// Semantic classification of the `page_type` u32 field at header offset `+0x14`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum SharedStashPageType {
    /// Standard shared stash tab (`0`), containing a `JM` counted item list.
    Normal,
    /// Advanced/stackable shared stash tab (`1`), containing a `JM` counted item list.
    Advanced,
    /// Special non-`JM` page (`2`), e.g. account-wide Chronicle payload (`C0 ED EA C0`).
    Special,
    /// Unrecognized page type preserved losslessly.
    Unknown(u32),
}

impl From<u32> for SharedStashPageType {
    fn from(raw: u32) -> Self {
        match raw {
            0 => Self::Normal,
            1 => Self::Advanced,
            2 => Self::Special,
            other => Self::Unknown(other),
        }
    }
}

impl From<SharedStashPageType> for u32 {
    fn from(kind: SharedStashPageType) -> Self {
        match kind {
            SharedStashPageType::Normal => 0,
            SharedStashPageType::Advanced => 1,
            SharedStashPageType::Special => 2,
            SharedStashPageType::Unknown(other) => other,
        }
    }
}

/// Fixed 64-byte header preceding each page inside a D2R shared stash `.d2i` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedStashHeader {
    pub magic: [u8; 4],
    pub format_flag: u32,
    pub version: u32,
    pub gold: u32,
    pub page_len: u32,
    pub page_type: SharedStashPageType,
    pub reserved: [u8; 40],
}

impl SharedStashHeader {
    pub fn from_bytes(bytes: &[u8], page_offset: usize) -> ParsingResult<Self> {
        if bytes.len() < SHARED_STASH_HEADER_LEN {
            return Err(ParsingFailure {
                error: ParsingError::UnexpectedValue {
                    field: "shared_stash.header".to_string(),
                    value: bytes.len().to_string(),
                    reason: format!(
                        "Shared stash page header requires {SHARED_STASH_HEADER_LEN} bytes"
                    ),
                },
                context_stack: vec!["SharedStashHeader::from_bytes".to_string()],
                bit_offset: (page_offset as u64).saturating_mul(8),
                context_relative_offset: 0,
                hint: Some("Verify that the .d2i file is not truncated.".to_string()),
            });
        }

        let magic: [u8; 4] = bytes[0..4].try_into().unwrap();
        if magic != SHARED_STASH_PAGE_MAGIC {
            return Err(ParsingFailure {
                error: ParsingError::UnexpectedValue {
                    field: "shared_stash.magic".to_string(),
                    value: format!(
                        "{:02X} {:02X} {:02X} {:02X}",
                        magic[0], magic[1], magic[2], magic[3]
                    ),
                    reason: "Expected shared stash page magic 55 AA 55 AA".to_string(),
                },
                context_stack: vec!["SharedStashHeader::from_bytes".to_string()],
                bit_offset: (page_offset as u64).saturating_mul(8),
                context_relative_offset: 0,
                hint: Some("Check previous page_len alignment.".to_string()),
            });
        }

        let format_flag = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
        let version = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
        let gold = u32::from_le_bytes(bytes[12..16].try_into().unwrap());
        let page_len = u32::from_le_bytes(bytes[16..20].try_into().unwrap());
        let raw_page_type = u32::from_le_bytes(bytes[20..24].try_into().unwrap());
        let mut reserved = [0u8; 40];
        reserved.copy_from_slice(&bytes[24..64]);

        if (page_len as usize) < SHARED_STASH_HEADER_LEN {
            return Err(ParsingFailure {
                error: ParsingError::UnexpectedValue {
                    field: "shared_stash.page_len".to_string(),
                    value: page_len.to_string(),
                    reason: format!(
                        "Declared page_len is smaller than header size {SHARED_STASH_HEADER_LEN}"
                    ),
                },
                context_stack: vec!["SharedStashHeader::from_bytes".to_string()],
                bit_offset: ((page_offset + 16) as u64).saturating_mul(8),
                context_relative_offset: 16 * 8,
                hint: None,
            });
        }

        Ok(Self {
            magic,
            format_flag,
            version,
            gold,
            page_len,
            page_type: SharedStashPageType::from(raw_page_type),
            reserved,
        })
    }

    pub fn to_bytes(&self, effective_page_len: u32) -> [u8; SHARED_STASH_HEADER_LEN] {
        let mut out = [0u8; SHARED_STASH_HEADER_LEN];
        out[0..4].copy_from_slice(&self.magic);
        out[4..8].copy_from_slice(&self.format_flag.to_le_bytes());
        out[8..12].copy_from_slice(&self.version.to_le_bytes());
        out[12..16].copy_from_slice(&self.gold.to_le_bytes());
        out[16..20].copy_from_slice(&effective_page_len.to_le_bytes());
        let raw_type: u32 = self.page_type.into();
        out[20..24].copy_from_slice(&raw_type.to_le_bytes());
        out[24..64].copy_from_slice(&self.reserved);
        out
    }
}

/// Single 10-byte record inside a `page_type = 2` Chronicle page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ChronicleEntry {
    /// Category-scoped item/recipe identifier.
    pub item_id: u32,
    /// Monster/source identifier (`0` for crafted/runeword entries).
    pub source_id: u16,
    /// Discovery timestamp in Unix minutes.
    pub timestamp_minutes: u32,
}

impl ChronicleEntry {
    pub fn from_bytes(bytes: &[u8]) -> Self {
        Self {
            item_id: u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            source_id: u16::from_le_bytes([bytes[4], bytes[5]]),
            timestamp_minutes: u32::from_le_bytes([bytes[6], bytes[7], bytes[8], bytes[9]]),
        }
    }

    pub fn to_bytes(&self) -> [u8; CHRONICLE_ENTRY_LEN] {
        let mut out = [0u8; CHRONICLE_ENTRY_LEN];
        out[0..4].copy_from_slice(&self.item_id.to_le_bytes());
        out[4..6].copy_from_slice(&self.source_id.to_le_bytes());
        out[6..10].copy_from_slice(&self.timestamp_minutes.to_le_bytes());
        out
    }
}

/// Epistemic confidence tier separating verified binary structures,
/// data-matched single-fixture hypotheses, and unverified opaque regions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum StashEpistemicTier {
    /// Confirmed by binary invariants and/or cache-free round-trip verification.
    Verified,
    /// Structurally framed and matched against `d2r-data`, awaiting multi-fixture confirmation.
    Hypothesis,
    /// Preserved losslessly without semantic promotion.
    Opaque,
}

/// Byte-level breakdown of a shared stash file by epistemic confidence tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct StashEpistemicSummary {
    pub total_bytes: usize,
    pub verified_bytes: usize,
    pub hypothesis_bytes: usize,
    pub opaque_bytes: usize,
}

/// Chronicle category inferred from `d2r-data` cross-referencing (`Hypothesis` tier).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ChronicleCategory {
    SetItems,
    UniqueItems,
    Runewords,
    Other(usize),
}

/// Data-driven clue resolved for a single Chronicle record against `d2r-data`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChronicleResolvedClue {
    pub category: ChronicleCategory,
    pub entry_index: usize,
    pub source_id: u16,
    pub timestamp_minutes: u32,
    pub item_id: u32,
    pub tier: StashEpistemicTier,
    pub matched_name: Option<String>,
    pub clue_note: Option<String>,
}

fn runeword_name_for_saved_id(item_id: u32) -> Option<(&'static str, &'static str)> {
    let witnesses = crate::data::affix_creation_policy::RUNEWORD_SAVED_ID_WITNESSES;
    if let Ok(saved_u16) = u16::try_from(item_id) {
        if let Some(&(row_id, _)) = witnesses.iter().find(|&&(_, saved)| saved == saved_u16) {
            let name = crate::data::runewords::RUNEWORDS
                .iter()
                .find(|rw| rw.id == row_id)
                .map(|rw| rw.name)?;
            return Some((name, "matched via RUNEWORD_SAVED_ID_WITNESSES"));
        }
    }
    let mut checked_bases = Vec::new();
    for &(row_id, saved) in witnesses {
        let Some(base) = (saved as u32).checked_sub(row_id) else {
            continue;
        };
        if checked_bases.contains(&base) {
            continue;
        }
        checked_bases.push(base);
        if let Some(candidate_row) = item_id.checked_sub(base) {
            if let Some(rw) = crate::data::runewords::RUNEWORDS
                .iter()
                .find(|rw| rw.id == candidate_row)
            {
                return Some((rw.name, "matched via witness-derived saved-ID offset"));
            }
        }
    }
    None
}

/// Parsed account-wide Chronicle section (`page_type = 2`, magic `C0 ED EA C0`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChroniclePage {
    pub magic: [u8; 4],
    pub version: u16,
    /// Declared entry counts per category (`[SetItems, UniqueItems, Runewords]`).
    pub category_counts: [u16; 3],
    /// Reserved 8-byte header block (`+0x0C..+0x14`, all zero in witnessed fixtures).
    pub reserved: [u8; 8],
    /// Flat list of all `sum(category_counts)` 10-byte Chronicle entries.
    pub records: Vec<ChronicleEntry>,
    /// Fixed 64-byte trailing buffer preserved losslessly (`Opaque`; comparing empty vs full
    /// fixtures showed differing stale buffer contents rather than a fixed section marker).
    pub trailing_buffer: Vec<u8>,
}

impl ChroniclePage {
    pub fn try_from_bytes(body: &[u8]) -> Option<Self> {
        if body.len() < CHRONICLE_HEADER_LEN || body[0..4] != CHRONICLE_PAGE_MAGIC {
            return None;
        }
        let magic: [u8; 4] = body[0..4].try_into().ok()?;
        let version = u16::from_le_bytes([body[4], body[5]]);
        let mut category_counts = [0u16; 3];
        let mut total_records = 0usize;
        for (i, slot) in category_counts.iter_mut().enumerate() {
            let off = 6 + i * 2;
            let count = u16::from_le_bytes([body[off], body[off + 1]]);
            *slot = count;
            total_records = total_records.checked_add(count as usize)?;
        }
        let mut reserved = [0u8; 8];
        reserved.copy_from_slice(&body[12..20]);

        let records_bytes = total_records.checked_mul(CHRONICLE_ENTRY_LEN)?;
        let records_end = CHRONICLE_HEADER_LEN.checked_add(records_bytes)?;
        if records_end > body.len() {
            return None;
        }

        let mut records = Vec::with_capacity(total_records);
        for idx in 0..total_records {
            let start = CHRONICLE_HEADER_LEN + idx * CHRONICLE_ENTRY_LEN;
            records.push(ChronicleEntry::from_bytes(
                &body[start..start + CHRONICLE_ENTRY_LEN],
            ));
        }

        let trailing_buffer = body[records_end..].to_vec();
        Some(Self {
            magic,
            version,
            category_counts,
            reserved,
            records,
            trailing_buffer,
        })
    }

    pub fn trailing_bytes_len(&self) -> usize {
        self.trailing_buffer.len()
    }

    /// Resolves every Chronicle record against `d2r-data` tables without hardcoded dictionaries.
    /// Matches are tagged `Hypothesis`; misses and cross-category IDs remain `Opaque` with notes.
    pub fn resolve_clues(&self) -> Vec<ChronicleResolvedClue> {
        let mut clues = Vec::with_capacity(self.records.len());
        let mut cursor = 0usize;
        for (group_idx, &count) in self.category_counts.iter().enumerate() {
            let category = match group_idx {
                0 => ChronicleCategory::SetItems,
                1 => ChronicleCategory::UniqueItems,
                2 => ChronicleCategory::Runewords,
                other => ChronicleCategory::Other(other),
            };
            for entry_index in 0..count as usize {
                let Some(rec) = self.records.get(cursor) else {
                    break;
                };
                cursor += 1;
                let (tier, matched_name, clue_note) = match category {
                    ChronicleCategory::SetItems => {
                        match crate::data::set_items::SET_ITEMS
                            .iter()
                            .find(|s| s.id == rec.item_id)
                        {
                            Some(s) => (
                                StashEpistemicTier::Hypothesis,
                                Some(s.index.to_string()),
                                None,
                            ),
                            None => (
                                StashEpistemicTier::Opaque,
                                None,
                                Some(format!("unmatched set item_id={}", rec.item_id)),
                            ),
                        }
                    }
                    ChronicleCategory::UniqueItems => {
                        match crate::data::unique_items::UNIQUE_ITEMS
                            .iter()
                            .find(|u| u.id == rec.item_id)
                        {
                            Some(u) => (
                                StashEpistemicTier::Hypothesis,
                                Some(u.index.to_string()),
                                None,
                            ),
                            None => {
                                if let Some((rw_name, how)) = runeword_name_for_saved_id(rec.item_id)
                                {
                                    (
                                        StashEpistemicTier::Opaque,
                                        None,
                                        Some(format!(
                                            "cross-category runeword saved-ID match: {rw_name} ({how})"
                                        )),
                                    )
                                } else {
                                    (
                                        StashEpistemicTier::Opaque,
                                        None,
                                        Some(format!("unmatched unique item_id={}", rec.item_id)),
                                    )
                                }
                            }
                        }
                    }
                    ChronicleCategory::Runewords => match runeword_name_for_saved_id(rec.item_id) {
                        Some((rw_name, how)) => (
                            StashEpistemicTier::Hypothesis,
                            Some(rw_name.to_string()),
                            Some(how.to_string()),
                        ),
                        None => (
                            StashEpistemicTier::Opaque,
                            None,
                            Some(format!(
                                "unmatched runeword item_id={} (0x{:08X})",
                                rec.item_id, rec.item_id
                            )),
                        ),
                    },
                    ChronicleCategory::Other(other) => (
                        StashEpistemicTier::Opaque,
                        None,
                        Some(format!("unclassified chronicle group {other}")),
                    ),
                };
                clues.push(ChronicleResolvedClue {
                    category,
                    entry_index,
                    source_id: rec.source_id,
                    timestamp_minutes: rec.timestamp_minutes,
                    item_id: rec.item_id,
                    tier,
                    matched_name,
                    clue_note,
                });
            }
        }
        clues
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(
            CHRONICLE_HEADER_LEN
                + self.records.len() * CHRONICLE_ENTRY_LEN
                + self.trailing_buffer.len(),
        );
        out.extend_from_slice(&self.magic);
        out.extend_from_slice(&self.version.to_le_bytes());
        for count in &self.category_counts {
            out.extend_from_slice(&count.to_le_bytes());
        }
        out.extend_from_slice(&self.reserved);
        for rec in &self.records {
            out.extend_from_slice(&rec.to_bytes());
        }
        out.extend_from_slice(&self.trailing_buffer);
        out
    }
}

/// Parsed or isolated payload body of a shared stash page (bytes after `+0x40`).
#[derive(Debug, Clone)]
pub enum SharedStashPageBody {
    /// A `JM` counted item list page parsed via the canonical item parser,
    /// retaining `raw_body` for guaranteed lossless round-trip and diagnostics.
    Items {
        declared_count: u16,
        items: Vec<Item>,
        raw_body: Vec<u8>,
        consumed_bytes: usize,
        trailing_bytes: Vec<u8>,
        parse_error: Option<String>,
        failure_bit_offset: Option<u64>,
    },
    /// Account-wide Chronicle page (`page_type = 2`, magic `C0 ED EA C0`) parsed semantically
    /// with lossless trailer preservation.
    Chronicle(ChroniclePage),
    /// Non-`JM` or unsupported page preserved losslessly without mutation.
    Opaque { raw_body: Vec<u8>, reason: String },
}

impl SharedStashPageBody {
    pub fn to_bytes(&self) -> Vec<u8> {
        self.lossless_bytes().into_owned()
    }

    fn lossless_bytes(&self) -> Cow<'_, [u8]> {
        match self {
            Self::Items { raw_body, .. } | Self::Opaque { raw_body, .. } => Cow::Borrowed(raw_body),
            Self::Chronicle(chronicle) => Cow::Owned(chronicle.to_bytes()),
        }
    }

    pub fn body_len(&self) -> usize {
        match self {
            Self::Items { raw_body, .. } | Self::Opaque { raw_body, .. } => raw_body.len(),
            Self::Chronicle(chronicle) => {
                CHRONICLE_HEADER_LEN
                    + chronicle.records.len() * CHRONICLE_ENTRY_LEN
                    + chronicle.trailing_bytes_len()
            }
        }
    }
}

/// Attempts cache-free semantic bit reconstruction for a parsed v105 item
/// using `d2r-core`'s opt-in semantic writers (never reading `item.bits`).
pub fn try_reconstruct_item_semantic_bits(item: &Item, huffman: &HuffmanTree) -> Option<Vec<bool>> {
    if item.header.is_compact {
        if let Ok(bits) = item.to_bits_d2r_v3_compact(huffman) {
            return Some(bits);
        }
        if let Ok(bits) = item.to_bits_d2r_v3_compact_quest(huffman) {
            return Some(bits);
        }
        return None;
    }
    if item.header.is_socketed {
        if let Ok(bits) = item.to_bits_d2r_v3_socket_host(huffman) {
            return Some(bits);
        }
        if let Ok(bits) = item.to_bits_d2r_v3_empty_socket_armor(huffman) {
            return Some(bits);
        }
    }
    if let Ok(bits) = item.to_bits_d2r_v3_stored_armor(huffman) {
        return Some(bits);
    }
    if let Ok(bits) = item.to_bits_d2r_v3_stored_weapon(huffman) {
        return Some(bits);
    }
    if let Ok(bits) = item.to_bits_d2r_v3_stored_jewelry(huffman) {
        return Some(bits);
    }
    if let Ok(bits) = item.to_bits_d2r_v3_stored_misc(huffman) {
        return Some(bits);
    }
    if let Ok(bits) = item.to_bits_d2r_v3_armor(huffman) {
        return Some(bits);
    }
    if let Ok(bits) = item.to_bits_d2r_v3_weapon(huffman) {
        return Some(bits);
    }
    if let Ok(bits) = item.to_bits_d2r_v3_jewelry(huffman) {
        return Some(bits);
    }
    if let Ok(bits) = item.to_bits_d2r_v3_accessory(huffman) {
        return Some(bits);
    }
    None
}

/// Single page (tab or special section) in a D2R shared stash file.
#[derive(Debug, Clone)]
pub struct SharedStashPage {
    pub offset: usize,
    pub header: SharedStashHeader,
    pub body: SharedStashPageBody,
}

impl SharedStashPage {
    /// Serializes this page losslessly using its header and body.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.append_lossless(&mut out);
        out
    }

    fn append_lossless(&self, out: &mut Vec<u8>) {
        let body = self.body.lossless_bytes();
        let total_len = (SHARED_STASH_HEADER_LEN + body.len()) as u32;
        self.append_frame(out, total_len, &body);
    }

    fn append_frame(&self, out: &mut Vec<u8>, total_len: u32, body: &[u8]) {
        out.reserve(total_len as usize);
        out.extend_from_slice(&self.header.to_bytes(total_len));
        out.extend_from_slice(body);
    }

    /// Reconstructs the `JM` item section body from typed item fields only
    /// (never reading `item.bits` or `raw_body`), packing bits LSB-first.
    pub fn reconstruct_jm_body_semantic(&self, huffman: &HuffmanTree) -> Result<Vec<u8>, String> {
        let SharedStashPageBody::Items {
            items,
            trailing_bytes,
            parse_error,
            ..
        } = &self.body
        else {
            return Err("Page body is not a JM item list".to_string());
        };
        if let Some(err) = parse_error {
            return Err(format!(
                "Cannot semantically serialize page with parse error: {err}"
            ));
        }
        let item_count = u16::try_from(items.len())
            .map_err(|_| format!("Item count {} exceeds u16::MAX", items.len()))?;

        let mut out = Vec::new();
        out.extend_from_slice(b"JM");
        out.extend_from_slice(&item_count.to_le_bytes());

        let mut cur_byte: u8 = 0;
        let mut bit_in_byte: u8 = 0;
        for (idx, item) in items.iter().enumerate() {
            let bits = try_reconstruct_item_semantic_bits(item, huffman).ok_or_else(|| {
                format!(
                    "Item {idx} ({}) is unsupported for cache-free semantic serialization",
                    item.code.trim()
                )
            })?;
            for bit in bits {
                if bit {
                    cur_byte |= 1u8 << bit_in_byte;
                }
                bit_in_byte += 1;
                if bit_in_byte == 8 {
                    out.push(cur_byte);
                    cur_byte = 0;
                    bit_in_byte = 0;
                }
            }
        }
        if bit_in_byte != 0 {
            out.push(cur_byte);
        }
        out.extend_from_slice(trailing_bytes);
        Ok(out)
    }

    /// Serializes this page semantically without reading `raw_body` or `item.bits`
    /// for `Items` pages, recomputing `page_len` in the 64-byte header.
    pub fn to_bytes_semantic(&self, huffman: &HuffmanTree) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        self.append_semantic(&mut out, huffman)?;
        Ok(out)
    }

    fn append_semantic(&self, out: &mut Vec<u8>, huffman: &HuffmanTree) -> Result<(), String> {
        let body = match &self.body {
            SharedStashPageBody::Items { .. } => {
                Cow::Owned(self.reconstruct_jm_body_semantic(huffman)?)
            }
            SharedStashPageBody::Chronicle(_) | SharedStashPageBody::Opaque { .. } => {
                self.body.lossless_bytes()
            }
        };
        let total_len = u32::try_from(SHARED_STASH_HEADER_LEN + body.len())
            .map_err(|_| "Serialized page length exceeds u32::MAX".to_string())?;
        self.append_frame(out, total_len, &body);
        Ok(())
    }

    /// Reconstructs the `JM` item section body from parsed items' captured bits
    /// to verify bit-level fidelity independently of `raw_body`.
    pub fn reconstruct_jm_body_from_recorded_bits(&self) -> Option<Vec<u8>> {
        let SharedStashPageBody::Items {
            declared_count,
            items,
            trailing_bytes,
            parse_error,
            ..
        } = &self.body
        else {
            return None;
        };
        if parse_error.is_some() || items.len() != *declared_count as usize {
            return None;
        }

        let mut out = Vec::new();
        out.extend_from_slice(b"JM");
        out.extend_from_slice(&declared_count.to_le_bytes());

        let mut cur_byte: u8 = 0;
        let mut bit_in_byte: u8 = 0;
        for item in items {
            for rec in &item.bits {
                if rec.bit {
                    cur_byte |= 1u8 << bit_in_byte;
                }
                bit_in_byte += 1;
                if bit_in_byte == 8 {
                    out.push(cur_byte);
                    cur_byte = 0;
                    bit_in_byte = 0;
                }
            }
        }
        if bit_in_byte != 0 {
            out.push(cur_byte);
        }
        out.extend_from_slice(trailing_bytes);
        Some(out)
    }
}

/// Full D2R Shared Stash (`.d2i`) container.
#[derive(Debug, Clone)]
pub struct SharedStash {
    pub pages: Vec<SharedStashPage>,
}

impl SharedStash {
    /// Parses all pages of a D2R shared stash `.d2i` buffer.
    /// Every page is strictly framed by its 64-byte header `page_len`,
    /// ensuring page-boundary isolation and 100% lossless round-trip.
    pub fn from_bytes(bytes: &[u8], huffman: &HuffmanTree) -> ParsingResult<Self> {
        let mut pages = Vec::new();
        let mut offset = 0usize;

        while offset < bytes.len() {
            let header = SharedStashHeader::from_bytes(&bytes[offset..], offset)?;
            let page_len = header.page_len as usize;
            let page_end = offset.checked_add(page_len).ok_or_else(|| ParsingFailure {
                error: ParsingError::UnexpectedValue {
                    field: "shared_stash.page_len".to_string(),
                    value: page_len.to_string(),
                    reason: "Page length overflowed usize".to_string(),
                },
                context_stack: vec!["SharedStash::from_bytes".to_string()],
                bit_offset: (offset as u64).saturating_mul(8),
                context_relative_offset: 0,
                hint: None,
            })?;

            if page_end > bytes.len() {
                return Err(ParsingFailure {
                    error: ParsingError::UnexpectedValue {
                        field: "shared_stash.page_len".to_string(),
                        value: page_len.to_string(),
                        reason: format!(
                            "Page at offset 0x{offset:X} extends to 0x{page_end:X}, past EOF 0x{:X}",
                            bytes.len()
                        ),
                    },
                    context_stack: vec!["SharedStash::from_bytes".to_string()],
                    bit_offset: (offset as u64).saturating_mul(8),
                    context_relative_offset: 0,
                    hint: Some("Verify that the .d2i file is complete.".to_string()),
                });
            }

            let page_slice = &bytes[offset..page_end];
            let raw_body = page_slice[SHARED_STASH_HEADER_LEN..].to_vec();

            let body = match header.page_type {
                SharedStashPageType::Normal | SharedStashPageType::Advanced => {
                    if raw_body.len() >= 4 && &raw_body[0..2] == b"JM" {
                        match Item::read_counted_list_d2r_v3_diagnostic(
                            page_slice,
                            SHARED_STASH_HEADER_LEN,
                            huffman,
                            header.version,
                        ) {
                            Ok((declared_count, items, end_bit, failure)) => {
                                let consumed_bytes = ((end_bit / 8) as usize)
                                    .saturating_sub(SHARED_STASH_HEADER_LEN);
                                let clamped_consumed = consumed_bytes.min(raw_body.len());
                                let trailing_bytes = if failure.is_none() {
                                    raw_body[clamped_consumed..].to_vec()
                                } else {
                                    Vec::new()
                                };
                                let (parse_error, failure_bit_offset) = match failure {
                                    Some(err) => {
                                        (Some(err.error.to_string()), Some(err.bit_offset))
                                    }
                                    None => (None, None),
                                };
                                SharedStashPageBody::Items {
                                    declared_count,
                                    items,
                                    raw_body,
                                    consumed_bytes: clamped_consumed,
                                    trailing_bytes,
                                    parse_error,
                                    failure_bit_offset,
                                }
                            }
                            Err(err) => SharedStashPageBody::Opaque {
                                raw_body,
                                reason: format!("JM header diagnostic error: {}", err.error),
                            },
                        }
                    } else {
                        SharedStashPageBody::Opaque {
                            raw_body,
                            reason: "Expected JM marker at page body offset +0x40".to_string(),
                        }
                    }
                }
                SharedStashPageType::Special => {
                    if let Some(chronicle) = ChroniclePage::try_from_bytes(&raw_body) {
                        SharedStashPageBody::Chronicle(chronicle)
                    } else {
                        SharedStashPageBody::Opaque {
                            raw_body,
                            reason: "Special non-JM shared stash page (page_type=2) isolated losslessly"
                                .to_string(),
                        }
                    }
                }
                SharedStashPageType::Unknown(raw_kind) => SharedStashPageBody::Opaque {
                    raw_body,
                    reason: format!("Unknown shared stash page_type={raw_kind} isolated losslessly"),
                },
            };

            pages.push(SharedStashPage {
                offset,
                header,
                body,
            });
            offset = page_end;
        }

        Ok(Self { pages })
    }

    /// Serializes all pages back to a `.d2i` byte buffer.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for page in &self.pages {
            page.append_lossless(&mut out);
        }
        out
    }

    /// Serializes all pages using cache-free semantic reconstruction for `Items` pages
    /// and typed serialization for `Chronicle` pages, preserving `Opaque` pages losslessly.
    pub fn to_bytes_semantic(&self, huffman: &HuffmanTree) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        for (idx, page) in self.pages.iter().enumerate() {
            page.append_semantic(&mut out, huffman)
                .map_err(|err| format!("Page {idx}: {err}"))?;
        }
        Ok(out)
    }

    /// Computes byte-level epistemic confidence totals across all pages.
    /// Invariant: `verified_bytes + hypothesis_bytes + opaque_bytes == total_bytes`.
    pub fn epistemic_byte_summary(&self) -> StashEpistemicSummary {
        let mut verified_bytes = 0usize;
        let mut hypothesis_bytes = 0usize;
        let mut opaque_bytes = 0usize;

        for page in &self.pages {
            verified_bytes += SHARED_STASH_HEADER_LEN;
            match &page.body {
                SharedStashPageBody::Items {
                    raw_body,
                    parse_error,
                    ..
                } => {
                    if parse_error.is_none() {
                        verified_bytes += raw_body.len();
                    } else {
                        opaque_bytes += raw_body.len();
                    }
                }
                SharedStashPageBody::Chronicle(chronicle) => {
                    verified_bytes += CHRONICLE_HEADER_LEN;
                    hypothesis_bytes += chronicle.records.len() * CHRONICLE_ENTRY_LEN;
                    opaque_bytes += chronicle.trailing_buffer.len();
                }
                SharedStashPageBody::Opaque { raw_body, .. } => {
                    opaque_bytes += raw_body.len();
                }
            }
        }

        StashEpistemicSummary {
            total_bytes: verified_bytes + hypothesis_bytes + opaque_bytes,
            verified_bytes,
            hypothesis_bytes,
            opaque_bytes,
        }
    }

    /// Returns the total gold summed across all shared stash pages.
    pub fn total_gold(&self) -> u64 {
        self.pages.iter().map(|p| p.header.gold as u64).sum()
    }

    /// Returns read-only items for a `JM` item page, or `None` for non-item pages.
    pub fn tab_items(&self, page_index: usize) -> Option<&[Item]> {
        match &self.pages.get(page_index)?.body {
            SharedStashPageBody::Items { items, .. } => Some(items.as_slice()),
            _ => None,
        }
    }

    /// Returns the account-wide Chronicle page if present.
    pub fn chronicle(&self) -> Option<&ChroniclePage> {
        self.pages.iter().find_map(|p| match &p.body {
            SharedStashPageBody::Chronicle(c) => Some(c),
            _ => None,
        })
    }

    /// Updates gold on a `Normal` shared stash page and returns the previous value.
    pub fn set_tab_gold(&mut self, page_index: usize, gold: u32) -> Result<u32, String> {
        let page = self
            .pages
            .get_mut(page_index)
            .ok_or_else(|| format!("Page index {page_index} out of bounds"))?;
        if page.header.page_type != SharedStashPageType::Normal {
            return Err(format!(
                "Cannot set gold on non-Normal page {page_index} ({:?})",
                page.header.page_type
            ));
        }
        let prev = page.header.gold;
        page.header.gold = gold;
        Ok(prev)
    }

    /// Returns the 10x10 occupancy grid for a `Normal` shared stash tab,
    /// deriving each item's footprint from `d2r-data` `ItemTemplate`.
    pub fn tab_occupancy_grid(
        &self,
        page_index: usize,
    ) -> Result<[[bool; SHARED_STASH_GRID_WIDTH as usize]; SHARED_STASH_GRID_HEIGHT as usize], String>
    {
        let page = self
            .pages
            .get(page_index)
            .ok_or_else(|| format!("Page index {page_index} out of bounds"))?;
        if page.header.page_type != SharedStashPageType::Normal {
            return Err(format!(
                "Page {page_index} must be Normal for grid occupancy, found {:?}",
                page.header.page_type
            ));
        }
        let SharedStashPageBody::Items {
            items, parse_error, ..
        } = &page.body
        else {
            return Err(format!("Page {page_index} is not an Items page"));
        };
        if let Some(err) = parse_error {
            return Err(format!(
                "Page {page_index} has an unresolved parse error: {err}"
            ));
        }

        let mut grid = [[false; SHARED_STASH_GRID_WIDTH as usize]; SHARED_STASH_GRID_HEIGHT as usize];
        for item in items {
            let (w, h) = item_footprint(&item.code);
            let start_x = item.header.x as usize;
            let start_y = item.header.y as usize;
            for dy in 0..h as usize {
                let gy = start_y.saturating_add(dy);
                if gy >= SHARED_STASH_GRID_HEIGHT as usize {
                    continue;
                }
                for dx in 0..w as usize {
                    let gx = start_x.saturating_add(dx);
                    if gx >= SHARED_STASH_GRID_WIDTH as usize {
                        continue;
                    }
                    grid[gy][gx] = true;
                }
            }
        }
        Ok(grid)
    }

    /// Validates that a `width x height` footprint fits inside the 10x10 grid at `(x, y)`
    /// without colliding with existing items on a `Normal` shared stash tab.
    pub fn validate_placement(
        &self,
        page_index: usize,
        x: u8,
        y: u8,
        width: u8,
        height: u8,
    ) -> Result<(), String> {
        if width < 1 || height < 1 {
            return Err(format!(
                "Invalid item footprint {width}x{height}; dimensions must be at least 1x1"
            ));
        }
        if x.saturating_add(width) > SHARED_STASH_GRID_WIDTH
            || y.saturating_add(height) > SHARED_STASH_GRID_HEIGHT
        {
            return Err(format!(
                "Placement ({x}, {y}) with footprint {width}x{height} exceeds {SHARED_STASH_GRID_WIDTH}x{SHARED_STASH_GRID_HEIGHT} grid bounds on page {page_index}"
            ));
        }
        let grid = self.tab_occupancy_grid(page_index)?;
        for dy in 0..height as usize {
            for dx in 0..width as usize {
                let gx = x as usize + dx;
                let gy = y as usize + dy;
                if grid[gy][gx] {
                    return Err(format!(
                        "Placement collision on page {page_index} at occupied cell ({gx}, {gy})"
                    ));
                }
            }
        }
        Ok(())
    }

    /// Scans a `Normal` shared stash tab row-major and returns the first free `(x, y)` slot
    /// that fits a `width x height` item, or `Ok(None)` if the tab is full for that footprint.
    pub fn find_free_slot(
        &self,
        page_index: usize,
        width: u8,
        height: u8,
    ) -> Result<Option<(u8, u8)>, String> {
        if width < 1
            || height < 1
            || width > SHARED_STASH_GRID_WIDTH
            || height > SHARED_STASH_GRID_HEIGHT
        {
            return Ok(None);
        }
        let grid = self.tab_occupancy_grid(page_index)?;
        let max_y = SHARED_STASH_GRID_HEIGHT - height;
        let max_x = SHARED_STASH_GRID_WIDTH - width;
        for y in 0..=max_y {
            for x in 0..=max_x {
                let mut fits = true;
                'check: for dy in 0..height as usize {
                    for dx in 0..width as usize {
                        if grid[y as usize + dy][x as usize + dx] {
                            fits = false;
                            break 'check;
                        }
                    }
                }
                if fits {
                    return Ok(Some((x, y)));
                }
            }
        }
        Ok(None)
    }

    /// Removes and returns an item from a `Normal` shared stash tab, updating `declared_count`.
    pub fn remove_item(&mut self, page_index: usize, item_index: usize) -> Result<Item, String> {
        let page = self
            .pages
            .get_mut(page_index)
            .ok_or_else(|| format!("Page index {page_index} out of bounds"))?;
        if page.header.page_type != SharedStashPageType::Normal {
            return Err(format!(
                "Cannot remove item from non-Normal page {page_index} ({:?})",
                page.header.page_type
            ));
        }
        let SharedStashPageBody::Items {
            declared_count,
            items,
            parse_error,
            ..
        } = &mut page.body
        else {
            return Err(format!("Page {page_index} is not an Items page"));
        };
        if let Some(err) = parse_error {
            return Err(format!(
                "Page {page_index} has an unresolved parse error: {err}"
            ));
        }
        if item_index >= items.len() {
            return Err(format!(
                "Item index {item_index} out of bounds for page {page_index} (len {})",
                items.len()
            ));
        }
        let removed = items.remove(item_index);
        *declared_count = items.len() as u16;
        Ok(removed)
    }

    /// Inserts an item into a `Normal` shared stash tab after validating bounds and collisions,
    /// normalizing stash placement fields (`location=0`, `mode=0`, `page=4`, `stored_in=5`).
    pub fn insert_item(
        &mut self,
        page_index: usize,
        mut item: Item,
        pos: Option<(u8, u8)>,
    ) -> Result<(u8, u8), String> {
        let (w, h) = item_footprint(&item.code);
        let target = match pos {
            Some((x, y)) => {
                self.validate_placement(page_index, x, y, w, h)?;
                (x, y)
            }
            None => self.find_free_slot(page_index, w, h)?.ok_or_else(|| {
                format!(
                    "No free {w}x{h} slot available on page {page_index} for '{}'",
                    item.code.trim()
                )
            })?,
        };

        let (x, y) = target;
        item.header.x = x;
        item.header.y = y;
        item.header.location = 0;
        item.header.mode = 0;
        item.header.page = 4;
        item.body.x = x;
        item.body.y = y;
        item.body.location = 0;
        item.body.mode = 0;
        item.body.page = 4;
        if let Some(aux) = item.body.d2r_v3_auxiliary.as_mut() {
            aux.stored_in = Some(5);
        }

        match &mut self.pages[page_index].body {
            SharedStashPageBody::Items {
                declared_count,
                items,
                ..
            } => {
                items.push(item);
                *declared_count = items.len() as u16;
            }
            _ => unreachable!(),
        }

        Ok(target)
    }

    /// Atomically moves an item between two `Normal` shared stash tabs after validating
    /// destination bounds and collisions, updating `declared_count` on both pages.
    pub fn move_item_between_tabs(
        &mut self,
        from_page: usize,
        item_index: usize,
        to_page: usize,
        new_pos: Option<(u8, u8)>,
    ) -> Result<String, String> {
        if from_page == to_page {
            return Err("Source and destination tabs must differ".to_string());
        }
        for (label, idx) in [("source", from_page), ("destination", to_page)] {
            let page = self
                .pages
                .get(idx)
                .ok_or_else(|| format!("{label} page index {idx} out of bounds"))?;
            if page.header.page_type != SharedStashPageType::Normal {
                return Err(format!(
                    "{label} page {idx} must be Normal, found {:?}",
                    page.header.page_type
                ));
            }
            match &page.body {
                SharedStashPageBody::Items { parse_error: None, .. } => {}
                SharedStashPageBody::Items {
                    parse_error: Some(err),
                    ..
                } => {
                    return Err(format!(
                        "{label} page {idx} has an unresolved parse error: {err}"
                    ));
                }
                _ => return Err(format!("{label} page {idx} is not an Items page")),
            }
        }

        let (w, h, tx, ty) = match &self.pages[from_page].body {
            SharedStashPageBody::Items { items, .. } => {
                let item = items.get(item_index).ok_or_else(|| {
                    format!(
                        "Item index {item_index} out of bounds for page {from_page} (len {})",
                        items.len()
                    )
                })?;
                let (w, h) = item_footprint(&item.code);
                let (tx, ty) = new_pos.unwrap_or((item.header.x, item.header.y));
                (w, h, tx, ty)
            }
            _ => unreachable!(),
        };

        // Validate destination slot before mutating either tab so moves remain atomic.
        self.validate_placement(to_page, tx, ty, w, h)?;

        let moved = self.remove_item(from_page, item_index)?;
        let code = moved.code.trim().to_string();
        self.insert_item(to_page, moved, Some((tx, ty)))?;
        Ok(code)
    }

    /// Updates `advanced_stash_quantity` for an item code in the `Advanced` (`page_type=1`) tab,
    /// returning the previous stack quantity.
    pub fn set_advanced_stack_quantity(&mut self, code: &str, new_qty: u8) -> Result<u8, String> {
        let target = code.trim();
        let adv_page = self
            .pages
            .iter_mut()
            .find(|p| p.header.page_type == SharedStashPageType::Advanced)
            .ok_or_else(|| "Shared stash has no Advanced tab".to_string())?;
        let SharedStashPageBody::Items {
            items, parse_error, ..
        } = &mut adv_page.body
        else {
            return Err("Advanced tab does not contain an Items body".to_string());
        };
        if let Some(err) = parse_error {
            return Err(format!("Advanced tab has an unresolved parse error: {err}"));
        }
        let item = items
            .iter_mut()
            .find(|it| it.code.trim() == target)
            .ok_or_else(|| format!("Item code '{target}' not found in Advanced tab"))?;
        let aux = item
            .body
            .d2r_v3_auxiliary
            .as_mut()
            .ok_or_else(|| format!("Item '{target}' lacks D2R v3 auxiliary metadata"))?;
        let prev = aux
            .advanced_stash_quantity
            .ok_or_else(|| format!("Item '{target}' has no advanced_stash_quantity field"))?;
        aux.advanced_stash_quantity = Some(new_qty);
        Ok(prev)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_synthetic_empty_page(version: u32, gold: u32, page_type: u32) -> Vec<u8> {
        let body = [b'J', b'M', 0x00, 0x00];
        let header = SharedStashHeader {
            magic: SHARED_STASH_PAGE_MAGIC,
            format_flag: 2,
            version,
            gold,
            page_len: (SHARED_STASH_HEADER_LEN + body.len()) as u32,
            page_type: SharedStashPageType::from(page_type),
            reserved: [0u8; 40],
        };
        let mut out = Vec::with_capacity(SHARED_STASH_HEADER_LEN + body.len());
        out.extend_from_slice(&header.to_bytes((SHARED_STASH_HEADER_LEN + body.len()) as u32));
        out.extend_from_slice(&body);
        out
    }

    #[test]
    fn synthetic_multi_page_and_chronicle_roundtrip_is_lossless() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&build_synthetic_empty_page(105, 123_456, 0));
        bytes.extend_from_slice(&build_synthetic_empty_page(105, 0, 1));

        let chronicle = ChroniclePage {
            magic: CHRONICLE_PAGE_MAGIC,
            version: 1,
            category_counts: [1, 1, 0],
            reserved: [0u8; 8],
            records: vec![
                ChronicleEntry {
                    item_id: 16,
                    source_id: 3054,
                    timestamp_minutes: 29_527_211,
                },
                ChronicleEntry {
                    item_id: 0x6AE1,
                    source_id: 0,
                    timestamp_minutes: 29_527_990,
                },
            ],
            trailing_buffer: vec![0u8; CHRONICLE_TRAILING_BUFFER_LEN],
        };
        let chronicle_body = chronicle.to_bytes();
        let h2 = SharedStashHeader {
            magic: SHARED_STASH_PAGE_MAGIC,
            format_flag: 2,
            version: 105,
            gold: 0,
            page_len: (SHARED_STASH_HEADER_LEN + chronicle_body.len()) as u32,
            page_type: SharedStashPageType::Special,
            reserved: [0u8; 40],
        };
        bytes.extend_from_slice(&h2.to_bytes((SHARED_STASH_HEADER_LEN + chronicle_body.len()) as u32));
        bytes.extend_from_slice(&chronicle_body);

        let huffman = HuffmanTree::new();
        let stash = SharedStash::from_bytes(&bytes, &huffman).expect("synthetic stash must parse");
        assert_eq!(stash.pages.len(), 3);
        assert_eq!(stash.pages[0].header.gold, 123_456);
        assert_eq!(stash.pages[0].header.page_type, SharedStashPageType::Normal);
        assert_eq!(stash.pages[1].header.page_type, SharedStashPageType::Advanced);
        assert_eq!(stash.pages[2].header.page_type, SharedStashPageType::Special);
        match &stash.pages[2].body {
            SharedStashPageBody::Chronicle(parsed) => assert_eq!(parsed, &chronicle),
            other => panic!("expected parsed Chronicle page, got {other:?}"),
        }
        assert_eq!(stash.to_bytes(), bytes, "roundtrip must be 0-diff");
    }

    #[test]
    fn modern_shared_stash_fixture_full_parse_and_roundtrip_is_zero_diff() {
        let fixture_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/savegames/gameplay/shared_stash/ModernSharedStashSoftCoreV2.d2i");
        let bytes = std::fs::read(&fixture_path).expect("ModernSharedStashSoftCoreV2.d2i must exist");
        let huffman = HuffmanTree::new();
        let stash = SharedStash::from_bytes(&bytes, &huffman).expect("fixture must frame cleanly");

        assert_eq!(stash.pages.len(), 7);
        assert_eq!(stash.pages[0].header.gold, 2_389_433);
        assert_eq!(stash.pages[0].header.version, 105);

        let expected_counts = [22u16, 17, 9, 16, 10, 61];
        for (idx, &expected) in expected_counts.iter().enumerate() {
            match &stash.pages[idx].body {
                SharedStashPageBody::Items {
                    declared_count,
                    items,
                    raw_body,
                    consumed_bytes,
                    trailing_bytes,
                    parse_error,
                    ..
                } => {
                    assert_eq!(*declared_count, expected, "page {idx} declared_count");
                    assert_eq!(items.len(), expected as usize, "page {idx} parsed items");
                    assert_eq!(*consumed_bytes, raw_body.len(), "page {idx} exact consumption");
                    assert!(trailing_bytes.is_empty(), "page {idx} no trailing bytes");
                    assert!(parse_error.is_none(), "page {idx} zero parse errors");
                    assert!(
                        items.iter().all(|it| !it.is_opaque()),
                        "page {idx} zero opaque items"
                    );
                    for (item_idx, it) in items.iter().enumerate() {
                        let rebuilt = try_reconstruct_item_semantic_bits(it, &huffman)
                            .unwrap_or_else(|| {
                                panic!(
                                    "page {idx} item {item_idx} ({}) must support cache-free semantic reconstruction",
                                    it.code.trim()
                                )
                            });
                        let orig: Vec<bool> = it.bits.iter().map(|b| b.bit).collect();
                        assert_eq!(
                            rebuilt,
                            orig,
                            "page {idx} item {item_idx} ({}) cache-free semantic bit diff",
                            it.code.trim()
                        );
                    }
                }
                other => panic!("expected Items on page {idx}, got {other:?}"),
            }
        }

        match &stash.pages[6].body {
            SharedStashPageBody::Chronicle(chronicle) => {
                assert_eq!(chronicle.version, 1);
                assert_eq!(chronicle.category_counts, [48, 62, 11]);
                assert_eq!(chronicle.reserved, [0u8; 8]);
                assert_eq!(chronicle.records.len(), 121);
                assert_eq!(chronicle.trailing_bytes_len(), 64);
            }
            other => panic!("expected Chronicle on page 6, got {other:?}"),
        }

        assert_eq!(stash.to_bytes(), bytes, "container roundtrip must be 0-diff");
    }

    #[test]
    fn modern_shared_stash_zero_cache_full_file_semantic_roundtrip_is_zero_diff() {
        let fixture_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/savegames/gameplay/shared_stash/ModernSharedStashSoftCoreV2.d2i");
        let bytes = std::fs::read(&fixture_path).expect("ModernSharedStashSoftCoreV2.d2i must exist");
        let huffman = HuffmanTree::new();
        let mut stash =
            SharedStash::from_bytes(&bytes, &huffman).expect("fixture must parse cleanly");

        // Clear all cached raw bytes and per-item recorded bits to prove zero-cache reconstruction.
        for page in &mut stash.pages {
            if let SharedStashPageBody::Items {
                raw_body, items, ..
            } = &mut page.body
            {
                raw_body.clear();
                for item in items {
                    item.bits.clear();
                }
            }
        }

        let rebuilt = stash
            .to_bytes_semantic(&huffman)
            .expect("full-file cache-free semantic serialization must succeed");
        assert_eq!(
            rebuilt, bytes,
            "zero-cache full-file semantic roundtrip must be 0-diff against original 4,737 bytes"
        );
    }

    #[test]
    fn modern_shared_stash_edit_symmetry_gold_move_and_stack_qty() {
        let fixture_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/savegames/gameplay/shared_stash/ModernSharedStashSoftCoreV2.d2i");
        let bytes = std::fs::read(&fixture_path).expect("ModernSharedStashSoftCoreV2.d2i must exist");
        let huffman = HuffmanTree::new();
        let mut stash =
            SharedStash::from_bytes(&bytes, &huffman).expect("fixture must parse cleanly");

        // 1. Mutate P1 gold: 2_389_433 -> 1_000_000.
        assert_eq!(stash.pages[0].header.gold, 2_389_433);
        stash.pages[0].header.gold = 1_000_000;

        // 2. Move last item from P1 to P2, updating declared counts.
        let moved_item = match &mut stash.pages[0].body {
            SharedStashPageBody::Items {
                declared_count,
                items,
                ..
            } => {
                assert_eq!(*declared_count, 22);
                let item = items.pop().expect("P1 must have items");
                *declared_count = items.len() as u16;
                item
            }
            other => panic!("expected Items on P1, got {other:?}"),
        };
        let moved_code = moved_item.code.trim().to_string();
        match &mut stash.pages[1].body {
            SharedStashPageBody::Items {
                declared_count,
                items,
                ..
            } => {
                assert_eq!(*declared_count, 17);
                items.push(moved_item);
                *declared_count = items.len() as u16;
            }
            other => panic!("expected Items on P2, got {other:?}"),
        }

        // 3. Mutate advanced stash stack quantities on P6: gcr 37 -> 50, pk1 1 -> 3.
        match &mut stash.pages[5].body {
            SharedStashPageBody::Items { items, .. } => {
                let gcr = items
                    .iter_mut()
                    .find(|it| it.code.trim() == "gcr")
                    .expect("P6 must contain gcr");
                let gcr_aux = gcr.body.d2r_v3_auxiliary.as_mut().expect("gcr auxiliary");
                assert_eq!(gcr_aux.advanced_stash_quantity, Some(37));
                gcr_aux.advanced_stash_quantity = Some(50);

                let pk1 = items
                    .iter_mut()
                    .find(|it| it.code.trim() == "pk1")
                    .expect("P6 must contain pk1");
                let pk1_aux = pk1.body.d2r_v3_auxiliary.as_mut().expect("pk1 auxiliary");
                assert_eq!(pk1_aux.advanced_stash_quantity, Some(1));
                pk1_aux.advanced_stash_quantity = Some(3);
            }
            other => panic!("expected Items on P6, got {other:?}"),
        }

        let mutated_bytes = stash
            .to_bytes_semantic(&huffman)
            .expect("mutated stash must serialize semantically");
        let reparsed =
            SharedStash::from_bytes(&mutated_bytes, &huffman).expect("mutated stash must reparse");

        assert_eq!(reparsed.pages.len(), 7);
        assert_eq!(reparsed.pages[0].header.gold, 1_000_000);

        match &reparsed.pages[0].body {
            SharedStashPageBody::Items {
                declared_count,
                items,
                raw_body,
                parse_error,
                ..
            } => {
                assert_eq!(*declared_count, 21);
                assert_eq!(items.len(), 21);
                assert!(parse_error.is_none());
                assert_eq!(
                    reparsed.pages[0].header.page_len as usize,
                    SHARED_STASH_HEADER_LEN + raw_body.len()
                );
            }
            other => panic!("expected Items on reparsed P1, got {other:?}"),
        }

        match &reparsed.pages[1].body {
            SharedStashPageBody::Items {
                declared_count,
                items,
                raw_body,
                parse_error,
                ..
            } => {
                assert_eq!(*declared_count, 18);
                assert_eq!(items.len(), 18);
                assert!(parse_error.is_none());
                assert_eq!(items.last().expect("P2 last item").code.trim(), moved_code);
                assert_eq!(
                    reparsed.pages[1].header.page_len as usize,
                    SHARED_STASH_HEADER_LEN + raw_body.len()
                );
            }
            other => panic!("expected Items on reparsed P2, got {other:?}"),
        }

        match &reparsed.pages[5].body {
            SharedStashPageBody::Items {
                items,
                parse_error,
                ..
            } => {
                assert!(parse_error.is_none());
                let gcr_qty = items
                    .iter()
                    .find(|it| it.code.trim() == "gcr")
                    .and_then(|it| it.body.d2r_v3_auxiliary.as_ref())
                    .and_then(|a| a.advanced_stash_quantity);
                let pk1_qty = items
                    .iter()
                    .find(|it| it.code.trim() == "pk1")
                    .and_then(|it| it.body.d2r_v3_auxiliary.as_ref())
                    .and_then(|a| a.advanced_stash_quantity);
                assert_eq!(gcr_qty, Some(50));
                assert_eq!(pk1_qty, Some(3));
            }
            other => panic!("expected Items on reparsed P6, got {other:?}"),
        }

        match &reparsed.pages[6].body {
            SharedStashPageBody::Chronicle(chronicle) => {
                assert_eq!(chronicle.records.len(), 121);
                assert_eq!(chronicle.trailing_bytes_len(), 64);
            }
            other => panic!("expected Chronicle on reparsed P7, got {other:?}"),
        }

        let reserialized = reparsed
            .to_bytes_semantic(&huffman)
            .expect("reparsed mutated stash must reserialize idempotently");
        assert_eq!(
            reserialized, mutated_bytes,
            "semantic re-serialization of mutated stash must be idempotent 0-diff"
        );
    }

    #[test]
    fn modern_shared_stash_chronicle_20b_header_and_epistemic_clues() {
        let fixture_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/savegames/gameplay/shared_stash/ModernSharedStashSoftCoreV2.d2i");
        let bytes = std::fs::read(&fixture_path).expect("ModernSharedStashSoftCoreV2.d2i must exist");
        let huffman = HuffmanTree::new();
        let stash = SharedStash::from_bytes(&bytes, &huffman).expect("fixture must parse cleanly");

        let chronicle = match &stash.pages[6].body {
            SharedStashPageBody::Chronicle(c) => c,
            other => panic!("expected Chronicle on P7, got {other:?}"),
        };
        assert_eq!(chronicle.category_counts, [48, 62, 11]);
        assert_eq!(chronicle.reserved, [0u8; 8]);
        assert_eq!(chronicle.trailing_buffer.len(), CHRONICLE_TRAILING_BUFFER_LEN);

        let summary = stash.epistemic_byte_summary();
        assert_eq!(summary.total_bytes, bytes.len());
        assert_eq!(summary.verified_bytes, 3463);
        assert_eq!(summary.hypothesis_bytes, 1210);
        assert_eq!(summary.opaque_bytes, 64);

        let clues = chronicle.resolve_clues();
        assert_eq!(clues.len(), 121);
        let g0_matched = clues
            .iter()
            .filter(|c| {
                c.category == ChronicleCategory::SetItems
                    && c.tier == StashEpistemicTier::Hypothesis
            })
            .count();
        let g1_matched = clues
            .iter()
            .filter(|c| {
                c.category == ChronicleCategory::UniqueItems
                    && c.tier == StashEpistemicTier::Hypothesis
            })
            .count();
        let g2_matched = clues
            .iter()
            .filter(|c| {
                c.category == ChronicleCategory::Runewords
                    && c.tier == StashEpistemicTier::Hypothesis
            })
            .count();
        let g2_src_zero = clues
            .iter()
            .filter(|c| c.category == ChronicleCategory::Runewords && c.source_id == 0)
            .count();
        assert_eq!(g0_matched, 48, "all 48 group-0 IDs match SET_ITEMS");
        assert_eq!(g1_matched, 62, "all 62 group-1 IDs match UNIQUE_ITEMS");
        assert_eq!(g2_matched, 10, "10/11 group-2 IDs match RUNEWORDS via witnesses");
        assert_eq!(g2_src_zero, 11, "all 11 runeword entries have source_id == 0");

        let unmatched_dlc_rw = clues
            .iter()
            .find(|c| c.category == ChronicleCategory::Runewords && c.item_id == 27974)
            .expect("G2[10] id=27974 must be surfaced");
        assert_eq!(unmatched_dlc_rw.tier, StashEpistemicTier::Opaque);

        assert_eq!(
            stash.to_bytes_semantic(&huffman).expect("semantic rebuild"),
            bytes,
            "full-file semantic roundtrip must remain 0-diff"
        );
    }

    #[test]
    fn modern_shared_stash_empty_fixture_full_parse_and_zero_cache_roundtrip() {
        let fixture_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "tests/fixtures/savegames/gameplay/shared_stash/ModernSharedStashSoftCoreV2_empty.d2i",
        );
        let bytes =
            std::fs::read(&fixture_path).expect("ModernSharedStashSoftCoreV2_empty.d2i must exist");
        assert_eq!(bytes.len(), 556);
        let huffman = HuffmanTree::new();
        let stash =
            SharedStash::from_bytes(&bytes, &huffman).expect("empty fixture must parse cleanly");

        assert_eq!(stash.pages.len(), 7);
        for idx in 0..6 {
            assert_eq!(stash.pages[idx].header.page_len, 68);
            match &stash.pages[idx].body {
                SharedStashPageBody::Items {
                    declared_count,
                    items,
                    parse_error,
                    ..
                } => {
                    assert_eq!(*declared_count, 0);
                    assert!(items.is_empty());
                    assert!(parse_error.is_none());
                }
                other => panic!("expected empty Items page at {idx}, got {other:?}"),
            }
        }
        assert_eq!(stash.pages[5].header.page_type, SharedStashPageType::Advanced);

        match &stash.pages[6].body {
            SharedStashPageBody::Chronicle(chronicle) => {
                assert_eq!(chronicle.version, 1);
                assert_eq!(chronicle.category_counts, [0, 0, 0]);
                assert_eq!(chronicle.reserved, [0u8; 8]);
                assert!(chronicle.records.is_empty());
                assert_eq!(chronicle.trailing_buffer.len(), CHRONICLE_TRAILING_BUFFER_LEN);
            }
            other => panic!("expected empty Chronicle page on P7, got {other:?}"),
        }

        let summary = stash.epistemic_byte_summary();
        assert_eq!(summary.total_bytes, 556);
        assert_eq!(summary.verified_bytes, 492);
        assert_eq!(summary.hypothesis_bytes, 0);
        assert_eq!(summary.opaque_bytes, 64);

        assert_eq!(stash.to_bytes(), bytes, "container roundtrip must be 0-diff");
        assert_eq!(
            stash.to_bytes_semantic(&huffman).expect("semantic rebuild"),
            bytes,
            "zero-cache semantic roundtrip must be 0-diff"
        );
    }

    #[test]
    fn shared_stash_domain_mutation_api_roundtrip_and_rejection_guards() {
        let fixture_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/savegames/gameplay/shared_stash/ModernSharedStashSoftCoreV2.d2i");
        let bytes = std::fs::read(&fixture_path).expect("ModernSharedStashSoftCoreV2.d2i must exist");
        let huffman = HuffmanTree::new();
        let mut stash =
            SharedStash::from_bytes(&bytes, &huffman).expect("fixture must parse cleanly");

        // Rejection guards.
        assert!(stash.set_tab_gold(5, 100).is_err(), "Advanced tab rejects gold");
        assert!(stash.set_tab_gold(6, 100).is_err(), "Chronicle tab rejects gold");
        assert!(
            stash.move_item_between_tabs(0, 0, 0, None).is_err(),
            "same-tab move rejected"
        );
        assert!(
            stash.move_item_between_tabs(0, 0, 5, None).is_err(),
            "move into Advanced tab rejected"
        );
        assert!(
            stash.move_item_between_tabs(0, 999, 1, None).is_err(),
            "out-of-bounds item index rejected"
        );
        assert!(
            stash.set_advanced_stack_quantity("zzz", 5).is_err(),
            "unknown code rejected"
        );

        // Valid domain mutations.
        assert_eq!(stash.total_gold(), 2_389_433);
        let old_gold = stash.set_tab_gold(0, 777_000).expect("set P1 gold");
        assert_eq!(old_gold, 2_389_433);
        assert_eq!(stash.total_gold(), 777_000);

        let src_item = &stash.tab_items(0).unwrap()[0];
        let (sw, sh) = item_footprint(&src_item.code);
        let dest_slot = stash
            .find_free_slot(2, sw, sh)
            .expect("scan P3 free slot")
            .expect("P3 must have a free slot");
        let moved_code = stash
            .move_item_between_tabs(0, 0, 2, Some(dest_slot))
            .expect("move P1[0] to free slot on P3");
        let old_gcr = stash
            .set_advanced_stack_quantity("gcr", 42)
            .expect("update gcr qty");
        assert_eq!(old_gcr, 37);
        let old_pk1 = stash
            .set_advanced_stack_quantity("pk1", 4)
            .expect("update pk1 qty");
        assert_eq!(old_pk1, 1);

        let serialized = stash
            .to_bytes_semantic(&huffman)
            .expect("mutated stash must serialize semantically");
        let reparsed =
            SharedStash::from_bytes(&serialized, &huffman).expect("mutated stash must reparse");

        assert_eq!(reparsed.total_gold(), 777_000);
        assert_eq!(reparsed.tab_items(0).unwrap().len(), 21);
        let p3_items = reparsed.tab_items(2).unwrap();
        assert_eq!(p3_items.len(), 10);
        let moved = p3_items.last().unwrap();
        assert_eq!(moved.code.trim(), moved_code);
        assert_eq!((moved.header.x, moved.header.y), dest_slot);
        assert_eq!(reparsed.chronicle().unwrap().records.len(), 121);

        assert_eq!(
            reparsed
                .to_bytes_semantic(&huffman)
                .expect("idempotent reserialize"),
            serialized
        );
    }

    #[test]
    fn empty_shared_stash_mutation_api_gold_and_cross_tab_symmetry() {
        let empty_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "tests/fixtures/savegames/gameplay/shared_stash/ModernSharedStashSoftCoreV2_empty.d2i",
        );
        let full_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/savegames/gameplay/shared_stash/ModernSharedStashSoftCoreV2.d2i");
        let huffman = HuffmanTree::new();
        let mut empty_stash = SharedStash::from_bytes(&std::fs::read(&empty_path).unwrap(), &huffman)
            .expect("empty stash must parse");
        let full_stash = SharedStash::from_bytes(&std::fs::read(&full_path).unwrap(), &huffman)
            .expect("full stash must parse");

        // Seed P1 of the empty stash with one real v105 item, then move it to P2 via API.
        let sample_item = full_stash.tab_items(0).unwrap()[0].clone();
        let sample_code = sample_item.code.trim().to_string();
        if let SharedStashPageBody::Items {
            declared_count,
            items,
            ..
        } = &mut empty_stash.pages[0].body
        {
            items.push(sample_item);
            *declared_count = 1;
        }
        empty_stash.set_tab_gold(0, 50_000).expect("set gold on P1");
        let moved_code = empty_stash
            .move_item_between_tabs(0, 0, 1, Some((0, 0)))
            .expect("move item P1 -> P2");
        assert_eq!(moved_code, sample_code);

        let serialized = empty_stash
            .to_bytes_semantic(&huffman)
            .expect("mutated empty stash must serialize");
        let reparsed = SharedStash::from_bytes(&serialized, &huffman)
            .expect("mutated empty stash must reparse");

        assert_eq!(reparsed.total_gold(), 50_000);
        assert_eq!(reparsed.tab_items(0).unwrap().len(), 0);
        assert_eq!(reparsed.tab_items(1).unwrap().len(), 1);
        assert_eq!(reparsed.tab_items(1).unwrap()[0].code.trim(), sample_code);
        assert_eq!(reparsed.chronicle().unwrap().trailing_bytes_len(), 64);
        assert_eq!(
            reparsed.to_bytes_semantic(&huffman).unwrap(),
            serialized,
            "idempotent semantic re-serialization must be 0-diff"
        );
    }

    #[test]
    fn insert_remove_and_grid_collision_guards() {
        let fixture_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/savegames/gameplay/shared_stash/ModernSharedStashSoftCoreV2.d2i");
        let bytes = std::fs::read(&fixture_path).expect("ModernSharedStashSoftCoreV2.d2i must exist");
        let huffman = HuffmanTree::new();
        let mut stash =
            SharedStash::from_bytes(&bytes, &huffman).expect("fixture must parse cleanly");

        let initial_p0 = stash.tab_items(0).unwrap().len();
        let initial_p1 = stash.tab_items(1).unwrap().len();

        // Capture an occupied coordinate on P2 to verify collision rejection.
        let occupied = {
            let existing = &stash.tab_items(1).unwrap()[0];
            (existing.header.x, existing.header.y)
        };

        // Remove the first item from P1 and verify declared_count decrements.
        let removed = stash.remove_item(0, 0).expect("remove P1[0]");
        let removed_code = removed.code.trim().to_string();
        let (rw, rh) = item_footprint(&removed_code);
        match &stash.pages[0].body {
            SharedStashPageBody::Items {
                declared_count,
                items,
                ..
            } => {
                assert_eq!(*declared_count as usize, initial_p0 - 1);
                assert_eq!(items.len(), initial_p0 - 1);
            }
            other => panic!("expected Items on P1, got {other:?}"),
        }

        // Collision on occupied cell and out-of-bounds placement must be rejected.
        assert!(
            stash.insert_item(1, removed.clone(), Some(occupied)).is_err(),
            "collision onto occupied cell must be rejected"
        );
        assert!(
            stash
                .insert_item(1, removed.clone(), Some((SHARED_STASH_GRID_WIDTH, 0)))
                .is_err(),
            "out-of-bounds x coordinate must be rejected"
        );
        if rw > 1 || rh > 1 {
            assert!(
                stash.insert_item(1, removed.clone(), Some((9, 9))).is_err(),
                "multi-cell item overflowing bottom-right corner must be rejected"
            );
        }
        assert!(
            stash.insert_item(5, removed.clone(), None).is_err(),
            "inserting into Advanced tab must be rejected"
        );

        // Auto-place into the first free slot on P2.
        let placed = stash
            .insert_item(1, removed, None)
            .expect("insert into auto-found free slot on P2");
        assert_eq!(stash.tab_items(1).unwrap().len(), initial_p1 + 1);

        let serialized = stash
            .to_bytes_semantic(&huffman)
            .expect("semantic serialize after remove/insert");
        let reparsed =
            SharedStash::from_bytes(&serialized, &huffman).expect("reparse after remove/insert");

        assert_eq!(reparsed.tab_items(0).unwrap().len(), initial_p0 - 1);
        let p2_items = reparsed.tab_items(1).unwrap();
        assert_eq!(p2_items.len(), initial_p1 + 1);
        let inserted = p2_items.last().unwrap();
        assert_eq!(inserted.code.trim(), removed_code);
        assert_eq!((inserted.header.x, inserted.header.y), placed);
        assert_eq!(
            reparsed.to_bytes_semantic(&huffman).unwrap(),
            serialized,
            "idempotent re-serialization after remove/insert must be 0-diff"
        );
    }
}
