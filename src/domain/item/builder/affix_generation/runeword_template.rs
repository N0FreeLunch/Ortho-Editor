//! Build Runeword effects and socket children from ordered source recipes.

use super::{
    AffixGenerationError, AffixRoll, CreationFamily, ItemBuilder, add_effects, error,
    finish_properties, policy,
};
use crate::data::generated::runeword_construction::{
    RUNEWORD_CREATION_REJECTIONS, RUNEWORD_CREATION_TEMPLATES,
};
use crate::domain::item::{
    Item, ItemHeader, ItemQuality, entity::D2rV3AuxiliaryData, socket_policy, type_hierarchy,
};
use std::collections::BTreeMap;

impl ItemBuilder {
    /// Authors a Runeword using its observed V3 saved ID and selected source rolls.
    pub fn generated_runeword(
        self,
        source_id: u32,
        roll: &AffixRoll,
    ) -> Result<Self, AffixGenerationError> {
        let saved_id = policy::RUNEWORD_SAVED_ID_WITNESSES
            .iter()
            .find(|&&(source, _)| source == source_id)
            .map(|&(_, saved)| saved)
            .ok_or_else(|| error("unmapped_runeword_saved_id", source_id.to_string()))?;
        self.generated_runeword_template(source_id, saved_id, roll)
    }

    /// Fills a normal, identified V3 host with the source recipe's rune children and effects.
    /// The saved ID is a wire input in a different namespace from the source recipe ID.
    /// Known mappings are checked here. For other recipes the caller must establish that binding.
    /// A preconfigured socket count must match the recipe exactly.
    pub fn generated_runeword_template(
        self,
        source_id: u32,
        saved_id: u16,
        roll: &AffixRoll,
    ) -> Result<Self, AffixGenerationError> {
        if let Some((_, reason)) = RUNEWORD_CREATION_REJECTIONS
            .iter()
            .find(|(id, _)| *id == source_id)
        {
            return Err(error("rejected_runeword_template", *reason));
        }
        let source = RUNEWORD_CREATION_TEMPLATES
            .iter()
            .find(|row| row.id == source_id)
            .ok_or_else(|| error("unknown_runeword_template", source_id.to_string()))?;
        if policy::RUNEWORD_SAVED_ID_WITNESSES
            .iter()
            .any(|&(template, wire)| (template == source_id) != (wire == saved_id))
        {
            return Err(error(
                "runeword_saved_id_mismatch",
                format!("{source_id}:{saved_id}"),
            ));
        }
        let types = self.affix_creation_context()?;
        let item = &self.item;
        if item.header.quality != Some(ItemQuality::Normal)
            || item.runeword_id.is_some()
            || item.runeword_level.is_some()
            || item.unique_id.is_some()
            || item.set_list_count != 0
            || !item.stats.set_attributes.is_empty()
            || !item.stats.runeword_attributes.is_empty()
            || !item.socketed_items.is_empty()
            || item.num_socketed_items != 0
            || item
                .body
                .d2r_v3_auxiliary
                .as_ref()
                .is_some_and(|a| a.filled_sockets != 0 || a.set_property_flags.is_some())
            || (!item.properties_complete && !item.properties.is_empty())
        {
            return Err(error(
                "unsupported_runeword_host",
                "Expected a normal host with empty sockets and no prior bonus owner",
            ));
        }
        if !source.allowed_types.iter().any(|ty| types.contains(ty))
            || source.excluded_types.iter().any(|ty| types.contains(ty))
        {
            return Err(error("ineligible_runeword_host", &item.body.code));
        }
        let count = u8::try_from(source.runes.len())
            .map_err(|_| error("runeword_socket_capacity", source_id.to_string()))?;
        let limit = item.header.level.and_then(|ilvl| {
            socket_policy::v3_socket_limit(item.body.code.trim(), types.clone(), ilvl)
        });
        if count == 0
            || limit.is_none_or(|max| count > max)
            || item.sockets.is_some_and(|value| value != count)
        {
            return Err(error(
                "runeword_socket_capacity",
                format!("recipe={count}, limit={limit:?}, host={:?}", item.sockets),
            ));
        }
        let children = source
            .runes
            .iter()
            .zip(0..count)
            .map(|(&code, index)| {
                Self::v3_rune_socket_child(code, index, item.header.version)
                    .ok_or_else(|| error("invalid_runeword_ingredient", code))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut output = BTreeMap::new();
        add_effects(
            &mut output,
            source.effects,
            &format!("runeword:{source_id}"),
            roll,
            &types,
            CreationFamily::Runeword,
        )?;
        let mut builder = if item.properties.is_empty() {
            self.properties(finish_properties(BTreeMap::new())?)
                .properties_complete(true)
        } else {
            self
        };
        builder.item.set_sockets(count);
        builder.item.socketed_items = children;
        builder.item.sync_socket_payload();
        Ok(builder.d2r_v3_runeword_data(saved_id, None, finish_properties(output)?))
    }

    /// Builds the compact V3 child record for an admitted rune item code.
    pub(crate) fn v3_rune_socket_child(code: &str, index: u8, version: u8) -> Option<Item> {
        if !type_hierarchy::get_all_item_types(code).contains(&policy::RUNE_ITEM_TYPE) {
            return None;
        }
        Some(
            Self::new()
                .header(ItemHeader {
                    flags: policy::V3_RUNE_SOCKET_CHILD_FLAGS,
                    version,
                    is_compact: true,
                    is_identified: true,
                    ..Default::default()
                })
                .code(format!("{code: <4}"))
                .placement(policy::V3_RUNE_SOCKET_CHILD_MODE, 0, index, 0, 0)
                .d2r_v3_auxiliary(D2rV3AuxiliaryData {
                    save_version: policy::AFFIX_CREATION_SAVE_VERSION,
                    stored_in: Some(0),
                    advanced_stash_quantity: Some(0),
                    ..Default::default()
                })
                .build(),
        )
    }
}
