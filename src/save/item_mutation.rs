// This software is licensed under the PolyForm Noncommercial License 1.0.0.
// Required Notice: Copyright 2026 N0FreeLunch (https://github.com/N0FreeLunch/d2r-core)

use std::io;

use crate::domain::contracts::{FieldViolation, ItemBoundaryValidator, ItemContractError, ItemWireDto};
use crate::domain::header::axiom::read_save_version;
use crate::domain::item::stream::ItemStreamDialect;
use crate::domain::item::{ItemEditor, ethereal::{PhysicalFieldEdits, is_v3_transition, resolve_v3_transition}};
use crate::item::{HuffmanTree, Item};

use super::rebuild_item_section;

pub(super) fn resolve_item_alpha_mode(
    dialect: Option<ItemStreamDialect>,
    is_alpha: bool,
) -> bool {
    matches!(dialect, Some(ItemStreamDialect::Alpha)) || (dialect.is_none() && is_alpha)
}

#[cfg(test)]
#[d2r_macros::settled_contract_test]
fn detected_item_dialect_takes_precedence_over_save_version() {
    use crate::domain::item::stream::ItemStreamDialect::{Alpha, D2rV3, Legacy};

    for version_is_alpha in [false, true] {
        for (dialect, expected) in [
            (None, version_is_alpha),
            (Some(Alpha), true),
            (Some(D2rV3), false),
            (Some(Legacy), false),
        ] {
            assert_eq!(
                resolve_item_alpha_mode(dialect, version_is_alpha),
                expected,
                "dialect={dialect:?}, version_is_alpha={version_is_alpha}"
            );
        }
    }
}

pub(crate) fn read_mutation_player_items(
    bytes: &[u8],
    huffman: &HuffmanTree,
    is_alpha: bool,
) -> io::Result<(Vec<Item>, Option<ItemStreamDialect>)> {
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
    if let Some(count) = contract.socket_all
        && count > crate::domain::contracts::BatchItemContract::MAX_SOCKETS
    {
        return Err(ItemContractError::FieldViolations(std::collections::HashMap::from([(
            "batch_items.socket_all".into(),
            vec![
                crate::domain::contracts::validation::FieldViolation::new(
                    "invalid_range",
                    format!(
                        "Batch socket count {} exceeds maximum allowable of {}.",
                        count,
                        crate::domain::contracts::BatchItemContract::MAX_SOCKETS
                    ),
                    format!(
                        "Batch socket count must be an integer between 0 and {}.",
                        crate::domain::contracts::BatchItemContract::MAX_SOCKETS
                    ),
                )
                .with_rejected_value(count)
                .with_constraint(
                    0,
                    crate::domain::contracts::BatchItemContract::MAX_SOCKETS as u64,
                ),
            ],
        )])));
    }

    edit_player_items(bytes, huffman, |items, _| {
        apply_batch_edits(items, contract);
        Ok(())
    })
}

fn edit_player_items(
    bytes: &[u8],
    huffman: &HuffmanTree,
    edit: impl FnOnce(&mut [Item], Option<ItemStreamDialect>) -> Result<(), ItemContractError>,
) -> Result<Vec<u8>, ItemContractError> {
    let version = read_save_version(bytes);
    let is_alpha = version == 105;
    let (mut items, dialect) = read_mutation_player_items(bytes, huffman, is_alpha).map_err(|e| {
        ItemContractError::ValidationFailed(format!("Failed to read player items: {}", e))
    })?;
    let item_alpha_mode = resolve_item_alpha_mode(dialect, is_alpha);
    edit(&mut items, dialect)?;
    rebuild_item_section(bytes, &items, huffman, item_alpha_mode)
        .map_err(|e| ItemContractError::ValidationFailed(format!("Failed to rebuild save: {}", e)))
}

