use super::{
    AffixGenerationError, AffixRoll, ItemBuilder, ItemQuality, error, finish_properties, policy,
    select_slot_value,
};
use crate::data::DataRepository;
use crate::data::generated::layout_policy::{
    D2rV3ExtendedPayloadWidths, D2rV3ItemHeaderFlags, ItemPayloadFieldWidths,
    LEGACY_PROPERTY_STREAM_POLICY,
};
use crate::data::generated::quality_items::QUALITY_ITEMS;
use crate::data::item_specs::{BaseItemSpec, QualityItem, get_base_item_spec};
use crate::domain::item::builder::BaseDefenseRoll;
use crate::domain::stats::fits_unsigned_save_field;
use crate::engine::durability::maximum_with_modifiers;
use std::collections::BTreeMap;

/// Choices for the physical fields of an authored Superior item.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SuperiorPhysicalRoll {
    pub defense: Option<BaseDefenseRoll>,
    pub current_durability: Option<u32>,
    pub quantity: Option<u32>,
}

fn eligible(source: &QualityItem, types: &[&str]) -> bool {
    let categories = [
        ("shld", source.shield),
        ("boot", source.boots),
        ("glov", source.gloves),
        ("belt", source.belt),
        ("scep", source.scepter),
        ("wand", source.wand),
        ("staf", source.staff),
        ("bow", source.bow),
        ("xbow", source.bow),
        ("armo", source.armor),
        ("weap", source.weapon),
    ];
    categories
        .iter()
        .find(|(kind, _)| types.contains(kind))
        .is_some_and(|(_, allowed)| *allowed)
}

fn effects(
    source: &QualityItem,
    base: &BaseItemSpec,
    types: &[&str],
    roll: &AffixRoll,
) -> Result<BTreeMap<(u32, u32), i32>, AffixGenerationError> {
    let slots = [
        (
            Some(source.mod1_code),
            source.mod1_param,
            source.mod1_min,
            source.mod1_max,
        ),
        (
            source.mod2_code,
            source.mod2_param,
            source.mod2_min,
            source.mod2_max,
        ),
    ];
    if let AffixRoll::Values(values) = roll {
        let count = if source.mod2_code.is_some() { 2 } else { 1 };
        if values.len() != count
            || (1..=count as u32).any(|slot| !values.iter().any(|(id, _)| *id == slot))
        {
            return Err(error("invalid_roll_slots", source.id.to_string()));
        }
    }
    let mut result = BTreeMap::new();
    let mut source_channel_count = 0;
    let (damage_code, _, damage_channels) = policy::ENHANCED_DAMAGE_PROPERTY;
    let (attack_code, attack) = policy::SUPERIOR_ATTACK_RATING;
    let (defense_code, defense) = policy::SUPERIOR_DEFENSE_PERCENT;
    let (durability_code, durability) = policy::SUPERIOR_DURABILITY_PERCENT;
    for (index, (code, param, min, max)) in slots.into_iter().enumerate() {
        let Some(code) = code else {
            continue;
        };
        let ids: &[u32] = match code {
            c if c == damage_code => &damage_channels,
            c if c == attack_code => std::slice::from_ref(&attack),
            c if c == defense_code => std::slice::from_ref(&defense),
            c if c == durability_code => std::slice::from_ref(&durability),
            _ => return Err(error("unsupported_superior_modifier", code)),
        };
        if min <= 0
            || min > max
            || param != 0
            || ids.iter().any(|id| {
                source
                    .stats
                    .iter()
                    .filter(|s| (s.stat_id, s.param, s.min, s.max) == (*id, 0, min, max))
                    .count()
                    != 1
            })
        {
            return Err(error("invalid_superior_modifier", code));
        }
        source_channel_count += ids.len();
        let value = select_slot_value(roll, (index + 1) as u32, code, min, max)?;
        if code == damage_code {
            let maximum = i32::from(base.max_dmg.max(base.max_dmg2h));
            if maximum == 0 || !types.contains(&"weap") {
                return Err(error("unsupported_superior_weapon_damage", base.code));
            }
            if i64::from(value) * i64::from(maximum) / 100 == 0 {
                let [one_handed, two_handed, thrown] = policy::SUPERIOR_FLAT_MAX_DAMAGE;
                if base.max_dmg > 0 {
                    result.insert((one_handed, 0), 1);
                }
                if base.max_dmg2h > 0 {
                    result.insert((two_handed, 0), 1);
                }
                if types.contains(&"thro") {
                    result.insert((thrown, 0), 1);
                }
                continue;
            }
        }
        for &id in ids {
            if result.insert((id, 0), value).is_some() {
                return Err(error("overlapping_superior_modifier", code));
            }
        }
    }
    if source_channel_count != source.stats.len() {
        return Err(error(
            "unaccounted_superior_modifier",
            source.id.to_string(),
        ));
    }
    Ok(result)
}

