// This software is licensed under the PolyForm Noncommercial License 1.0.0.
// Required Notice: Copyright 2026 N0FreeLunch (https://github.com/N0FreeLunch/d2r-core)

use std::io;

use crate::domain::header::axiom::read_save_version;
use crate::item::{HuffmanTree, Item};

use super::{
    finalize_save_bytes, rebuild_status_and_player_items,
};

pub(crate) fn read_mutation_player_items(
    bytes: &[u8],
    huffman: &HuffmanTree,
    is_alpha: bool,
) -> io::Result<(Vec<Item>, Option<crate::domain::item::stream::ItemStreamDialect>)> {
    use crate::domain::item::stream::PlayerItemStream;

    if let Ok(stream) = PlayerItemStream::read(bytes, huffman) {
        return Ok((stream.items, Some(stream.dialect)));
    }
    Item::read_player_items(bytes, huffman, is_alpha)
        .map(|items| (items, None))
        .map_err(Into::into)
}

/// Result of attempting to apply a batch item operation.
/// Either the modified save bytes or a structured domain ItemContractError.
pub fn try_apply_batch_item_mutation(
    bytes: &[u8],
    contract: &crate::domain::contracts::BatchItemContract,
    huffman: &HuffmanTree,
) -> Result<Vec<u8>, crate::domain::contracts::ItemContractError> {
    let version = read_save_version(bytes);
    let is_alpha = version == 105;

    let (mut items, _) = read_mutation_player_items(bytes, huffman, is_alpha)
        .map_err(|e| crate::domain::contracts::ItemContractError::ValidationFailed(format!("Failed to read player items: {}", e)))?;

    for item in &mut items {
        let mut editor = crate::domain::item::editor::ItemEditor::new(item);

        // Repair All
        if contract.repair_all {
            if let (Some(cur), Some(max)) = (editor.item().current_durability, editor.item().max_durability) {
                if cur < max {
                    editor.set_durability(max, max);
                }
            }
        }

        // Identify All
        if contract.identify_all && !editor.item().header.is_identified {
            editor.set_identified(true);
        }

        // Socket All
        if let Some(target_sockets) = contract.socket_all
            && editor.item().sockets.unwrap_or(0) == 0
        {
            let item = editor.item();
            let types = crate::domain::item::type_hierarchy::get_all_item_types(&item.code);
            let ilvl = item.header.level.unwrap_or(99);
            let limit = crate::domain::item::socket_policy::source_socket_limit(types, ilvl);
            if let Some(max_sockets) = limit.filter(|&limit| limit > 0) {
                editor.set_sockets(target_sockets.min(max_sockets));
            }
        }
    }

    let mut rebuilt = rebuild_status_and_player_items(
        bytes,
        None,
        None,
        None,
        None,
        None,
        &items,
        huffman,
    ).map_err(|e| crate::domain::contracts::ItemContractError::ValidationFailed(format!("Failed to rebuild save: {}", e)))?;

    finalize_save_bytes(&mut rebuilt, false).map_err(|e| {
        crate::domain::contracts::ItemContractError::ValidationFailed(format!("Failed to finalize checksum: {}", e))
    })?;

    Ok(rebuilt)
}

/// Result of attempting to apply an item mutation.
/// Either the modified save bytes or a structured domain ItemContractError.
pub fn try_apply_item_mutation(
    bytes: &[u8],
    contract: &crate::domain::contracts::ItemMutationContract,
    huffman: &HuffmanTree,
) -> Result<Vec<u8>, crate::domain::contracts::ItemContractError> {
    let version = read_save_version(bytes);
    let is_alpha = version == 105;

    let (mut items, dialect) = read_mutation_player_items(bytes, huffman, is_alpha)
        .map_err(|e| crate::domain::contracts::ItemContractError::ValidationFailed(format!("Failed to read player items: {}", e)))?;

    let mut matched_idx = None;
    for (idx, item) in items.iter().enumerate() {
        let equipment_slot = dialect.and_then(|dialect| dialect.placement(item).equipment_slot);

        if contract.target.matches(idx, item, equipment_slot) {
            matched_idx = Some(idx);
            break;
        }
    }

    let target_idx = matched_idx.ok_or_else(|| {
        crate::domain::contracts::ItemContractError::ItemNotFound(format!(
            "No item matched criteria: index={:?}, code={:?}, slot={:?}",
            contract.target.index, contract.target.code, contract.target.slot
        ))
    })?;

    // Mutate the target item using ItemEditor
    {
        let item = &mut items[target_idx];
        let original_cur_durability = item.current_durability.unwrap_or(0);
        let original_max_durability = item.max_durability.unwrap_or(original_cur_durability);
        let existing_stats: Vec<u32> = item.stats.properties.iter().map(|p| p.stat_id).collect();

        let mut editor = crate::domain::item::editor::ItemEditor::new(item);

        if let Some(defense) = contract.defense {
            editor.set_defense(defense);
        }

        if contract.durability.is_some() || contract.max_durability.is_some() {
            let cur = contract.durability.unwrap_or(original_cur_durability);
            let max = contract.max_durability.unwrap_or(original_max_durability);
            editor.set_durability(cur, max);
        }

        if let Some(quantity) = contract.quantity {
            editor.set_quantity(quantity);
        }

        if let Some(sockets) = contract.sockets {
            editor.set_sockets(sockets);
        }

        if let Some(ethereal) = contract.is_ethereal {
            editor.set_ethereal(ethereal);
        }

        if let Some(identified) = contract.is_identified {
            editor.set_identified(identified);
        }

        for &(stat_id, value) in &contract.stats {
            let exists = existing_stats.contains(&stat_id);
            if exists {
                editor.set_stat(stat_id, value);
            } else {
                editor.add_property(stat_id, value);
            }
        }
    }

    // Rebuild save with modified items
    let mut working = rebuild_status_and_player_items(
        bytes,
        None,
        None,
        None,
        None,
        None,
        &items,
        huffman,
    ).map_err(|e| crate::domain::contracts::ItemContractError::ValidationFailed(format!("Failed to rebuild save: {}", e)))?;

    finalize_save_bytes(&mut working, false)
        .map_err(|e| crate::domain::contracts::ItemContractError::ValidationFailed(format!("Failed to finalize checksum: {}", e)))?;

    Ok(working)
}

/// Applies item mutation to save bytes, converting domain errors to standard io::Error.
pub fn apply_item_mutation(
    bytes: &[u8],
    contract: &crate::domain::contracts::ItemMutationContract,
    huffman: &HuffmanTree,
) -> io::Result<Vec<u8>> {
    try_apply_item_mutation(bytes, contract, huffman)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))
}
