// This software is licensed under the PolyForm Noncommercial License 1.0.0.
// Required Notice: Copyright 2026 N0FreeLunch (https://github.com/N0FreeLunch/d2r-core)

use std::borrow::Cow;
use std::io;

use crate::domain::contracts::{FieldViolation, ItemBoundaryValidator, ItemContractError, ItemWireDto};
use crate::domain::header::axiom::read_save_version;
use crate::domain::item::stream::ItemStreamDialect;
use crate::domain::item::ItemEditor;
use crate::domain::item::ethereal::{PhysicalFieldEdits, resolve_v3_transition, v3_transition_target};
use crate::engine::durability::{INDESTRUCTIBLE_STAT_ID, is_max_durability_modifier};
use crate::engine::quantity::StackQuantityCheck;
use crate::item::{HuffmanTree, Item};

use super::rebuild_player_section;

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

fn item_field_error(field: impl Into<String>, violation: FieldViolation) -> ItemContractError {
    ItemContractError::FieldViolations(std::collections::HashMap::from([(
        field.into(),
        vec![violation],
    )]))
}

/// Result of attempting to apply a batch item operation.
/// Either the modified save bytes or a structured domain ItemContractError.
pub fn try_apply_batch_item_mutation(
    bytes: &[u8],
    contract: &crate::domain::contracts::BatchItemContract,
    huffman: &HuffmanTree,
) -> Result<Vec<u8>, crate::domain::contracts::ItemContractError> {
    PlayerItemEdit::apply_batch(Cow::Borrowed(bytes), contract, huffman)
}

/// A parsed item list bound to the exact save it can rebuild.
pub(crate) struct PlayerItemEdit<'a> {
    bytes: Cow<'a, [u8]>,
    huffman: &'a HuffmanTree,
    items: Vec<Item>,
    dialect: Option<ItemStreamDialect>,
    alpha_mode: bool,
}

impl<'a> PlayerItemEdit<'a> {
    pub(crate) fn read(
        bytes: &'a [u8],
        huffman: &'a HuffmanTree,
    ) -> Result<Self, ItemContractError> {
        Self::from_source(Cow::Borrowed(bytes), huffman)
    }

    pub(crate) fn from_source(
        source: Cow<'a, [u8]>,
        huffman: &'a HuffmanTree,
    ) -> Result<Self, ItemContractError> {
        let bytes = source.as_ref();
        let is_alpha = read_save_version(bytes) == 105;
        let (items, dialect) = read_mutation_player_items(bytes, huffman, is_alpha).map_err(|e| {
            ItemContractError::ValidationFailed(format!("Failed to read player items: {}", e))
        })?;
        Ok(Self {
            bytes: source,
            huffman,
            items,
            dialect,
            alpha_mode: resolve_item_alpha_mode(dialect, is_alpha),
        })
    }

    pub(crate) fn apply_batch(
        source: Cow<'a, [u8]>,
        contract: &crate::domain::contracts::BatchItemContract,
        huffman: &'a HuffmanTree,
    ) -> Result<Vec<u8>, ItemContractError> {
        crate::domain::contracts::BatchItemContract::validate_socket_all(contract.socket_all)
            .map_err(|violation| item_field_error("batch_items.socket_all", violation))?;

        let mut edit = Self::from_source(source, huffman)?;
        apply_batch_edits(&mut edit.items, contract);
        edit.finish()
    }

    pub(crate) fn target(&self, target: &crate::domain::contracts::ItemTarget) -> Option<&Item> {
        let index = target.find_matching_index(&self.items, self.dialect)?;
        self.items.get(index)
    }

    pub(crate) fn apply(
        mut self,
        contract: &crate::domain::contracts::ItemMutationContract,
    ) -> Result<Vec<u8>, ItemContractError> {
        apply_single_edit(&mut self.items, self.dialect, contract)?;
        self.finish()
    }

    fn finish(self) -> Result<Vec<u8>, ItemContractError> {
        rebuild_player_section(self.bytes, &self.items, self.huffman, self.alpha_mode)
            .map_err(|e| ItemContractError::ValidationFailed(format!("Failed to rebuild save: {}", e)))
    }
}