fn apply_batch_edits(items: &mut [Item], contract: &crate::domain::contracts::BatchItemContract) {
    for item in items {
        let mut editor = crate::domain::item::editor::ItemEditor::new(item);

        // Repair All
        if contract.repair_all {
            if let (Some(cur), Some(max)) = (editor.item().current_durability, editor.item().max_durability) {
                let target_max = if max > 0 && crate::engine::is_explicit_v105(editor.item()) {
                    let cur_bits = crate::domain::stats::stat_save_bits(72).unwrap_or(8).min(31);
                    let cur_bit_limit = ((1u64 << cur_bits) - 1) as u32;
                    crate::engine::durability::effective_maximum_at_base(editor.item(), max, 0)
                        .unwrap_or(max)
                        .min(cur_bit_limit)
                } else {
                    max
                };
                if cur < target_max {
                    // Restore current_durability up to effective max while preserving stored base max_durability.
                    editor.set_durability(target_max, max);
                }
            }
        }

        // Identify All
        if contract.identify_all
            && !editor.item().header.is_identified
            && !(editor.item().is_compact || editor.item().header.is_compact)
        {
            editor.set_identified(true);
        }

        // Socket All
        if let Some(target_sockets) = contract.socket_all.filter(|&count| count > 0)
            && editor.item().sockets.unwrap_or(0) == 0
            && !(editor.item().is_runeword || editor.item().header.is_runeword)
        {
            let item = editor.item();
            let is_compact = item.is_compact || item.header.is_compact;
            let is_v3 = item.body.d2r_v3_auxiliary.is_some();
            let template = crate::data::repository::legacy_item_template(item.code.trim());
            let socketable_kind =
                template.is_some_and(|t| t.is_weapon || (t.is_armor && t.has_durability));
            let supported_quality = !is_v3
                || matches!(
                    item.header.quality,
                    Some(
                        crate::domain::item::ItemQuality::Low
                            | crate::domain::item::ItemQuality::Normal
                            | crate::domain::item::ItemQuality::High
                            | crate::domain::item::ItemQuality::Magic
                            | crate::domain::item::ItemQuality::Rare
                            | crate::domain::item::ItemQuality::Crafted
                            | crate::domain::item::ItemQuality::Unique
                            | crate::domain::item::ItemQuality::Set
                    )
                );
            if !is_compact && socketable_kind && supported_quality {
                let ilvl = item.header.level.unwrap_or(99);
                let limit = crate::domain::item::socket_policy::item_socket_limit(item, ilvl);
                if let Some(max_sockets) = limit.filter(|&limit| limit > 0) {
                    editor.set_sockets(target_sockets.min(max_sockets));
                }
            }
        }

        editor.commit();
    }
}

/// Result of attempting to apply an item mutation.
/// Either the modified save bytes or a structured domain ItemContractError.
pub fn try_apply_item_mutation(
    bytes: &[u8],
    contract: &crate::domain::contracts::ItemMutationContract,
    huffman: &HuffmanTree,
) -> Result<Vec<u8>, crate::domain::contracts::ItemContractError> {
    edit_player_items(bytes, huffman, |items, dialect| {
        apply_single_edit(items, dialect, contract)
    })
}

