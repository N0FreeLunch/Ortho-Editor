// This software is licensed under the PolyForm Noncommercial License 1.0.0.
// Required Notice: Copyright 2026 N0FreeLunch (https://github.com/N0FreeLunch/d2r-core)

use std::borrow::{Borrow, Cow};
use std::io;

use crate::domain::forensic::v105::V105JmMarkerAxiom;
use crate::item::{HuffmanTree, Item};

use super::{finalize_save_bytes, map_core_sections};

fn jm_header(count: u16) -> [u8; 4] {
    let [j, m] = V105JmMarkerAxiom::MARKER.to_le_bytes();
    let [low, high] = count.to_le_bytes();
    [j, m, low, high]
}

fn section_item_count(items: &[impl Borrow<Item>]) -> u16 {
    items
        .iter()
        .map(Borrow::borrow)
        .filter(|item| !item.is_residue())
        .count() as u16
}

fn player_item_count(
    bytes: &[u8],
    jm: usize,
    items: &[impl Borrow<Item>],
    alpha_mode: bool,
) -> u16 {
    let count = section_item_count(items);
    // Some Alpha composite runewords include a shadow header in the saved count.
    if alpha_mode
        && items.iter().map(Borrow::borrow).any(|item| {
            item.is_runeword && (item.code.trim() == "xrs" || !item.socketed_items.is_empty())
        })
        && jm + 3 < bytes.len()
    {
        let original = u16::from_le_bytes([bytes[jm + 2], bytes[jm + 3]]);
        if original == count + 1 {
            return original;
        }
    }
    count
}

pub fn rebuild_item_section(
    bytes: &[u8],
    items: &[Item],
    huffman: &HuffmanTree,
    alpha_mode: bool,
) -> io::Result<Vec<u8>> {
    rebuild_player_section(Cow::Borrowed(bytes), items, huffman, alpha_mode)
}

pub(crate) fn rebuild_player_section(
    source: Cow<'_, [u8]>,
    items: &[impl Borrow<Item>],
    huffman: &HuffmanTree,
    alpha_mode: bool,
) -> io::Result<Vec<u8>> {
    let bytes = source.as_ref();
    let jm_axiom = V105JmMarkerAxiom;
    let Some((jm1, section_end)) = jm_axiom.first_pair(bytes) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Save needs at least two JM markers (player & corpse sections)",
        ));
    };
    let count_u16 = player_item_count(bytes, jm1, items, alpha_mode);

    let serialized_section =
        Item::serialize_section_iter(items.iter().map(Borrow::borrow), huffman, alpha_mode)?;

    let section_start = jm1 + jm_axiom.header_len();
    let original_section_len = section_end - section_start;
    // Preserve the payload bounds check before replacing the header and body.
    let _ = &bytes[section_start..section_end];
    let header = jm_header(count_u16);
    let mut rebuilt = match source {
        Cow::Borrowed(bytes) => {
            let mut output =
                Vec::with_capacity(bytes.len() - original_section_len + serialized_section.len());
            output.extend_from_slice(&bytes[..jm1]);
            output.extend_from_slice(&header);
            output.extend_from_slice(&serialized_section);
            output.extend_from_slice(&bytes[section_end..]);
            output
        }
        Cow::Owned(mut working) => {
            working.splice(jm1..section_end, header.into_iter().chain(serialized_section));
            working
        }
    };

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
    rebuild_mercenary_section_owned(
        bytes.to_vec(),
        merc_state,
        merc_items,
        hired,
        huffman,
        alpha_mode,
    )
}

pub(crate) fn rebuild_mercenary_section_owned(
    mut working: Vec<u8>,
    merc_state: &crate::domain::forensic::v105::mercenary::MercenaryState,
    merc_items: &[impl Borrow<Item>],
    hired: bool,
    huffman: &HuffmanTree,
    alpha_mode: bool,
) -> io::Result<Vec<u8>> {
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

    let payload = jf + 2..kf;
    if hired || !merc_items.is_empty() {
        let serialized = Item::serialize_section_iter(
            merc_items.iter().map(Borrow::borrow),
            huffman,
            alpha_mode,
        )?;
        let header = jm_header(section_item_count(merc_items));
        working.splice(payload, header.into_iter().chain(serialized));
    } else {
        working.drain(payload);
    }
    finalize_save_bytes(&mut working, false)?;
    Ok(working)
}

#[cfg(test)]
#[d2r_macros::settled_contract_test]
fn only_alpha_composite_players_retain_one_extra_header() {
    let mut items = [Item::default(), Item::default()];
    items[0].code = "xrs ".into();
    let header = b"_JM\x02\0";
    assert_eq!(section_item_count(&items), 1);
    assert_eq!(player_item_count(header, 1, &items, true), 1);
    items[0].is_runeword = true;
    assert_eq!(player_item_count(header, 1, &items, false), 1);
    assert_eq!(player_item_count(header, 1, &items, true), 2);
    assert_eq!(player_item_count(b"JM\x03\0", 0, &items, true), 1);
    assert_eq!(player_item_count(b"JM", 0, &items, true), 1);
    items[0].code = "cap".into();
    assert_eq!(player_item_count(header, 1, &items, true), 1);
    items[0].socketed_items.push(Item::default());
    assert_eq!(player_item_count(header, 1, &items, true), 2);
    assert_eq!(section_item_count(&items), 1);
}