impl ItemBuilder {
    /// Authors a Superior subtype with its selected source slots and physical fields.
    /// Apply it before AutoMagic, staffmods, or socket children. By default the item is unworn
    /// and stackable items have the base stack size.
    pub fn generated_superior(
        mut self,
        subtype: u8,
        roll: &AffixRoll,
        physical: SuperiorPhysicalRoll,
    ) -> Result<Self, AffixGenerationError> {
        let types = self.affix_creation_context()?;
        let item = &self.item;
        let code = item.body.code.trim();
        let term = (1 << LEGACY_PROPERTY_STREAM_POLICY.stat_id_bits) - 1;
        if item
            .header
            .quality
            .is_some_and(|q| q != ItemQuality::Normal)
            || item.header.is_ethereal
            || item.header.flags & D2rV3ItemHeaderFlags::ETHEREAL != 0
            || item.low_high_graphic_bits.is_some()
            || item.magic_prefix.is_some()
            || item.magic_suffix.is_some()
            || item.unique_id.is_some()
            || item.rare_name_1.is_some()
            || item.rare_name_2.is_some()
            || item.rare_affixes.iter().any(Option::is_some)
            || item.defense.is_some()
            || item.body.defense.is_some()
            || item.current_durability.is_some()
            || item.body.current_durability.is_some()
            || item.max_durability.is_some()
            || item.body.max_durability.is_some()
            || item.quantity.is_some()
            || item.body.quantity.is_some()
            || !item.modules.is_empty()
            || !item.socketed_items.is_empty()
            || item.properties != item.stats.properties
            || item.properties.len() > 1
            || item
                .properties
                .iter()
                .any(|p| p.stat_id != term || p.is_opaque)
        {
            return Err(error("unsupported_superior_base_context", code));
        }
        let source = QUALITY_ITEMS
            .iter()
            .find(|entry| entry.id == u32::from(subtype))
            .filter(|_| u32::from(subtype) < (1 << ItemPayloadFieldWidths::QUALITY_SUBTYPE))
            .ok_or_else(|| error("unknown_superior_subtype", subtype.to_string()))?;
        let template = DataRepository::get_item_template(code)
            .ok_or_else(|| error("unknown_item_code", code))?;
        let base =
            get_base_item_spec(code).ok_or_else(|| error("missing_base_physical_source", code))?;
        if !(template.is_armor || template.is_weapon) || !eligible(source, &types) {
            return Err(error(
                "ineligible_superior_subtype",
                format!("{code}:{subtype}"),
            ));
        }

        let effects = effects(source, base, &types, roll)?;
        let has_enhanced_defense = effects.contains_key(&(policy::SUPERIOR_DEFENSE_PERCENT.1, 0));
        let defense = if template.is_armor {
            let (minimum, maximum) = if has_enhanced_defense {
                let enhanced = u32::from(base.max_ac) + 1;
                (enhanced, enhanced)
            } else {
                (u32::from(base.min_ac), u32::from(base.max_ac))
            };
            let value = physical
                .defense
                .unwrap_or(BaseDefenseRoll::Maximum)
                .within(minimum, maximum)
                .filter(|&value| fits_unsigned_save_field(31, value))
                .ok_or_else(|| error("invalid_superior_defense", code))?;
            Some(value)
        } else if physical.defense.is_some() {
            return Err(error("unexpected_superior_defense", code));
        } else {
            None
        };

        let base_durability = u32::from(base.durability);
        let percent = effects
            .get(&(policy::SUPERIOR_DURABILITY_PERCENT.1, 0))
            .copied();
        let current = if base_durability == 0 {
            if percent.is_some() || physical.current_durability.is_some() {
                return Err(error("missing_superior_durability", code));
            }
            None
        } else {
            let effective =
                maximum_with_modifiers(base_durability, 0, i64::from(percent.unwrap_or(0)))
                    .map_err(|e| error("invalid_superior_durability", e.message()))?;
            let current = physical.current_durability.unwrap_or(effective);
            if current > effective || !fits_unsigned_save_field(72, current) {
                return Err(error(
                    "invalid_superior_durability",
                    format!("{current}/{effective}"),
                ));
            }
            Some(current)
        };
        if !fits_unsigned_save_field(73, base_durability) {
            return Err(error("invalid_superior_base_durability", code));
        }
        let quantity = if template.is_stackable {
            let maximum = template
                .max_stack
                .ok_or_else(|| error("missing_superior_stack_size", code))?;
            let selected = physical.quantity.unwrap_or(maximum);
            if selected > maximum || selected >= (1 << D2rV3ExtendedPayloadWidths::QUANTITY) {
                return Err(error(
                    "invalid_superior_quantity",
                    format!("{selected}/{maximum}"),
                ));
            }
            Some(selected)
        } else if physical.quantity.is_some() {
            return Err(error("unexpected_superior_quantity", code));
        } else {
            None
        };
        let properties = finish_properties(effects)?;
        self.item.set_defense(defense);
        self.item.set_durability(current, Some(base_durability));
        self.item.set_quantity(quantity);
        if let Some(auxiliary) = &mut self.item.body.d2r_v3_auxiliary {
            auxiliary.has_quantity = quantity.is_some();
            auxiliary.alignment_padding = None;
        }
        Ok(self
            .quality(ItemQuality::High)
            .quality_subtype(Some(subtype))
            .properties(properties)
            .properties_complete(true))
    }
}
