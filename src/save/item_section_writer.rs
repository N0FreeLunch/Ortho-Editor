// This software is licensed under the PolyForm Noncommercial License 1.0.0.
// Required Notice: Copyright 2026 N0FreeLunch (https://github.com/N0FreeLunch/d2r-core)

use bitstream_io::BitRead;
use std::io;

use crate::domain::forensic::v105::V105JmMarkerAxiom;
use crate::item::{HuffmanTree, Item};

use super::{finalize_save_bytes, map_core_sections};

pub fn rebuild_item_section(
    bytes: &[u8],
    items: &[Item],
    huffman: &HuffmanTree,
    alpha_mode: bool,
) -> io::Result<Vec<u8>> {
    let jm_axiom = V105JmMarkerAxiom;
    let jm_positions = jm_axiom.scan(bytes);
    if jm_positions.len() < 2 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Save needs at least two JM markers (player & corpse sections)",
        ));
    }

    let jm1 = jm_positions[0];
    let mut count_u16 = items.iter().filter(|it| !it.is_residue()).count() as u16;
    // In Alpha v105, composite runewords (e.g. Authority cuirass `xrs`) contain a shadow header
    // segment or socket children embedded in their bitstream, which the original save format counted as an additional item.
    if alpha_mode && items.iter().any(|it| it.is_runeword && (it.code.trim() == "xrs" || !it.socketed_items.is_empty())) {
        if jm1 + 3 < bytes.len() {
            let orig_count = u16::from_le_bytes([bytes[jm1 + 2], bytes[jm1 + 3]]);
            if orig_count == count_u16 + 1 {
                count_u16 = orig_count;
            }
        }
    }

    // Find the end of the item section based on the next marker to preserve boundary integrity
    let section_end = jm_positions[1];

    let serialized_section = Item::serialize_section(items, huffman, alpha_mode)?;

    let section_start = jm1 + jm_axiom.header_len();
    let original_section_len = section_end - section_start;
    let _original_section = &bytes[section_start..section_end];
    // Research Hack: Allow serialized section to differ from original.
    /*
    if serialized_section != original_section {
        let mut fallback = bytes.to_vec();
        finalize_save_bytes(&mut fallback, false)?;
        return Ok(fallback);
    }
    */
    let final_section_len = serialized_section.len();
    let mut rebuilt =
        Vec::with_capacity(bytes.len() - original_section_len + final_section_len);
    rebuilt.extend_from_slice(&bytes[..jm1]);

    let mut item_header_emitter = crate::domain::item::serialization::BitEmitter::new();
    // Write "JM" marker (16 bits)
    item_header_emitter.write_bits(jm_axiom.jm_marker() as u32, 16).map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;

    // Both Alpha v105 and Retail use 16-bit item count in these fixtures.
    item_header_emitter.write_bits(count_u16 as u32, 16).map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;

    if alpha_mode {
        let version = items.iter().find(|it| !it.is_residue()).map(|it| it.version).unwrap_or(0);
        let header_bits = jm_axiom.header_bits(version);
        if header_bits > 32 {
            let residue_bits = header_bits - 32;
            let mut r_reader = bitstream_io::BitReader::endian(std::io::Cursor::new(bytes), bitstream_io::LittleEndian);
            if r_reader.skip(jm1 as u32 * 8 + 32).is_ok() {
                let mut bits: u32 = 0;
                for i in 0..residue_bits {
                    if let Ok(b) = r_reader.read_bit() {
                        if b {
                            bits |= 1 << i;
                        }
                    }
                }
                item_header_emitter.write_bits(bits as u32, residue_bits).map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
            }
        }
    }

    // Write serialized items. Since Item::serialize_section now returns bit-perfect data,
    // we just need to append it bit-by-bit or byte-by-byte if it's already aligned.
    for byte in serialized_section {
        item_header_emitter.write_bits(byte as u32, 8).map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
    }

    rebuilt.extend_from_slice(&item_header_emitter.into_bytes());
    rebuilt.extend_from_slice(&bytes[section_end..]);

    finalize_save_bytes(&mut rebuilt, false)?;
    Ok(rebuilt)
}

/// Rebuilds the mercenary header/`w4` identity fields and the `jf .. kf` mercenary item section.
pub fn rebuild_mercenary_section(
    bytes: &[u8],
    merc_state: &crate::domain::forensic::v105::mercenary::MercenaryState,
    merc_items: &[Item],
    hired: bool,
    huffman: &HuffmanTree,
    alpha_mode: bool,
) -> io::Result<Vec<u8>> {
    let mut working = bytes.to_vec();
    merc_state.write_header_identity(&mut working, hired);

    let map = map_core_sections(&working)?;
    if let Some(w4_pos) = map.w4_pos {
        merc_state.write_marked_w4_identity(&mut working[w4_pos..], hired);
    }

    let jf = map
        .jf_pos
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Missing jf mercenary marker"))?;
    let kf = map
        .kf_pos
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Missing kf mercenary footer marker"))?;
    if kf < jf + 2 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid jf..kf mercenary section boundaries",
        ));
    }

    let mut rebuilt = Vec::with_capacity(working.len() + 128);
    rebuilt.extend_from_slice(&working[..jf + 2]);
    if hired || !merc_items.is_empty() {
        let serialized = Item::serialize_section(merc_items, huffman, alpha_mode)?;
        let count = merc_items.iter().filter(|it| !it.is_residue()).count() as u16;
        rebuilt.extend_from_slice(b"JM");
        rebuilt.extend_from_slice(&count.to_le_bytes());
        rebuilt.extend_from_slice(&serialized);
    }
    rebuilt.extend_from_slice(&working[kf..]);
    finalize_save_bytes(&mut rebuilt, false)?;
    Ok(rebuilt)
}
