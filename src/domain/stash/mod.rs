// This software is licensed under the PolyForm Noncommercial License 1.0.0.
// Required Notice: Copyright 2026 N0FreeLunch (https://github.com/N0FreeLunch/d2r-core)

//! D2R Shared Stash (`.d2i`) container framing, page-type routing, Chronicle parsing,
//! and lossless round-trip serialization.

use crate::domain::item::{HuffmanTree, Item};
use crate::error::{ParsingError, ParsingFailure, ParsingResult};
use serde::Serialize;

/// Fixed magic bytes at the start of every D2R shared stash page header.
pub const SHARED_STASH_PAGE_MAGIC: [u8; 4] = [0x55, 0xAA, 0x55, 0xAA];

/// Fixed byte length of a D2R shared stash page header (`0x40`).
pub const SHARED_STASH_HEADER_LEN: usize = 64;

/// Fixed magic bytes at the start of a `page_type = 2` Chronicle page body (`+0x40`).
pub const CHRONICLE_PAGE_MAGIC: [u8; 4] = [0xC0, 0xED, 0xEA, 0xC0];

/// Fixed header length of a Chronicle page body (4B magic + 2B version + 9 * 2B counts).
pub const CHRONICLE_HEADER_LEN: usize = 24;

/// Fixed byte length of each Chronicle entry (2B source_id + 4B timestamp_minutes + 4B item_id).
pub const CHRONICLE_ENTRY_LEN: usize = 10;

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
    /// Monster/source identifier (`0` for crafted/runeword entries).
    pub source_id: u16,
    /// Discovery timestamp in Unix minutes.
    pub timestamp_minutes: u32,
    /// Category-scoped item/recipe identifier.
    pub item_id: u32,
}

impl ChronicleEntry {
    pub fn from_bytes(bytes: &[u8]) -> Self {
        Self {
            source_id: u16::from_le_bytes([bytes[0], bytes[1]]),
            timestamp_minutes: u32::from_le_bytes([bytes[2], bytes[3], bytes[4], bytes[5]]),
            item_id: u32::from_le_bytes([bytes[6], bytes[7], bytes[8], bytes[9]]),
        }
    }

    pub fn to_bytes(&self) -> [u8; CHRONICLE_ENTRY_LEN] {
        let mut out = [0u8; CHRONICLE_ENTRY_LEN];
        out[0..2].copy_from_slice(&self.source_id.to_le_bytes());
        out[2..6].copy_from_slice(&self.timestamp_minutes.to_le_bytes());
        out[6..10].copy_from_slice(&self.item_id.to_le_bytes());
        out
    }
}

/// Parsed account-wide Chronicle section (`page_type = 2`, magic `C0 ED EA C0`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChroniclePage {
    pub magic: [u8; 4],
    pub version: u16,
    /// Declared entry counts per category (indices 0=Uniques, 1=Sets, 2=Runewords in v105).
    pub category_counts: [u16; 9],
    /// Flat list of all `sum(category_counts)` 10-byte Chronicle entries.
    pub records: Vec<ChronicleEntry>,
    /// Unparsed trailing section (e.g. `JM 00 00 jf kf lf` footer) preserved losslessly.
    pub trailing_bytes: Vec<u8>,
}

impl ChroniclePage {
    pub fn try_from_bytes(body: &[u8]) -> Option<Self> {
        if body.len() < CHRONICLE_HEADER_LEN || body[0..4] != CHRONICLE_PAGE_MAGIC {
            return None;
        }
        let magic: [u8; 4] = body[0..4].try_into().ok()?;
        let version = u16::from_le_bytes([body[4], body[5]]);
        let mut category_counts = [0u16; 9];
        let mut total_records = 0usize;
        for (i, slot) in category_counts.iter_mut().enumerate() {
            let off = 6 + i * 2;
            let count = u16::from_le_bytes([body[off], body[off + 1]]);
            *slot = count;
            total_records = total_records.checked_add(count as usize)?;
        }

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

        let trailing_bytes = body[records_end..].to_vec();
        Some(Self {
            magic,
            version,
            category_counts,
            records,
            trailing_bytes,
        })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(
            CHRONICLE_HEADER_LEN
                + self.records.len() * CHRONICLE_ENTRY_LEN
                + self.trailing_bytes.len(),
        );
        out.extend_from_slice(&self.magic);
        out.extend_from_slice(&self.version.to_le_bytes());
        for count in &self.category_counts {
            out.extend_from_slice(&count.to_le_bytes());
        }
        for rec in &self.records {
            out.extend_from_slice(&rec.to_bytes());
        }
        out.extend_from_slice(&self.trailing_bytes);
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
        match self {
            Self::Items { raw_body, .. } | Self::Opaque { raw_body, .. } => raw_body.clone(),
            Self::Chronicle(chronicle) => chronicle.to_bytes(),
        }
    }