fn batch_socket_target(item: &Item, requested: Option<u8>) -> Option<u8> {
    use crate::domain::item::ItemQuality;

    let count = requested.filter(|&count| count > 0)?;
    if item.sockets.unwrap_or(0) != 0 || item.header.is_runeword || item.header.is_compact {
        return None;
    }
    let template = crate::data::repository::DataRepository::get_item_template(item.code.trim())
        .or_else(|| crate::data::repository::legacy_item_template(item.code.trim()))?;
    if !(template.is_weapon || (template.is_armor && template.has_durability)) {
        return None;
    }
    if item.body.d2r_v3_auxiliary.is_some()
        && !matches!(
            item.header.quality,
            Some(
                ItemQuality::Low
                    | ItemQuality::Normal
                    | ItemQuality::High
                    | ItemQuality::Magic
                    | ItemQuality::Rare
                    | ItemQuality::Crafted
                    | ItemQuality::Unique
                    | ItemQuality::Set
            )
        )
    {
        return None;
    }
    let ilvl = item.header.level.unwrap_or(99);
    crate::domain::item::socket_policy::item_socket_limit(item, ilvl)
        .filter(|&limit| limit > 0)
        .map(|limit| count.min(limit))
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
            && !editor.item().header.is_compact
        {
            editor.set_identified(true);
        }

        if let Some(count) = batch_socket_target(editor.item(), contract.socket_all) {
            editor.set_sockets(count);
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
    PlayerItemEdit::read(bytes, huffman)?.apply(contract)
}

fn resolve_physical_edits(
    item: &Item,
    contract: &crate::domain::contracts::ItemMutationContract,
    apply_stats: impl FnOnce(&mut ItemEditor<'_>),
) -> Result<PhysicalFieldEdits, ItemContractError> {
    let requested = PhysicalFieldEdits {
        defense: contract.defense,
        current_durability: contract.durability,
        max_durability: contract.max_durability,
    };
    let Some(enabled) = v3_transition_target(item, contract.is_ethereal) else {
        return Ok(requested);
    };

    // Resolve wear against the resulting effects without changing the source fields.
    let mut preview = Cow::Borrowed(item);
    if contract.stats.iter().any(|&(id, _)| {
        is_max_durability_modifier(id) || id == INDESTRUCTIBLE_STAT_ID
    }) {
        apply_stats(&mut ItemEditor::new(preview.to_mut()));
    }
    resolve_v3_transition(item, &preview, enabled, requested).map_err(|error| {
        item_field_error(
            format!("item.{}", error.field),
            FieldViolation::new(
                "ethereal_transition",
                error.message,
                "Check the item's resulting physical fields.",
            ),
        )
    })
}

fn apply_single_edit(
    items: &mut [Item],
    dialect: Option<ItemStreamDialect>,
    contract: &crate::domain::contracts::ItemMutationContract,
) -> Result<(), ItemContractError> {
    let matched_idx = contract.target.find_matching_index(items, dialect);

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
            return Err(item_field_error("item.stats", violation));
        }
        for (index, &(stat_id, _)) in contract.stats.iter().enumerate() {
            if let Err(violation) = ItemBoundaryValidator::validate_unambiguous_v3_stat(item, stat_id) {
                return Err(item_field_error(
                    format!("item.stats[{index}].value"),
                    violation,
                ));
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
        let existing_stats: Vec<u32> = if contract.stats.is_empty() {
            Vec::new()
        } else {
            let axiom = crate::domain::stats::axiom::StatsAxiom::new(
                item.header.version,
                item.header
                    .quality
                    .unwrap_or(crate::domain::item::ItemQuality::Normal),
                item.header.save_is_alpha,
            );
            item.properties_for_edit_lookup()
                .map(|p| axiom.map_alpha_id(p.stat_id))
                .collect()
        };

        let apply_stats = |editor: &mut ItemEditor<'_>| {
            for &(stat_id, value) in &contract.stats {
                if existing_stats.contains(&stat_id) {
                    editor.set_stat(stat_id, value);
                } else {
                    editor.add_property(stat_id, value);
                }
            }
        };
        let physical = resolve_physical_edits(item, contract, &apply_stats)?;
        let mut editor = ItemEditor::new(item);

        if let Some(operation) = &contract.personalization {
            let reject = |violation| item_field_error("item.personalization", violation);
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
                .map_err(|message| {
                    item_field_error(
                        format!("item.keyed_stats[{index}].value"),
                        ItemBoundaryValidator::keyed_stat_violation(message),
                    )
                })?;
        }

        let updated = editor.commit();
        if let Some(check) = StackQuantityCheck::for_edit(updated, contract.quantity, &contract.stats) {
            ItemBoundaryValidator::validate_stack_quantity(updated, check.quantity)
                .map_err(|violation| item_field_error("item.quantity", violation))?;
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
