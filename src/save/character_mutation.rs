// This software is licensed under the PolyForm Noncommercial License 1.0.0.
// Required Notice: Copyright 2026 N0FreeLunch (https://github.com/N0FreeLunch/d2r-core)

use std::io;

use crate::domain::header::axiom::{CHAR_LEVEL_OFFSET, CHAR_NAME_LEN, CHAR_NAME_OFFSET, read_save_version};
use crate::domain::stats::{AttributeSection, attribute::char_stat_save_add};
use crate::item::HuffmanTree;

use super::status_assembler::rebuild_status_and_player_items_with_item_mode;
use super::{finalize_save_bytes, map_core_sections, read_mutation_player_items};

pub(super) fn resolve_item_alpha_mode(
    dialect: Option<crate::domain::item::stream::ItemStreamDialect>,
    is_alpha: bool,
) -> bool {
    matches!(dialect, Some(crate::domain::item::stream::ItemStreamDialect::Alpha))
        || (dialect.is_none() && is_alpha)
}

pub fn patch_level(bytes: &[u8], new_level: u8, huffman: &HuffmanTree) -> io::Result<Vec<u8>> {
    let map = map_core_sections(bytes)?;
    let mut attrs = AttributeSection::parse(bytes, map.gf_pos, map.if_pos)?;

    // Update level in gf section (stat_id=12, save_add=0, bit_width=7)
    attrs.set_raw(12, new_level as u32);

    let version = read_save_version(bytes);
    let is_alpha = version == 105;
    // Synchronize header CHAR_LEVEL_OFFSET (byte 27)
    let (items, dialect) = read_mutation_player_items(bytes, huffman, is_alpha)?;
    let item_alpha_mode = resolve_item_alpha_mode(dialect, is_alpha);
    let mut working = rebuild_status_and_player_items_with_item_mode(
        bytes,
        Some(&attrs),
        None,
        None,
        None,
        None,
        &items,
        huffman,
        item_alpha_mode,
    )?;
    working[CHAR_LEVEL_OFFSET] = new_level;
    finalize_save_bytes(&mut working, false)?;
    Ok(working)
}

/// Result of attempting to apply a character mutation.
/// Either the modified save bytes or a structured domain ContractError.
pub fn try_apply_character_mutation(
    bytes: &[u8],
    contract: &crate::domain::contracts::CharacterMutationContract,
    huffman: &HuffmanTree,
) -> Result<Vec<u8>, crate::domain::contracts::ContractError> {
    let map = map_core_sections(bytes)
        .map_err(|e| crate::domain::contracts::ContractError::ValidationFailed(format!("Failed to map sections: {}", e)))?;
    let mut attrs = AttributeSection::parse(bytes, map.gf_pos, map.if_pos)
        .map_err(|e| crate::domain::contracts::ContractError::ValidationFailed(format!("Failed to parse attributes: {}", e)))?;
    let version = read_save_version(bytes);
    let is_alpha = version == 105;

    // Snapshot existing character attributes for resulting-value boundary validation
    let snapshot = crate::domain::contracts::CharacterSnapshot::from_attributes(Some(&attrs), is_alpha);

    // Pre-flight boundary and invariant validation
    let evaluated = crate::domain::contracts::CharacterBoundaryValidator::validate_mutation(
        &snapshot,
        contract,
    )?;

    // Apply validated resulting values
    let mut final_level: Option<u8> = None;
    if contract.level.is_some() {
        let save_add = char_stat_save_add(12, is_alpha);
        attrs.set_value(12, evaluated.level as i32, save_add);
        final_level = Some(evaluated.level);
    }
    if contract.strength.is_some() {
        let save_add = char_stat_save_add(0, is_alpha);
        attrs.set_value(0, evaluated.strength as i32, save_add);
    }
    if contract.energy.is_some() {
        let save_add = char_stat_save_add(1, is_alpha);
        attrs.set_value(1, evaluated.energy as i32, save_add);
    }
    if contract.dexterity.is_some() {
        let save_add = char_stat_save_add(2, is_alpha);
        attrs.set_value(2, evaluated.dexterity as i32, save_add);
    }
    if contract.vitality.is_some() {
        let save_add = char_stat_save_add(3, is_alpha);
        attrs.set_value(3, evaluated.vitality as i32, save_add);
    }
    if contract.stat_points.is_some() {
        let save_add = char_stat_save_add(4, is_alpha);
        attrs.set_value(4, evaluated.stat_points as i32, save_add);
    }
    if contract.experience.is_some() {
        let save_add = char_stat_save_add(13, is_alpha);
        attrs.set_value(13, evaluated.experience as i32, save_add);
    }
    if contract.gold_character.is_some() {
        let save_add = char_stat_save_add(14, is_alpha);
        attrs.set_value(14, evaluated.gold_character as i32, save_add);
    }
    if contract.gold_stash.is_some() {
        let save_add = char_stat_save_add(15, is_alpha);
        attrs.set_value(15, evaluated.gold_stash as i32, save_add);
    }

    // Rebuild sections
    let (player_items, dialect) = read_mutation_player_items(bytes, huffman, is_alpha)
        .map_err(|e| crate::domain::contracts::ContractError::ValidationFailed(format!("Failed to read player items: {}", e)))?;
    let item_alpha_mode = resolve_item_alpha_mode(dialect, is_alpha);

    let mut working = rebuild_status_and_player_items_with_item_mode(
        bytes,
        Some(&attrs),
        None,
        None,
        None,
        None,
        &player_items,
        huffman,
        item_alpha_mode,
    ).map_err(|e| crate::domain::contracts::ContractError::ValidationFailed(format!("Failed to rebuild save: {}", e)))?;

    // Synchronize header level
    if let Some(lvl) = final_level {
        if working.len() > CHAR_LEVEL_OFFSET {
            working[CHAR_LEVEL_OFFSET] = lvl;
        }
    }

    // Synchronize header name
    if let Some(ref new_name) = contract.name {
        if working.len() >= CHAR_NAME_OFFSET + CHAR_NAME_LEN {
            let name_bytes = new_name.as_bytes();
            let copy_len = name_bytes.len().min(CHAR_NAME_LEN - 1);
            working[CHAR_NAME_OFFSET..CHAR_NAME_OFFSET + CHAR_NAME_LEN].fill(0);
            working[CHAR_NAME_OFFSET..CHAR_NAME_OFFSET + copy_len].copy_from_slice(&name_bytes[..copy_len]);
        }
    }

    finalize_save_bytes(&mut working, false)
        .map_err(|e| crate::domain::contracts::ContractError::ValidationFailed(format!("Failed to finalize checksum: {}", e)))?;
    Ok(working)
}

/// Applies character profile and attribute mutations to save bytes based on a verified contract,
/// supporting both absolute assignment and relative delta (+/-) operations.
pub fn apply_character_mutation(
    bytes: &[u8],
    contract: &crate::domain::contracts::CharacterMutationContract,
    huffman: &HuffmanTree,
) -> io::Result<Vec<u8>> {
    try_apply_character_mutation(bytes, contract, huffman)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))
}