    pub fn body_len(&self) -> usize {
        match self {
            Self::Items { raw_body, .. } | Self::Opaque { raw_body, .. } => raw_body.len(),
            Self::Chronicle(chronicle) => {
                CHRONICLE_HEADER_LEN
                    + chronicle.records.len() * CHRONICLE_ENTRY_LEN
                    + chronicle.trailing_bytes.len()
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
        let body_bytes = self.body.to_bytes();
        let total_len = (SHARED_STASH_HEADER_LEN + body_bytes.len()) as u32;
        let mut out = Vec::with_capacity(total_len as usize);
        out.extend_from_slice(&self.header.to_bytes(total_len));
        out.extend_from_slice(&body_bytes);
        out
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
        let body_bytes = match &self.body {
            SharedStashPageBody::Items { .. } => self.reconstruct_jm_body_semantic(huffman)?,
            SharedStashPageBody::Chronicle(chronicle) => chronicle.to_bytes(),
            SharedStashPageBody::Opaque { raw_body, .. } => raw_body.clone(),
        };
        let total_len = u32::try_from(SHARED_STASH_HEADER_LEN + body_bytes.len())
            .map_err(|_| "Serialized page length exceeds u32::MAX".to_string())?;
        let mut out = Vec::with_capacity(total_len as usize);
        out.extend_from_slice(&self.header.to_bytes(total_len));
        out.extend_from_slice(&body_bytes);
        Ok(out)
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
            out.extend_from_slice(&page.to_bytes());
        }
        out
    }

    /// Serializes all pages using cache-free semantic reconstruction for `Items` pages
    /// and typed serialization for `Chronicle` pages, preserving `Opaque` pages losslessly.
    pub fn to_bytes_semantic(&self, huffman: &HuffmanTree) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        for (idx, page) in self.pages.iter().enumerate() {
            let page_bytes = page
                .to_bytes_semantic(huffman)
                .map_err(|err| format!("Page {idx}: {err}"))?;
            out.extend_from_slice(&page_bytes);
        }
        Ok(out)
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
            category_counts: [1, 1, 0, 0, 0, 0, 0, 0, 0],
            records: vec![
                ChronicleEntry {
                    source_id: 3054,
                    timestamp_minutes: 29_527_211,
                    item_id: 16,
                },
                ChronicleEntry {
                    source_id: 0,
                    timestamp_minutes: 29_527_990,
                    item_id: 0x6AE1,
                },
            ],
            trailing_bytes: vec![b'J', b'M', 0, 0],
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
            .join("tests/fixtures/savegames/gameplay/SharedStash/ModernSharedStashSoftCoreV2.d2i");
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
                assert_eq!(chronicle.category_counts, [48, 62, 11, 0, 0, 0, 0, 0, 0]);
                assert_eq!(chronicle.records.len(), 121);
                assert_eq!(chronicle.trailing_bytes.len(), 60);
            }
            other => panic!("expected Chronicle on page 6, got {other:?}"),
        }

        assert_eq!(stash.to_bytes(), bytes, "container roundtrip must be 0-diff");
    }

    #[test]
    fn modern_shared_stash_zero_cache_full_file_semantic_roundtrip_is_zero_diff() {
        let fixture_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/savegames/gameplay/SharedStash/ModernSharedStashSoftCoreV2.d2i");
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
            .join("tests/fixtures/savegames/gameplay/SharedStash/ModernSharedStashSoftCoreV2.d2i");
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
                assert_eq!(chronicle.trailing_bytes.len(), 60);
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
}