fn apply_single_edit(
    items: &mut [Item],
    dialect: Option<ItemStreamDialect>,
    contract: &crate::domain::contracts::ItemMutationContract,
) -> Result<(), ItemContractError> {
    let matched_idx = contract.target.find_matching_index(items, |_, item| {
        dialect.and_then(|dialect| dialect.placement(item).equipment_slot)
    });

    let target_idx = matched_idx.ok_or_else(|| {
        crate::domain::contracts::ItemContractError::ItemNotFound(format!(
            "No item matched criteria: index={:?}, code={:?}, slot={:?}",
            contract.target.index, contract.target.code, contract.target.slot
        ))
    })?;

    // Mutate the target item using ItemEditor
    {
        let item = &mut items[target_idx];
        if (!contract.stats.is_empty() || !contract.keyed_stats.is_empty())
            && let Err(violation) =
                ItemBoundaryValidator::validate_v3_property_edit(item, contract.is_identified)
        {
            return Err(ItemContractError::FieldViolations(std::collections::HashMap::from([(
                "item.stats".into(),
                vec![violation],
            )])));
        }
        for (index, &(stat_id, _)) in contract.stats.iter().enumerate() {
            if let Err(violation) = ItemBoundaryValidator::validate_unambiguous_v3_stat(item, stat_id) {
                return Err(ItemContractError::FieldViolations(std::collections::HashMap::from([(
                    format!("item.stats[{index}].value"),
                    vec![violation],
                )])));
            }
        }
        if item.body.d2r_v3_auxiliary.is_some()
            && let Some(sockets) = contract.sockets
        {
            // A contract can be reused with a different save. Validate against the actual host.
            ItemBoundaryValidator::validate(
                &ItemWireDto {
                    sockets: Some(sockets),
                    ..Default::default()
                },
                Some(item),
            )?;
        }
        let original_cur_durability = item.current_durability.unwrap_or(0);
        let original_max_durability = item.max_durability.unwrap_or(original_cur_durability);
        let axiom = crate::domain::stats::axiom::StatsAxiom::new(
            item.header.version,
            item.header
                .quality
                .unwrap_or(crate::domain::item::ItemQuality::Normal),
            item.header.save_is_alpha,
        );
        let existing_stats: Vec<u32> = item
            .properties
            .iter()
            .chain(item.stats.properties.iter())
            .chain(item.set_attributes.iter().flat_map(|list| list.iter()))
            .chain(item.runeword_attributes.iter())
            .map(|p| axiom.map_alpha_id(p.stat_id))
            .collect();

        let apply_stats = |editor: &mut ItemEditor<'_>| {
            for &(stat_id, value) in &contract.stats {
                if existing_stats.contains(&stat_id) {
                    editor.set_stat(stat_id, value);
                } else {
                    editor.add_property(stat_id, value);
                }
            }
        };
        let requested = PhysicalFieldEdits {
            defense: contract.defense,
            current_durability: contract.durability,
            max_durability: contract.max_durability,
        };
        let physical = if let Some(enabled) = contract.is_ethereal.filter(|_| is_v3_transition(item, contract.is_ethereal)) {
            let preview = if contract.stats.iter().any(|&(id, _)| matches!(id, 73 | 75 | 152)) {
                let mut staged = item.clone();
                apply_stats(&mut ItemEditor::new(&mut staged));
                Some(staged)
            } else {
                None
            };
            resolve_v3_transition(item, preview.as_ref().unwrap_or(item), enabled, requested)
                .map_err(|error| ItemContractError::FieldViolations(std::collections::HashMap::from([(
                    format!("item.{}", error.field),
                    vec![FieldViolation::new("ethereal_transition", error.message, "Check the item's resulting physical fields.")],
                )])))?
        } else {
            requested
        };
        let mut editor = ItemEditor::new(item);

        if let Some(operation) = &contract.personalization {
            let reject = |violation| {
                ItemContractError::FieldViolations(std::collections::HashMap::from([(
                    "item.personalization".into(),
                    vec![violation],
                )]))
            };
            ItemBoundaryValidator::validate_personalization(
                Some(editor.item()),
                operation,
                contract.is_identified,
            )
            .map_err(reject)?;
            editor
                .set_v3_personalized_name(operation.name())
                .map_err(|message| reject(ItemBoundaryValidator::personalization_violation(message)))?;
        }

        if let Some(defense) = physical.defense {
            editor.set_defense(defense);
        }

        if physical.current_durability.is_some() || physical.max_durability.is_some() {
            let cur = physical.current_durability.unwrap_or(original_cur_durability);
            let max = physical.max_durability.unwrap_or(original_max_durability);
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

        apply_stats(&mut editor);

        for (index, change) in contract.keyed_stats.iter().enumerate() {
            editor
                .set_primary_stat_value(change.stat_id, change.param, change.value)
                .map_err(|message| ItemContractError::FieldViolations(std::collections::HashMap::from([(
                    format!("item.keyed_stats[{index}].value"),
                    vec![ItemBoundaryValidator::keyed_stat_violation(message)],
                )])))?;
        }

        let updated = editor.commit();
        let edits_stack_bonus = contract.stats.iter().any(|&(id, _)| {
            id == crate::engine::quantity::EXTRA_STACK_STAT_ID
        });
        if let Some(quantity) = contract.quantity.or(updated.quantity.filter(|_| edits_stack_bonus)) {
            ItemBoundaryValidator::validate_stack_quantity(updated, quantity).map_err(|violation| {
                ItemContractError::FieldViolations(std::collections::HashMap::from([(
                    "item.quantity".into(), vec![violation],
                )]))
            })?;
        }
    }

    Ok(())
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
