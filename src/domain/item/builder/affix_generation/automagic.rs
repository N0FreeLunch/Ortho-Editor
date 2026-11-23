use super::{
    AffixCreationModifier, AffixGenerationError, AffixParameter, AffixRoll, CreationFamily,
    ItemBuilder, ItemQuality, add_effects, encoded_property, error, finish_properties,
    modifier_value, policy, select_value, template_effects,
};
use crate::data::generated::automagic_construction::AUTOMAGIC_CREATION_EFFECTS;
use crate::data::generated::intrinsics::{AUTO_MAGIC_SOURCES, ITEM_INTRINSIC_SOURCES};
use crate::data::generated::layout_policy::{
    D2R_V3_PAIRED_STAT_IDS, ItemPayloadFieldWidths, LEGACY_PROPERTY_STREAM_POLICY,
};
use std::collections::BTreeMap;

pub(super) fn apply_special(
    output: &mut BTreeMap<(u32, u32), i32>,
    modifier: &AffixCreationModifier,
    roll: &AffixRoll,
) -> Result<bool, AffixGenerationError> {
    let (code, opcode, stat_id) = policy::AUTOMAGIC_SKILL_TAB;
    if modifier.code == code {
        let parameter = modifier
            .resolved_parameter
            .ok_or_else(|| error("invalid_automagic_skill_tab", code))?;
        if !template_effects::single_channel(modifier, opcode, stat_id)
            || modifier.stats[0].param != parameter
        {
            return Err(error("invalid_automagic_skill_tab", code));
        }
        let value = modifier_value(modifier, roll)?;
        encoded_property(stat_id, parameter, value)?;
        output.insert((stat_id, parameter), value);
        return Ok(true);
    }
    let (code, channels) = policy::AUTOMAGIC_MAGIC_DAMAGE;
    if modifier.code != code {
        return Ok(false);
    }
    let fail = || error("invalid_automagic_damage_range", code);
    let (Some(minimum), Some(maximum)) = (modifier.source_min, modifier.source_max) else {
        return Err(fail());
    };
    if minimum < 0
        || maximum < minimum
        || modifier.source_param != AffixParameter::Missing
        || modifier.resolved_parameter.is_some()
        || modifier.stats.len() != channels.len()
        || modifier.property_functions.len() != channels.len()
    {
        return Err(fail());
    }
    select_value(modifier, roll, minimum, minimum)?;
    for (index, ((opcode, id), value)) in channels.into_iter().zip([minimum, maximum]).enumerate() {
        let stat = &modifier.stats[index];
        let function = &modifier.property_functions[index];
        if (stat.stat_id, stat.function, stat.param, stat.min, stat.max)
            != (id, Some(opcode), 0, value, value)
            || stat.set_function.is_some_and(|n| n != 0)
            || function.function != Some(opcode)
            || function.value != AffixParameter::Missing
            || function.set_function.is_some_and(|n| n != 0)
        {
            return Err(fail());
        }
        encoded_property(id, 0, value)?;
        output.insert((id, 0), value);
    }
    Ok(true)
}

impl ItemBuilder {
    /// Applies a selected AutoMagic source row and its saved identity after the primary affixes.
    /// A fixed magic-damage slot uses its minimum damage for an explicit roll.
    pub fn generated_automagic(
        mut self,
        source_row_id: u32,
        roll: &AffixRoll,
    ) -> Result<Self, AffixGenerationError> {
        let types = self.affix_augmentation_context()?;
        let code = self.item.body.code.trim();
        if self.item.class_specific_bits.is_some() || self.item.has_class_specific_data {
            return Err(error("automagic_identity_already_present", code));
        }
        let Some(
            quality @ (ItemQuality::Low
            | ItemQuality::Normal
            | ItemQuality::High
            | ItemQuality::Magic
            | ItemQuality::Rare
            | ItemQuality::Crafted),
        ) = self.item.header.quality
        else {
            return Err(error("unsupported_automagic_quality", code));
        };
        let group = ITEM_INTRINSIC_SOURCES
            .iter()
            .find(|entry| entry.code == code)
            .and_then(|entry| entry.auto_group)
            .ok_or_else(|| error("ineligible_automagic_base", code))?;
        let source = AUTO_MAGIC_SOURCES
            .iter()
            .find(|entry| entry.source_row_id == source_row_id)
            .ok_or_else(|| error("unknown_automagic_recipe", source_row_id.to_string()))?;
        let affix = &source.affix;
        if affix.group != group
            || !affix.spawnable
            || source.class_code.is_some()
            || (matches!(quality, ItemQuality::Rare | ItemQuality::Crafted) && !affix.is_rare)
            || (!affix.include_types.is_empty()
                && !affix.include_types.iter().any(|t| types.contains(t)))
            || affix.exclude_types.iter().any(|t| types.contains(t))
        {
            return Err(error(
                "ineligible_automagic_recipe",
                format!("{code}:{source_row_id}"),
            ));
        }
        if source.saved_id == 0
            || u32::from(source.saved_id) >= (1 << ItemPayloadFieldWidths::CLASS_DATA)
        {
            return Err(error(
                "invalid_automagic_saved_id",
                source.saved_id.to_string(),
            ));
        }
        let modifiers = AUTOMAGIC_CREATION_EFFECTS
            .iter()
            .find(|(id, _)| *id == source_row_id)
            .map(|(_, effects)| *effects)
            .ok_or_else(|| error("unresolved_automagic_recipe", source_row_id.to_string()))?;
        let mut effects = BTreeMap::new();
        add_effects(
            &mut effects,
            modifiers,
            affix.name,
            roll,
            &types,
            CreationFamily::AutoMagic,
        )?;
        for &(first, companions) in D2R_V3_PAIRED_STAT_IDS {
            let count = std::iter::once(&first)
                .chain(companions)
                .filter(|&&id| effects.contains_key(&(id, 0)))
                .count();
            if count != 0 && count != companions.len() + 1 {
                return Err(error("incomplete_automagic_group", first.to_string()));
            }
            if count != 0 && self.item.header.mode == 1 && types.contains(&"armo") {
                return Err(error(
                    "unsupported_automagic_equipped_group",
                    first.to_string(),
                ));
            }
        }

        let current = &self.item.properties;
        let properties = if current.is_empty() && self.item.stats.properties.is_empty() {
            finish_properties(effects)?
        } else {
            let terminal = (1 << LEGACY_PROPERTY_STREAM_POLICY.stat_id_bits) - 1;
            let valid = current.split_last().is_some_and(|(last, primary)| {
                last.stat_id == terminal
                    && primary
                        .iter()
                        .all(|p| p.stat_id < terminal && p.is_verified() && !p.is_opaque)
            });
            if !valid || !self.item.properties_complete || *current != self.item.stats.properties {
                return Err(error("invalid_automagic_primary_list", code));
            }
            if current
                .iter()
                .any(|p| effects.contains_key(&(p.stat_id, p.param)))
            {
                return Err(error("overlapping_automagic_primary", code));
            }
            let mut combined = current.clone();
            for ((id, param), value) in effects {
                let position = combined
                    .iter()
                    .position(|p| (p.stat_id, p.param) > (id, param))
                    .ok_or_else(|| error("invalid_automagic_primary_list", code))?;
                combined.insert(position, encoded_property(id, param, value)?);
            }
            combined
        };
        self.item.has_class_specific_data = true;
        self.item.class_specific_bits = Some(source.saved_id);
        if let Some(auxiliary) = &mut self.item.body.d2r_v3_auxiliary {
            auxiliary.alignment_padding = None;
        }
        Ok(self.properties(properties).properties_complete(true))
    }
}
