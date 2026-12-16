//! Source operands whose saved values use multiple channels or packed parameters.

use super::{
    AffixCreationModifier, AffixGenerationError, AffixParameter, AffixRoll, CreationFamily,
    add_fixed_damage, add_fixed_damage_values, encoded_property, error, policy, select_value,
};
use crate::data::DataRepository;
use crate::data::generated::layout_policy::D2R_V3_PAIRED_STAT_IDS;
use crate::data::generated::skills::SKILLS;
use crate::data::item_specs::get_base_item_spec;
use crate::data::item_types::THROWABLE_ITEM_TYPES;
use crate::domain::stats::semantics::{
    CHARGED_SKILL_STAT_ID, SKILL_LEVEL_MAX, SKILL_LEVEL_MIN, encode_skill_charges_value,
    encode_skill_param,
};
use crate::domain::stats::{ItemProperty, stat_save_bits};
use std::collections::BTreeMap;

pub(super) fn single_channel(modifier: &AffixCreationModifier, opcode: u32, id: u32) -> bool {
    matches!(modifier.property_functions, [source] if source.slot == 1
        && source.function == Some(opcode)
        && source.set_function.is_none_or(|set| set == 0)
        && source.value == AffixParameter::Missing)
        && matches!(modifier.stats, [stat] if stat.stat_id == id
            && stat.function == Some(opcode)
            && stat.set_function.is_none_or(|set| set == 0))
}

fn validate_flat_damage_source(
    modifier: &AffixCreationModifier,
    opcode: u32,
    primary: u32,
) -> Result<(), AffixGenerationError> {
    let invalid = || error("unsupported_damage_shape", modifier.code);
    let (min, max) = modifier
        .source_min
        .zip(modifier.source_max)
        .ok_or_else(invalid)?;
    if min <= 0
        || min > max
        || modifier.source_param != AffixParameter::Missing
        || modifier.resolved_parameter.is_some()
        || !single_channel(modifier, opcode, primary)
        || modifier.property_functions[0].stat_name.is_some()
        || (
            modifier.stats[0].min,
            modifier.stats[0].max,
            modifier.stats[0].param,
        ) != (min, max, 0)
    {
        return Err(invalid());
    }
    Ok(())
}

pub(super) fn apply_unique_explicit_damage(
    output: &mut BTreeMap<(u32, u32), i32>,
    modifiers: &[AffixCreationModifier],
    roll: &AffixRoll,
) -> Result<Vec<u32>, AffixGenerationError> {
    let mut pending = BTreeMap::new();
    let mut consumed = Vec::new();
    for (group, channels, incomplete) in [
        (
            policy::FIRE_DAMAGE_PROPERTY_CODE,
            policy::FIRE_DAMAGE_CHANNELS.as_slice(),
            "incomplete_explicit_damage_pair",
        ),
        (
            policy::LIGHTNING_DAMAGE_PROPERTY_CODE,
            policy::LIGHTNING_DAMAGE_CHANNELS.as_slice(),
            "incomplete_explicit_damage_pair",
        ),
        (
            policy::COLD_DAMAGE_PROPERTY_CODE,
            policy::COLD_DAMAGE_CHANNELS.as_slice(),
            "incomplete_explicit_damage_group",
        ),
        (
            policy::POISON_DAMAGE_PROPERTY_CODE,
            policy::POISON_DAMAGE_CHANNELS.as_slice(),
            "incomplete_explicit_damage_group",
        ),
    ] {
        let sources: Vec<_> = modifiers
            .iter()
            .filter_map(|modifier| {
                let mapping = crate::data::property_map::PROPERTY_MAP
                    .iter()
                    .find(|mapping| mapping.code == modifier.code)?;
                let [mapped] = mapping.stats else {
                    return None;
                };
                let index = channels.iter().position(|&(_, id)| id == mapped.stat_id)?;
                Some((index, modifier, mapped.stat_name))
            })
            .collect();
        if sources.is_empty() {
            continue;
        }
        let invalid = || error("unsupported_explicit_damage_shape", group);
        if sources.len() != channels.len() {
            return Err(error(incomplete, group));
        }
        let mut values = Vec::new();
        let mut slots = Vec::new();
        for (index, &(_, id)) in channels.iter().enumerate() {
            let matching: Vec<_> = sources.iter().filter(|source| source.0 == index).collect();
            let [source] = matching.as_slice() else {
                return Err(invalid());
            };
            let (_, modifier, name) = **source;
            let (minimum, maximum) = modifier
                .source_min
                .zip(modifier.source_max)
                .ok_or_else(invalid)?;
            if !single_channel(modifier, 1, id)
                || modifier.source_param != AffixParameter::Missing
                || modifier.resolved_parameter.is_some()
                || minimum < 0
                || maximum < minimum
                || (group == policy::POISON_DAMAGE_PROPERTY_CODE
                    && index == channels.len() - 1
                    && minimum == 0)
                || (
                    modifier.stats[0].min,
                    modifier.stats[0].max,
                    modifier.stats[0].param,
                ) != (minimum, maximum, 0)
                || modifier.property_functions[0].stat_name != Some(name)
                || crate::domain::stats::stat_cost(id).is_none_or(|cost| cost.name != name)
                || slots.contains(&modifier.slot)
                || consumed.contains(&modifier.slot)
            {
                return Err(invalid());
            }
            let value = select_value(modifier, roll, minimum, maximum)?;
            encoded_property(id, 0, value)?;
            if output.contains_key(&(id, 0)) || pending.contains_key(&(id, 0)) {
                return Err(error("overlapping_explicit_damage", group));
            }
            values.push((id, value));
            slots.push(modifier.slot);
        }
        if values[0].1 > values[1].1 {
            return Err(error("invalid_explicit_damage_range", group));
        }
        pending.extend(values.into_iter().map(|(id, value)| ((id, 0), value)));
        consumed.extend(slots);
    }
    output.extend(pending);
    Ok(consumed)
}

pub(super) fn flat_minimum_damage_channels(
    modifier: &AffixCreationModifier,
    item_code: &str,
) -> Result<Vec<u32>, AffixGenerationError> {
    let [primary, secondary, thrown, ..] = policy::JEWEL_MINIMUM_DAMAGE_STATS else {
        return Err(error("unsupported_damage_shape", modifier.code));
    };
    validate_flat_damage_source(modifier, policy::JEWEL_MINIMUM_DAMAGE_FUNCTION, *primary)?;
    let item_code = item_code.trim();
    let template = DataRepository::get_item_template(item_code)
        .ok_or_else(|| error("unknown_item_code", item_code))?;
    if !template.is_weapon {
        return Ok(policy::JEWEL_MINIMUM_DAMAGE_STATS.to_vec());
    }
    let unsupported = || error("unsupported_minimum_damage_host", item_code);
    let item_type = template.item_type.ok_or_else(unsupported)?;
    let base = get_base_item_spec(item_code).ok_or_else(unsupported)?;
    let throwable = THROWABLE_ITEM_TYPES.binary_search(&item_type).is_ok();
    if (base.min_dmg == 0 && base.min_dmg2h == 0) || (throwable && base.min_dmg2h > 0) {
        return Err(unsupported());
    }
    let mut channels = Vec::new();
    channels.extend((base.min_dmg > 0).then_some(*primary));
    channels.extend((base.min_dmg2h > 0).then_some(*secondary));
    channels.extend(throwable.then_some(*thrown));
    Ok(channels)
}

pub(super) fn flat_maximum_damage_channels(
    modifier: &AffixCreationModifier,
    item_code: &str,
) -> Result<Vec<u32>, AffixGenerationError> {
    let (_, opcode, stats) = policy::FLAT_MAXIMUM_DAMAGE_PROPERTY;
    validate_flat_damage_source(modifier, opcode, stats[0])?;
    let item_code = item_code.trim();
    let template = DataRepository::get_item_template(item_code)
        .ok_or_else(|| error("unknown_item_code", item_code))?;
    if !template.is_weapon {
        return Ok(stats.to_vec());
    }
    let base = get_base_item_spec(item_code)
        .ok_or_else(|| error("unknown_base_damage_channels", item_code))?;
    let primary_type = template
        .item_type
        .ok_or_else(|| error("unknown_base_damage_channels", item_code))?;
    let include = [
        base.max_dmg > 0 || base.max_dmg2h == 0,
        base.max_dmg2h > 0 || base.max_dmg == 0,
        THROWABLE_ITEM_TYPES.binary_search(&primary_type).is_ok(),
    ];
    Ok(stats
        .into_iter()
        .zip(include)
        .filter_map(|(id, present)| present.then_some(id))
        .collect())
}

pub(super) fn reserved_channel(id: u32) -> bool {
    D2R_V3_PAIRED_STAT_IDS
        .iter()
        .any(|&(first, companions)| first == id || companions.contains(&id))
        || policy::FIXED_TRIGGER_CHANNELS
            .iter()
            .any(|&(_, stat)| stat == id)
}

pub(super) fn socket_capacity(
    modifier: &AffixCreationModifier,
    roll: &AffixRoll,
    family: CreationFamily<'_>,
) -> Result<u8, AffixGenerationError> {
    let (_, opcode, id) = policy::UNIQUE_SOCKET_PROPERTY;
    let invalid = || error("unsupported_socket_operands", modifier.code);
    if !single_channel(modifier, opcode, id)
        || (matches!(family, CreationFamily::Unique | CreationFamily::Set)
            && crate::domain::stats::stat_cost(id)
                .is_none_or(|cost| modifier.property_functions[0].stat_name != Some(cost.name)))
    {
        return Err(invalid());
    }
    let stat = &modifier.stats[0];
    let (min, max) = match (
        modifier.source_min,
        modifier.source_max,
        modifier.source_param,
        modifier.resolved_parameter,
    ) {
        (
            Some(min),
            Some(max),
            AffixParameter::Missing | AffixParameter::Integer(0),
            None | Some(0),
        ) if min > 0 && min <= max && (stat.min, stat.max, stat.param) == (min, max, 0) => {
            (min, max)
        }
        (None, None, AffixParameter::Integer(layer), Some(param))
            if matches!(
                family,
                CreationFamily::Affix { .. } | CreationFamily::Set | CreationFamily::Unique
            ) && layer == i64::from(param)
                && param > 0
                && (stat.min, stat.max, stat.param) == (0, 0, param) =>
        {
            let value = i32::try_from(param).map_err(|_| invalid())?;
            (value, value)
        }
        _ => return Err(invalid()),
    };
    let capacity = u8::try_from(select_value(modifier, roll, min, max)?).map_err(|_| invalid())?;
    let width = stat_save_bits(id).ok_or_else(invalid)?;
    if u32::from(capacity).checked_shr(width).unwrap_or(0) != 0 {
        return Err(invalid());
    }
    Ok(capacity)
}

pub(super) fn apply_class_skill(
    output: &mut BTreeMap<(u32, u32), i32>,
    modifier: &AffixCreationModifier,
    roll: &AffixRoll,
) -> Result<bool, AffixGenerationError> {
    let Some(property) = class_skill_property(modifier, roll)? else {
        return Ok(false);
    };
    let key = (property.stat_id, property.param);
    if output.contains_key(&key) {
        return Err(error("overlapping_class_skill", modifier.code));
    }
    output.insert(key, property.value);
    Ok(true)
}

/// Encodes function21 using the target and fixed parameter defined by the property.
pub(super) fn class_skill_property(
    modifier: &AffixCreationModifier,
    roll: &AffixRoll,
) -> Result<Option<ItemProperty>, AffixGenerationError> {
    let (opcode, _) = policy::CLASS_SKILL_PROPERTY;
    if !modifier
        .property_functions
        .iter()
        .any(|source| source.function == Some(opcode))
    {
        return Ok(None);
    }
    let invalid = || error("invalid_class_skill_operands", modifier.code);
    let [source] = modifier.property_functions else {
        return Err(invalid());
    };
    let mapping = crate::data::property_map::PROPERTY_MAP
        .iter()
        .find(|mapping| mapping.code == modifier.code)
        .ok_or_else(invalid)?;
    let [mapped] = mapping.stats else {
        return Err(invalid());
    };
    let cost = crate::domain::stats::stat_cost(mapped.stat_id).ok_or_else(invalid)?;
    if cost.save_param_bits == 0
        || cost.name != mapped.stat_name
        || source.stat_name != Some(mapped.stat_name)
    {
        return Err(invalid());
    }
    let (Some(min), Some(max), AffixParameter::Integer(parameter)) =
        (modifier.source_min, modifier.source_max, source.value)
    else {
        return Err(invalid());
    };
    let parameter = u32::try_from(parameter).map_err(|_| invalid())?;
    if min < 1
        || min > max
        || !matches!(
            (&modifier.source_param, modifier.resolved_parameter),
            (AffixParameter::Missing, None) | (AffixParameter::Integer(0), Some(0))
        )
        || source.slot != 1
        || source.set_function.is_some_and(|set| set != 0)
        || !matches!(modifier.stats,[stat] if (stat.stat_id,stat.function,stat.param,stat.min,stat.max)==(mapped.stat_id,Some(opcode),0,min,max) && stat.set_function.is_none_or(|set|set==0))
    {
        return Err(invalid());
    }
    encoded_property(
        mapped.stat_id,
        parameter,
        select_value(modifier, roll, min, max)?,
    )
    .map(Some)
}

fn selected_key_skill_property(
    modifier: &AffixCreationModifier,
    roll: &AffixRoll,
) -> Result<Option<ItemProperty>, AffixGenerationError> {
    let Some(role) = policy::SELECTED_KEY_SKILL_PROPERTIES
        .iter()
        .find(|role| role.code == modifier.code)
    else {
        return Ok(None);
    };
    let invalid = || error("invalid_selected_key_operands", modifier.code);
    let [source] = modifier.property_functions else {
        return Err(invalid());
    };
    let [stat] = modifier.stats else {
        return Err(invalid());
    };
    let mapping = crate::data::property_map::PROPERTY_MAP
        .iter()
        .find(|m| m.code == role.code)
        .ok_or_else(invalid)?;
    let [mapped] = mapping.stats else {
        return Err(invalid());
    };
    let cost = crate::domain::stats::stat_cost(role.stat_id).ok_or_else(invalid)?;
    let (Some(minimum), Some(maximum)) = (modifier.source_min, modifier.source_max) else {
        return Err(invalid());
    };
    let (bonus, retained_param) = match role.bonus_source {
        policy::SelectedKeyBonusSource::ModifierParameter => {
            let (AffixParameter::Integer(value), Some(resolved), AffixParameter::Missing) = (
                modifier.source_param,
                modifier.resolved_parameter,
                source.value,
            ) else {
                return Err(invalid());
            };
            if value != i64::from(resolved) {
                return Err(invalid());
            }
            (i32::try_from(value).map_err(|_| invalid())?, resolved)
        }
        policy::SelectedKeyBonusSource::PropertyValue => {
            let (AffixParameter::Missing, None, AffixParameter::Integer(value)) = (
                modifier.source_param,
                modifier.resolved_parameter,
                source.value,
            ) else {
                return Err(invalid());
            };
            (i32::try_from(value).map_err(|_| invalid())?, 0)
        }
    };
    if minimum < 0
        || maximum < minimum
        || bonus <= 0
        || source.slot != 1
        || source.function != Some(role.function)
        || source.set_function.is_some_and(|set| set != 0)
        || source.stat_name != Some(cost.name)
        || (mapped.stat_id, mapped.stat_name) != (role.stat_id, cost.name)
        || (stat.stat_id, stat.function, stat.min, stat.max, stat.param)
            != (
                role.stat_id,
                Some(role.function),
                minimum,
                maximum,
                retained_param,
            )
        || stat.set_function.is_some_and(|set| set != 0)
    {
        return Err(invalid());
    }
    // Source bounds select saved keys; they are not a range for the bonus.
    encoded_property(role.stat_id, minimum as u32, bonus)?;
    encoded_property(role.stat_id, maximum as u32, bonus)?;
    if !(minimum..=maximum).all(|key| match role.key_domain {
        policy::SelectedSkillKeyDomain::Skill => SKILLS.iter().any(|skill| skill.id == key as u32),
        policy::SelectedSkillKeyDomain::CharacterClass => crate::data::char_stats::CHAR_STATS
            .get(key as usize)
            .is_some(),
    }) {
        return Err(invalid());
    }
    let key = select_value(modifier, roll, minimum, maximum)? as u32;
    encoded_property(role.stat_id, key, bonus).map(Some)
}

pub(super) fn registered_skill_bonus_property(
    modifier: &AffixCreationModifier,
    roll: &AffixRoll,
) -> Result<Option<ItemProperty>, AffixGenerationError> {
    if let Some(property) = selected_key_skill_property(modifier, roll)? {
        return Ok(Some(property));
    }
    let opcode = policy::SINGLE_SKILL_PROPERTY.1;
    if !modifier
        .property_functions
        .iter()
        .any(|f| f.function == Some(opcode))
    {
        return Ok(None);
    }
    let Some(mapping) = crate::data::property_map::PROPERTY_MAP
        .iter()
        .find(|m| m.code == modifier.code)
    else {
        return Ok(None);
    };
    let [mapped] = mapping.stats else {
        return Ok(None);
    };
    if [
        policy::SINGLE_SKILL_PROPERTY.2,
        policy::RUNEWORD_AURA_PROPERTY.2,
    ]
    .contains(&mapped.stat_id)
    {
        return Ok(None);
    }
    let invalid = || error("invalid_skill_operands", modifier.code);
    let cost = crate::domain::stats::stat_cost(mapped.stat_id).ok_or_else(invalid)?;
    let single_cost =
        crate::domain::stats::stat_cost(policy::SINGLE_SKILL_PROPERTY.2).ok_or_else(invalid)?;
    if cost.save_param_bits == 0 || cost.save_param_bits != single_cost.save_param_bits {
        return Ok(None);
    }
    let (Some(min), Some(max), Some(skill)) = (
        modifier.source_min,
        modifier.source_max,
        modifier.resolved_parameter,
    ) else {
        return Err(invalid());
    };
    let source_matches = match modifier.source_param {
        AffixParameter::Integer(value) => value == i64::from(skill),
        AffixParameter::Text(value) => !value.trim().is_empty(),
        AffixParameter::Missing => false,
    };
    if min < 1
        || min > max
        || !source_matches
        || !single_channel(modifier, opcode, mapped.stat_id)
        || modifier.property_functions[0].stat_name != Some(mapped.stat_name)
        || cost.name != mapped.stat_name
        || (
            modifier.stats[0].min,
            modifier.stats[0].max,
            modifier.stats[0].param,
        ) != (min, max, skill)
        || !SKILLS.iter().any(|s| s.id == skill)
    {
        return Err(invalid());
    }
    encoded_property(
        mapped.stat_id,
        skill,
        select_value(modifier, roll, min, max)?,
    )
    .map(Some)
}

fn apply_registered_skill_bonus(
    output: &mut BTreeMap<(u32, u32), i32>,
    modifier: &AffixCreationModifier,
    roll: &AffixRoll,
) -> Result<bool, AffixGenerationError> {
    let Some(property) = registered_skill_bonus_property(modifier, roll)? else {
        return Ok(false);
    };
    let key = (property.stat_id, property.param);
    if output.contains_key(&key) {
        return Err(error("overlapping_skill_effect", modifier.code));
    }
    output.insert(key, property.value);
    Ok(true)
}

pub(super) fn apply_parameterized_skill(
    output: &mut BTreeMap<(u32, u32), i32>,
    modifier: &AffixCreationModifier,
    roll: &AffixRoll,
    family: CreationFamily<'_>,
) -> Result<bool, AffixGenerationError> {
    let (code, opcode, id) = match modifier.code {
        code if code == policy::SKILL_TAB_PROPERTY.0 => policy::SKILL_TAB_PROPERTY,
        code if code == policy::SINGLE_SKILL_PROPERTY.0
            && matches!(family, CreationFamily::Unique | CreationFamily::Set) =>
        {
            policy::SINGLE_SKILL_PROPERTY
        }
        _ => return apply_registered_skill_bonus(output, modifier, roll),
    };
    let invalid = || error("invalid_skill_operands", code);
    let (Some(min), Some(max), Some(source_param)) = (
        modifier.source_min,
        modifier.source_max,
        modifier.resolved_parameter,
    ) else {
        return Err(invalid());
    };
    let template_single_skill = matches!(family, CreationFamily::Unique | CreationFamily::Set)
        && id == policy::SINGLE_SKILL_PROPERTY.2;
    let source_matches = modifier.source_param == AffixParameter::Integer(i64::from(source_param))
        || (template_single_skill
            && matches!(modifier.source_param, AffixParameter::Text(name) if !name.trim().is_empty()));
    if !(1..=max).contains(&min)
        || !source_matches
        || !single_channel(modifier, opcode, id)
        || (template_single_skill
            && crate::domain::stats::stat_cost(id)
                .is_none_or(|cost| modifier.property_functions[0].stat_name != Some(cost.name)))
        || (
            modifier.stats[0].min,
            modifier.stats[0].max,
            modifier.stats[0].param,
        ) != (min, max, source_param)
        || (id == policy::SINGLE_SKILL_PROPERTY.2
            && !SKILLS
                .iter()
                .any(|skill| skill.id == source_param && !skill.charclass.is_empty()))
    {
        return Err(invalid());
    }
    let param = if id == policy::SKILL_TAB_PROPERTY.2 {
        policy::v3_skill_tab_parameter(source_param).ok_or_else(invalid)?
    } else {
        source_param
    };
    if output.contains_key(&(id, param)) {
        return Err(error("overlapping_skill_effect", code));
    }
    let bonus = select_value(modifier, roll, min, max)?;
    encoded_property(id, param, bonus)?;
    output.insert((id, param), bonus);
    Ok(true)
}

fn apply_reanimate(
    output: &mut BTreeMap<(u32, u32), i32>,
    modifier: &AffixCreationModifier,
    roll: &AffixRoll,
) -> Result<bool, AffixGenerationError> {
    let (code, opcode, id) = policy::REANIMATE_PROPERTY;
    if modifier.code != code {
        return Ok(false);
    }
    let invalid = || error("invalid_reanimate_operands", code);
    if !single_channel(modifier, opcode, id) {
        return Err(invalid());
    }
    let cost = crate::domain::stats::stat_cost(id).ok_or_else(invalid)?;
    let mapping = crate::data::property_map::PROPERTY_MAP
        .iter()
        .find(|mapping| mapping.code == code)
        .ok_or_else(invalid)?;
    let [mapped] = mapping.stats else {
        return Err(invalid());
    };
    let (Some(min), Some(max), Some(monster)) = (
        modifier.source_min,
        modifier.source_max,
        modifier.resolved_parameter,
    ) else {
        return Err(invalid());
    };
    let stat = &modifier.stats[0];
    if min <= 0
        || min > max
        || modifier.source_param != AffixParameter::Integer(i64::from(monster))
        || (stat.min, stat.max, stat.param) != (min, max, monster)
        || modifier.property_functions[0].stat_name != Some(cost.name)
        || mapped.stat_id != id
        || mapped.stat_name != cost.name
        || cost.save_param_bits == 0
        || !crate::data::monsters::MONSTERS
            .iter()
            .any(|source| source.id == monster)
    {
        return Err(invalid());
    }
    let chance = select_value(modifier, roll, min, max)?;
    encoded_property(id, monster, chance)?;
    if output.contains_key(&(id, monster)) {
        return Err(error("overlapping_reanimate", code));
    }
    output.insert((id, monster), chance);
    Ok(true)
}

pub(super) fn apply_runeword_aura(
    output: &mut BTreeMap<(u32, u32), i32>,
    modifier: &AffixCreationModifier,
    roll: &AffixRoll,
) -> Result<bool, AffixGenerationError> {
    let (code, opcode, stat_id) = policy::RUNEWORD_AURA_PROPERTY;
    if modifier.code != code {
        return Ok(false);
    }
    let invalid = || error("invalid_aura_operands", modifier.code);
    let (Some(min), Some(max), Some(skill)) = (
        modifier.source_min,
        modifier.source_max,
        modifier.resolved_parameter,
    ) else {
        return Err(invalid());
    };
    if !(1..=max).contains(&min)
        || skill == 0
        || !single_channel(modifier, opcode, stat_id)
        || (
            modifier.stats[0].min,
            modifier.stats[0].max,
            modifier.stats[0].param,
        ) != (min, max, skill)
    {
        return Err(invalid());
    }
    if output.contains_key(&(stat_id, skill)) {
        return Err(error("overlapping_aura", modifier.code));
    }
    let level = select_value(modifier, roll, min, max)?;
    encoded_property(stat_id, skill, level)?;
    output.insert((stat_id, skill), level);
    Ok(true)
}

fn apply_elemental_damage(
    output: &mut BTreeMap<(u32, u32), i32>,
    modifier: &AffixCreationModifier,
    roll: &AffixRoll,
) -> Result<bool, AffixGenerationError> {
    let (code, channels, overlap_error) = if modifier
        .code
        .eq_ignore_ascii_case(policy::ELEMENTAL_DAMAGE_PROPERTY_CODE)
    {
        (
            policy::ELEMENTAL_DAMAGE_PROPERTY_CODE,
            policy::ELEMENTAL_DAMAGE_CHANNELS.as_slice(),
            "overlapping_elemental_damage",
        )
    } else if modifier
        .code
        .eq_ignore_ascii_case(policy::COLD_DAMAGE_PROPERTY_CODE)
        && matches!(
            (modifier.source_param, modifier.resolved_parameter),
            (AffixParameter::Missing, None)
        )
    {
        (
            policy::COLD_DAMAGE_PROPERTY_CODE,
            policy::COLD_DAMAGE_CHANNELS.as_slice(),
            "overlapping_cold_damage",
        )
    } else {
        return Ok(false);
    };
    let invalid = || error("unsupported_damage_shape", modifier.code);
    let (Some(minimum), Some(maximum)) = (modifier.source_min, modifier.source_max) else {
        return Err(invalid());
    };
    if minimum < 0 || maximum < minimum {
        return Err(invalid());
    }
    let (duration_min, duration_max, duration_rolls) =
        match (modifier.source_param, modifier.resolved_parameter) {
            (AffixParameter::Integer(value), Some(resolved))
                if value > 0 && value == i64::from(resolved) =>
            {
                let duration = i32::try_from(value).map_err(|_| invalid())?;
                (duration, duration, false)
            }
            (AffixParameter::Missing, None) if minimum > 0 => (minimum, maximum, true),
            _ => return Err(invalid()),
        };
    let mapping = crate::data::property_map::PROPERTY_MAP
        .iter()
        .find(|mapping| mapping.code == code)
        .ok_or_else(invalid)?;
    if modifier.stats.len() != channels.len()
        || modifier.property_functions.len() != channels.len()
        || mapping.stats.len() != channels.len()
    {
        return Err(invalid());
    }
    // Fixed channel tuples retain the existing minimum-operand roll contract.
    // A missing duration parameter instead selects the function-17 source range.
    let selected = if duration_rolls {
        select_value(modifier, roll, duration_min, duration_max)?
    } else {
        select_value(modifier, roll, minimum, minimum)?;
        duration_min
    };
    let mut pending = BTreeMap::new();
    for (index, &(opcode, id)) in channels.iter().enumerate() {
        let (low, high, value) = match opcode {
            15 => (minimum, minimum, minimum),
            16 => (maximum, maximum, maximum),
            17 => (duration_min, duration_max, selected),
            _ => return Err(invalid()),
        };
        let source = &modifier.property_functions[index];
        let stat = &modifier.stats[index];
        let mapped = &mapping.stats[index];
        let cost = crate::domain::stats::stat_cost(id).ok_or_else(invalid)?;
        if source.slot != index as u32 + 1
            || source.function != Some(opcode)
            || source.set_function.is_some_and(|set| set != 0)
            || source.value != AffixParameter::Missing
            || source.stat_name != Some(cost.name)
            || stat.function != Some(opcode)
            || stat.set_function.is_some_and(|set| set != 0)
            || (stat.stat_id, stat.param, stat.min, stat.max) != (id, 0, low, high)
            || (mapped.stat_id, mapped.stat_name) != (id, cost.name)
        {
            return Err(invalid());
        }
        if output.contains_key(&(id, 0)) {
            return Err(error(overlap_error, modifier.code));
        }
        encoded_property(id, 0, value)?;
        if pending.insert((id, 0), value).is_some() {
            return Err(invalid());
        }
    }
    // Validate every group before adding any channel to the caller's output.
    output.extend(pending);
    Ok(true)
}

pub(super) fn apply(
    output: &mut BTreeMap<(u32, u32), i32>,
    modifier: &AffixCreationModifier,
    roll: &AffixRoll,
) -> Result<bool, AffixGenerationError> {
    if apply_elemental_damage(output, modifier, roll)? {
        return Ok(true);
    }
    if apply_reanimate(output, modifier, roll)? {
        return Ok(true);
    }
    let enhanced_damage_code = policy::ENHANCED_DAMAGE_PROPERTY.0;
    if modifier
        .code
        .eq_ignore_ascii_case(policy::COLD_DAMAGE_PROPERTY_CODE)
    {
        add_fixed_damage(
            output,
            modifier,
            roll,
            policy::COLD_DAMAGE_CHANNELS,
            "overlapping_cold_damage",
        )?;
    } else if let Some((_, channels, overlap_error)) = [
        (
            policy::FIRE_DAMAGE_PROPERTY_CODE,
            policy::FIRE_DAMAGE_CHANNELS,
            "overlapping_fire_damage",
        ),
        (
            policy::NORMAL_DAMAGE_PROPERTY_CODE,
            policy::NORMAL_DAMAGE_CHANNELS,
            "overlapping_normal_damage",
        ),
        (
            policy::LIGHTNING_DAMAGE_PROPERTY_CODE,
            policy::LIGHTNING_DAMAGE_CHANNELS,
            "overlapping_lightning_damage",
        ),
        (
            policy::AUTOMAGIC_MAGIC_DAMAGE.0,
            policy::AUTOMAGIC_MAGIC_DAMAGE.1,
            "overlapping_magic_damage",
        ),
    ]
    .into_iter()
    .find(|&(code, _, _)| modifier.code.eq_ignore_ascii_case(code))
    {
        let Some((minimum, maximum)) = modifier
            .source_min
            .zip(modifier.source_max)
            .filter(|&(min, max)| 0 <= min && min <= max)
        else {
            return Err(error("unsupported_damage_shape", modifier.code));
        };
        if modifier.source_param != AffixParameter::Missing || modifier.resolved_parameter.is_some()
        {
            return Err(error("unsupported_damage_shape", modifier.code));
        }
        add_fixed_damage_values(
            output,
            modifier,
            roll,
            &channels,
            &[minimum, maximum],
            overlap_error,
        )?;
    } else if modifier.code.eq_ignore_ascii_case(enhanced_damage_code) {
        add_enhanced_damage(output, modifier, roll, false)?;
    } else {
        return apply_trigger(output, modifier, roll);
    }
    Ok(true)
}

pub(super) fn apply_trigger(
    output: &mut BTreeMap<(u32, u32), i32>,
    modifier: &AffixCreationModifier,
    roll: &AffixRoll,
) -> Result<bool, AffixGenerationError> {
    let Some(property) = trigger_property(modifier, roll)? else {
        return Ok(false);
    };
    let key = (property.stat_id, property.param);
    if output.contains_key(&key) {
        return Err(error("overlapping_trigger", modifier.code));
    }
    output.insert(key, property.value);
    Ok(true)
}

pub(super) fn apply_charged_skill(
    output: &mut BTreeMap<(u32, u32), i32>,
    modifier: &AffixCreationModifier,
    roll: &AffixRoll,
    item_level: Option<u8>,
) -> Result<bool, AffixGenerationError> {
    let Some(property) = charged_skill_property(modifier, roll, item_level)? else {
        return Ok(false);
    };
    let key = (property.stat_id, property.param);
    if output.contains_key(&key) {
        return Err(error("overlapping_charged_skill", modifier.code));
    }
    output.insert(key, property.value);
    Ok(true)
}

pub(super) fn charged_skill_property(
    modifier: &AffixCreationModifier,
    roll: &AffixRoll,
    item_level: Option<u8>,
) -> Result<Option<ItemProperty>, AffixGenerationError> {
    let (code, opcode) = policy::CHARGED_SKILL_PROPERTY;
    if modifier.code != code {
        return Ok(None);
    }
    let invalid = || error("invalid_charged_skill_operands", modifier.code);
    let (Some(maximum), Some(level), Some(skill)) = (
        modifier.source_min,
        modifier.source_max,
        modifier.resolved_parameter,
    ) else {
        return Err(invalid());
    };
    if skill == 0
        || !single_channel(modifier, opcode, CHARGED_SKILL_STAT_ID)
        || (
            modifier.stats[0].min,
            modifier.stats[0].max,
            modifier.stats[0].param,
        ) != (maximum, level, skill)
    {
        return Err(invalid());
    }
    let (minimum, capacity, skill_level) = match (maximum, level) {
        (1..=255, 1..) => (maximum, maximum, level),
        (..=-1, ..=-1) => {
            let ilvl = item_level
                .filter(|value| (1..=99).contains(value))
                .ok_or_else(invalid)?;
            let required = SKILLS
                .iter()
                .find(|row| row.id == skill)
                .ok_or_else(invalid)?
                .reqlevel;
            let required = i64::from(required);
            let step = ((99 - required).max(1) / -i64::from(level)).max(1);
            let skill_level = ((i64::from(ilvl) - required) / step).max(1);
            let base = -i64::from(maximum);
            let capacity = (base + skill_level * base / 8).clamp(1, 255) as i32;
            (capacity / 8 + 1, capacity, skill_level as i32)
        }
        _ => return Err(invalid()),
    };
    let param = encode_skill_param(skill, skill_level as u32).ok_or_else(invalid)?;
    let current = select_value(modifier, roll, minimum, capacity)? as u8;
    let value = encode_skill_charges_value(current, capacity as u8);
    encoded_property(CHARGED_SKILL_STAT_ID, param, value).map(Some)
}

pub(super) fn add_enhanced_damage(
    output: &mut BTreeMap<(u32, u32), i32>,
    modifier: &AffixCreationModifier,
    roll: &AffixRoll,
    selected_affix: bool,
) -> Result<(), AffixGenerationError> {
    let (min, max) = enhanced_damage_bounds(modifier, selected_affix)?;
    let value = select_value(modifier, roll, min, max)?;
    write_enhanced_damage(output, value)
}

pub(super) fn enhanced_damage_bounds(
    modifier: &AffixCreationModifier,
    selected_affix: bool,
) -> Result<(i32, i32), AffixGenerationError> {
    let (_, opcode, channels) = policy::ENHANCED_DAMAGE_PROPERTY;
    let invalid = || error("unsupported_damage_shape", modifier.code);
    let (Some(min), Some(max)) = (modifier.source_min, modifier.source_max) else {
        return Err(invalid());
    };
    // Function 7 leaves the source layer unused; retain its provenance while
    // emitting the existing unparameterized damage pair.
    let source_layer = match (modifier.source_param, modifier.resolved_parameter) {
        (AffixParameter::Missing, None) => 0,
        (AffixParameter::Integer(value), Some(resolved))
            if u32::try_from(value).ok() == Some(resolved)
                && (!selected_affix || resolved == 0) =>
        {
            resolved
        }
        _ => return Err(invalid()),
    };
    if min < 0
        || min > max
        || !matches!(modifier.property_functions, [source] if source.slot == 1
            && source.function == Some(opcode) && source.stat_name.is_none()
            && source.set_function.is_none_or(|set| set == 0) && source.value == AffixParameter::Missing)
        || modifier.stats.len() != channels.len()
        || !modifier.stats.iter().zip(channels).all(|(stat, id)| {
            (stat.stat_id, stat.param, stat.min, stat.max) == (id, source_layer, min, max)
                && stat.function.is_none()
                && stat.set_function.is_none_or(|set| set == 0)
        })
    {
        return Err(invalid());
    }
    Ok((min, max))
}

pub(super) fn enhanced_damage_properties(
    value: i32,
) -> Result<[ItemProperty; 2], AffixGenerationError> {
    let [minimum, maximum] = policy::ENHANCED_DAMAGE_PROPERTY.2;
    Ok([
        encoded_property(minimum, 0, value)?,
        encoded_property(maximum, 0, value)?,
    ])
}

pub(super) fn write_enhanced_damage(
    output: &mut BTreeMap<(u32, u32), i32>,
    value: i32,
) -> Result<(), AffixGenerationError> {
    let (code, _, channels) = policy::ENHANCED_DAMAGE_PROPERTY;
    if output.keys().any(|(id, _)| channels.contains(id)) {
        return Err(error("overlapping_enhanced_damage", code));
    }
    let properties = enhanced_damage_properties(value)?;
    output.extend(
        properties
            .into_iter()
            .map(|p| ((p.stat_id, p.param), p.value)),
    );
    Ok(())
}

pub(super) fn trigger_property(
    modifier: &AffixCreationModifier,
    roll: &AffixRoll,
) -> Result<Option<ItemProperty>, AffixGenerationError> {
    let Some(&(_, id)) = policy::FIXED_TRIGGER_CHANNELS
        .iter()
        .find(|(code, _)| modifier.code.eq_ignore_ascii_case(code))
    else {
        return Ok(None);
    };
    let invalid = || error("invalid_trigger_operands", modifier.code);
    let (Some(chance), Some(level), Some(skill)) = (
        modifier.source_min,
        modifier.source_max,
        modifier.resolved_parameter,
    ) else {
        return Err(invalid());
    };
    if !single_channel(modifier, policy::FIXED_TRIGGER_FUNCTION, id)
        || !(1..=100).contains(&chance)
        || !(level == 0 || (SKILL_LEVEL_MIN..=SKILL_LEVEL_MAX).contains(&level))
        || (
            modifier.stats[0].min,
            modifier.stats[0].max,
            modifier.stats[0].param,
        ) != (chance, level, skill)
    {
        return Err(invalid());
    }
    let effective_level = if level == 0 {
        select_value(modifier, roll, SKILL_LEVEL_MIN, SKILL_LEVEL_MAX)?
    } else {
        select_value(modifier, roll, chance, chance)?;
        level
    };
    let param = encode_skill_param(skill, effective_level as u32).ok_or_else(invalid)?;
    encoded_property(id, param, chance).map(Some)
}

#[cfg(test)]
mod unique_explicit_damage_tests {
    use super::*;
    use crate::data::affix_construction::{AffixCreationStat, AffixPropertyFunction};
    use crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES;
    use d2r_macros::settled_contract_test;

    fn source_pair() -> Vec<AffixCreationModifier> {
        UNIQUE_CREATION_TEMPLATES
            .iter()
            .find(|t| t.id == 126)
            .unwrap()
            .primary[..2]
            .iter()
            .map(|m| AffixCreationModifier {
                slot: m.slot,
                code: m.code,
                source_min: m.source_min,
                source_max: m.source_max,
                source_param: m.source_param,
                resolved_parameter: m.resolved_parameter,
                stats: m.stats,
                property_functions: m.property_functions,
            })
            .collect()
    }
    fn bounds(m: &mut AffixCreationModifier, min: i32, max: i32) {
        let s = &m.stats[0];
        m.stats = Box::leak(
            vec![AffixCreationStat {
                stat_id: s.stat_id,
                min,
                max,
                param: s.param,
                function: s.function,
                set_function: s.set_function,
            }]
            .into_boxed_slice(),
        );
        m.source_min = Some(min);
        m.source_max = Some(max);
    }
    fn assert_rejected(
        output: &mut BTreeMap<(u32, u32), i32>,
        source: &[AffixCreationModifier],
        roll: &AffixRoll,
    ) {
        let before = output.clone();
        assert!(apply_unique_explicit_damage(output, source, roll).is_err());
        assert_eq!(*output, before);
    }

    #[settled_contract_test]
    fn unique_explicit_damage_requires_complete_unique_typed_source_pairs() {
        for scenario in 0..8 {
            let mut source = source_pair();
            match scenario {
                0 => {
                    source.pop();
                }
                1 => {
                    let first = source_pair().remove(0);
                    source[1] = first;
                }
                2 => {
                    source[1].slot = source[0].slot;
                }
                3 => {
                    source[0].source_param = AffixParameter::Integer(0);
                }
                4 => {
                    source[0].resolved_parameter = Some(0);
                }
                5 | 6 => {
                    let f = &source[0].property_functions[0];
                    source[0].property_functions = Box::leak(
                        vec![AffixPropertyFunction {
                            slot: f.slot,
                            function: if scenario == 5 { Some(2) } else { f.function },
                            set_function: f.set_function,
                            stat_name: if scenario == 6 {
                                Some("wrong")
                            } else {
                                f.stat_name
                            },
                            value: f.value,
                        }]
                        .into_boxed_slice(),
                    );
                }
                7 => {
                    source[0].source_min = Some(4);
                }
                _ => unreachable!(),
            }
            assert_rejected(
                &mut BTreeMap::from([((39, 0), 40)]),
                &source,
                &AffixRoll::Minimum,
            );
        }
    }

    #[settled_contract_test]
    fn unique_explicit_damage_checks_selected_ranges_and_existing_output_atomically() {
        let mut source = source_pair();
        bounds(&mut source[0], 1, 30);
        bounds(&mut source[1], 1, 30);
        let mut output = BTreeMap::from([((39, 0), 40)]);
        assert_rejected(
            &mut output,
            &source,
            &AffixRoll::Values(vec![(1, 20), (2, 10)]),
        );
        assert_rejected(
            &mut output,
            &source,
            &AffixRoll::Values(vec![(1, 0), (2, 20)]),
        );
        let first = source[0].stats[0].stat_id;
        output.insert((first, 0), 1);
        assert_rejected(&mut output, &source, &AffixRoll::Minimum);
    }

    #[settled_contract_test]
    fn unique_explicit_damage_retains_unrelated_output_and_skips_grouped_sources() {
        let source = source_pair();
        let mut output = BTreeMap::from([((39, 0), 40)]);
        let slots =
            apply_unique_explicit_damage(&mut output, &source, &AffixRoll::Minimum).unwrap();
        assert_eq!(slots, vec![1, 2]);
        assert_eq!(output.get(&(39, 0)), Some(&40));
        let grouped = UNIQUE_CREATION_TEMPLATES
            .iter()
            .find(|t| t.id == 8)
            .unwrap()
            .primary
            .iter()
            .find(|m| m.code == policy::FIRE_DAMAGE_PROPERTY_CODE)
            .unwrap();
        let before = output.clone();
        assert!(
            apply_unique_explicit_damage(
                &mut output,
                std::slice::from_ref(grouped),
                &AffixRoll::Minimum
            )
            .unwrap()
            .is_empty()
        );
        assert_eq!(output, before);
    }
}

#[cfg(test)]
mod property_parameter_bonus_tests {
    use super::*;
    use crate::data::affix_construction::{
        AFFIX_CREATION_DEFINITIONS, AffixCreationStat, AffixPropertyFunction,
    };
    use crate::data::{
        runeword_construction::RUNEWORD_CREATION_TEMPLATES,
        set_construction::SET_CREATION_TEMPLATES, unique_construction::UNIQUE_CREATION_TEMPLATES,
    };
    use d2r_macros::settled_contract_test;
    fn source() -> AffixCreationModifier {
        let m = UNIQUE_CREATION_TEMPLATES
            .iter()
            .find(|t| t.id == 105)
            .unwrap()
            .primary
            .iter()
            .find(|m| m.code == "fireskill")
            .unwrap();
        AffixCreationModifier {
            slot: m.slot,
            code: m.code,
            source_min: m.source_min,
            source_max: m.source_max,
            source_param: m.source_param,
            resolved_parameter: m.resolved_parameter,
            stats: m.stats,
            property_functions: m.property_functions,
        }
    }
    #[settled_contract_test]
    fn property_parameter_bonus_uses_the_registered_target_and_property_parameter() {
        let roles = [
            source(),
            {
                let m = SET_CREATION_TEMPLATES
                    .iter()
                    .find(|t| t.id == 25)
                    .unwrap()
                    .primary
                    .first()
                    .unwrap();
                AffixCreationModifier {
                    slot: m.slot,
                    code: m.code,
                    source_min: m.source_min,
                    source_max: m.source_max,
                    source_param: m.source_param,
                    resolved_parameter: m.resolved_parameter,
                    stats: m.stats,
                    property_functions: m.property_functions,
                }
            },
            {
                let m = RUNEWORD_CREATION_TEMPLATES
                    .iter()
                    .find(|t| t.id == 39)
                    .unwrap()
                    .effects
                    .first()
                    .unwrap();
                AffixCreationModifier {
                    slot: m.slot,
                    code: m.code,
                    source_min: m.source_min,
                    source_max: m.source_max,
                    source_param: m.source_param,
                    resolved_parameter: m.resolved_parameter,
                    stats: m.stats,
                    property_functions: m.property_functions,
                }
            },
        ];
        for (m, value) in roles.iter().zip([1, 1, 3]) {
            let p = class_skill_property(m, &AffixRoll::Minimum)
                .unwrap()
                .unwrap();
            assert_eq!(
                (p.stat_id, p.param, p.value, p.raw_value),
                (126, 1, value, value)
            );
        }
        let class = AFFIX_CREATION_DEFINITIONS
            .iter()
            .flat_map(|d| d.modifiers)
            .find(|m| {
                m.property_functions.iter().any(|f| {
                    f.function == Some(policy::CLASS_SKILL_PROPERTY.0)
                        && f.value == AffixParameter::Integer(0)
                })
            })
            .unwrap();
        let p = class_skill_property(class, &AffixRoll::Minimum)
            .unwrap()
            .unwrap();
        assert_eq!((p.stat_id, p.param), (83, 0));
    }
    #[settled_contract_test]
    fn property_parameter_bonus_rejects_malformed_roles_and_packed_overflow() {
        for scenario in 0..7 {
            let mut m = source();
            match scenario {
                0 => m.code = "unregistered",
                1 => m.source_param = AffixParameter::Integer(1),
                2 => m.source_min = Some(0),
                3 | 4 => {
                    let f = &m.property_functions[0];
                    m.property_functions = Box::leak(
                        vec![AffixPropertyFunction {
                            slot: f.slot,
                            function: f.function,
                            set_function: f.set_function,
                            stat_name: if scenario == 3 {
                                Some("wrong")
                            } else {
                                f.stat_name
                            },
                            value: if scenario == 4 {
                                AffixParameter::Integer(8)
                            } else {
                                f.value
                            },
                        }]
                        .into_boxed_slice(),
                    );
                }
                5 => {
                    let s = &m.stats[0];
                    m.stats = Box::leak(
                        vec![AffixCreationStat {
                            stat_id: s.stat_id,
                            min: s.min,
                            max: s.max,
                            param: 1,
                            function: s.function,
                            set_function: s.set_function,
                        }]
                        .into_boxed_slice(),
                    );
                }
                6 => {
                    m.source_min = Some(8);
                    m.source_max = Some(8);
                    let s = &m.stats[0];
                    m.stats = Box::leak(
                        vec![AffixCreationStat {
                            stat_id: s.stat_id,
                            min: 8,
                            max: 8,
                            param: 0,
                            function: s.function,
                            set_function: s.set_function,
                        }]
                        .into_boxed_slice(),
                    );
                }
                _ => unreachable!(),
            }
            assert!(class_skill_property(&m, &AffixRoll::Minimum).is_err());
        }
    }
    #[settled_contract_test]
    fn property_parameter_bonus_keeps_class_and_elemental_keys_separate_and_rejects_overlap() {
        let m = source();
        let mut output = BTreeMap::from([((83, 0), 1)]);
        assert!(apply_class_skill(&mut output, &m, &AffixRoll::Minimum).unwrap());
        assert_eq!(output, BTreeMap::from([((83, 0), 1), ((126, 1), 1)]));
        let before = output.clone();
        assert!(apply_class_skill(&mut output, &m, &AffixRoll::Minimum).is_err());
        assert_eq!(output, before);
    }
}

#[cfg(test)]
mod registered_skill_bonus_tests {
    use super::*;
    use crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES;
    use d2r_macros::settled_contract_test;
    fn source(id: u32) -> AffixCreationModifier {
        let m = UNIQUE_CREATION_TEMPLATES
            .iter()
            .find(|t| t.id == id)
            .unwrap()
            .primary
            .iter()
            .find(|m| m.code == "oskill")
            .unwrap();
        AffixCreationModifier {
            slot: m.slot,
            code: m.code,
            source_min: m.source_min,
            source_max: m.source_max,
            source_param: m.source_param,
            resolved_parameter: m.resolved_parameter,
            stats: m.stats,
            property_functions: m.property_functions,
        }
    }
    #[settled_contract_test]
    fn registered_skill_bonus_uses_resolved_keys_and_target_widths() {
        for (id, skill, value) in [(353, 41, 18), (365, 230, 14), (415, 411, 1)] {
            let mut m = source(id);
            for integer in [false, true] {
                if integer {
                    m.source_param = AffixParameter::Integer(i64::from(skill));
                }
                let p = registered_skill_bonus_property(&m, &AffixRoll::Maximum)
                    .unwrap()
                    .unwrap();
                assert_eq!(
                    (p.stat_id, p.param, p.value, p.raw_value),
                    (97, skill, value, value)
                );
            }
        }
    }
    #[settled_contract_test]
    fn registered_skill_bonus_rejects_unresolved_malformed_and_overflow_operands() {
        for case in 0..11 {
            let mut m = source(353);
            match case {
                0 => m.source_param = AffixParameter::Missing,
                1 => m.source_param = AffixParameter::Text(" "),
                2 => m.source_param = AffixParameter::Integer(42),
                3 => m.resolved_parameter = None,
                4 => m.resolved_parameter = Some(99999),
                5 => m.source_min = Some(0),
                6..=8 => {
                    let original = &m.property_functions[0];
                    let mut f = crate::data::affix_construction::AffixPropertyFunction {
                        slot: original.slot,
                        function: original.function,
                        set_function: original.set_function,
                        stat_name: original.stat_name,
                        value: original.value,
                    };
                    if case == 6 {
                        f.stat_name = Some("wrong");
                    }
                    if case == 7 {
                        f.slot = 2;
                    }
                    if case == 8 {
                        f.value = AffixParameter::Integer(41);
                    }
                    m.property_functions = Box::leak(vec![f].into_boxed_slice());
                }
                9 | 10 => {
                    let original = &m.stats[0];
                    let mut s = crate::data::affix_construction::AffixCreationStat {
                        stat_id: original.stat_id,
                        min: original.min,
                        max: original.max,
                        param: original.param,
                        function: original.function,
                        set_function: original.set_function,
                    };
                    if case == 9 {
                        s.param = 42;
                    } else {
                        s.min = 64;
                        s.max = 64;
                        m.source_min = Some(64);
                        m.source_max = Some(64);
                    }
                    m.stats = Box::leak(vec![s].into_boxed_slice());
                }
                _ => unreachable!(),
            }
            assert!(
                registered_skill_bonus_property(&m, &AffixRoll::Minimum).is_err(),
                "case {case}"
            );
        }
    }
    #[settled_contract_test]
    fn registered_skill_bonus_preserves_peer_keys_and_dedicated_roles() {
        let m = source(355);
        let mut output = BTreeMap::from([((97, 224), 6), ((107, 223), 1), ((151, 223), 2)]);
        assert!(apply_registered_skill_bonus(&mut output, &m, &AffixRoll::Maximum).unwrap());
        assert_eq!(
            output,
            BTreeMap::from([
                ((97, 223), 6),
                ((97, 224), 6),
                ((107, 223), 1),
                ((151, 223), 2)
            ])
        );
        let before = output.clone();
        assert!(apply_registered_skill_bonus(&mut output, &m, &AffixRoll::Minimum).is_err());
        assert_eq!(output, before);
        for code in [
            policy::SINGLE_SKILL_PROPERTY.0,
            policy::RUNEWORD_AURA_PROPERTY.0,
            policy::SKILL_TAB_PROPERTY.0,
        ] {
            let mut dedicated = source(353);
            dedicated.code = code;
            assert!(
                registered_skill_bonus_property(&dedicated, &AffixRoll::Minimum)
                    .unwrap()
                    .is_none()
            );
        }
    }
}

#[cfg(test)]
mod unique_explicit_poison_tests {
    use super::*;
    use crate::data::affix_construction::{AffixCreationStat, AffixPropertyFunction};
    use crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES;
    use d2r_macros::settled_contract_test;
    fn copy(m: &AffixCreationModifier) -> AffixCreationModifier {
        AffixCreationModifier {
            slot: m.slot,
            code: m.code,
            source_min: m.source_min,
            source_max: m.source_max,
            source_param: m.source_param,
            resolved_parameter: m.resolved_parameter,
            stats: m.stats,
            property_functions: m.property_functions,
        }
    }
    fn source() -> Vec<AffixCreationModifier> {
        UNIQUE_CREATION_TEMPLATES
            .iter()
            .find(|t| t.id == 4)
            .unwrap()
            .primary
            .iter()
            .take(3)
            .map(copy)
            .collect()
    }
    fn bounds(m: &mut AffixCreationModifier, min: i32, max: i32) {
        let s = &m.stats[0];
        m.stats = Box::leak(
            vec![AffixCreationStat {
                stat_id: s.stat_id,
                min,
                max,
                param: s.param,
                function: s.function,
                set_function: s.set_function,
            }]
            .into_boxed_slice(),
        );
        m.source_min = Some(min);
        m.source_max = Some(max);
    }
    fn reject(mods: &[AffixCreationModifier], output: &mut BTreeMap<(u32, u32), i32>) {
        let before = output.clone();
        assert!(apply_unique_explicit_damage(output, mods, &AffixRoll::Minimum).is_err());
        assert_eq!(*output, before);
    }
    #[settled_contract_test]
    fn unique_explicit_poison_requires_complete_matching_scalar_sources() {
        for case in 0..8 {
            let mut s = source();
            match case {
                0 => {
                    s.pop();
                }
                1 => {
                    s[1] = copy(&source()[0]);
                }
                2 => s[1].slot = s[0].slot,
                3 => s[0].source_param = AffixParameter::Integer(0),
                4 => s[0].resolved_parameter = Some(0),
                5 | 6 => {
                    let f = &s[0].property_functions[0];
                    s[0].property_functions = Box::leak(
                        vec![AffixPropertyFunction {
                            slot: f.slot,
                            function: if case == 5 { Some(2) } else { f.function },
                            set_function: f.set_function,
                            stat_name: if case == 6 {
                                Some("wrong")
                            } else {
                                f.stat_name
                            },
                            value: f.value,
                        }]
                        .into_boxed_slice(),
                    );
                }
                7 => s[0].source_min = Some(1),
                _ => unreachable!(),
            };
            reject(&s, &mut BTreeMap::from([((39, 0), 40)]));
        }
    }
    #[settled_contract_test]
    fn unique_explicit_poison_rejects_invalid_relation_duration_width_and_cross_group_output_atomically()
     {
        for case in 0..4 {
            let mut s = source();
            match case {
                0 => {
                    bounds(&mut s[0], 129, 129);
                }
                1 => bounds(&mut s[2], 0, 0),
                2 => {
                    bounds(&mut s[0], 1024, 1024);
                    bounds(&mut s[1], 1024, 1024);
                }
                3 => bounds(&mut s[2], 512, 512),
                _ => unreachable!(),
            };
            let fire = UNIQUE_CREATION_TEMPLATES
                .iter()
                .find(|t| t.id == 126)
                .unwrap()
                .primary
                .iter()
                .filter(|m| m.code == "fire-min" || m.code == "fire-max");
            let mut combined: Vec<_> = fire.map(copy).collect();
            assert_eq!(combined.len(), 2);
            for (n, m) in combined.iter_mut().enumerate() {
                m.slot = 100 + n as u32;
            }
            combined.extend(s);
            reject(&combined, &mut BTreeMap::from([((39, 0), 40)]));
        }
        reject(&source(), &mut BTreeMap::from([((58, 0), 1)]));
    }
    #[settled_contract_test]
    fn unique_explicit_poison_retains_other_output_and_ignores_grouped_sources() {
        let mut output = BTreeMap::from([((39, 0), 40)]);
        let slots =
            apply_unique_explicit_damage(&mut output, &source(), &AffixRoll::Maximum).unwrap();
        assert_eq!(slots, vec![1, 2, 3]);
        assert_eq!(
            output,
            BTreeMap::from([((39, 0), 40), ((57, 0), 128), ((58, 0), 128), ((59, 0), 75)])
        );
        let grouped = UNIQUE_CREATION_TEMPLATES
            .iter()
            .flat_map(|t| t.primary)
            .find(|m| m.code == policy::POISON_DAMAGE_PROPERTY_CODE)
            .unwrap();
        let before = output.clone();
        assert!(
            apply_unique_explicit_damage(
                &mut output,
                std::slice::from_ref(grouped),
                &AffixRoll::Minimum
            )
            .unwrap()
            .is_empty()
        );
        assert_eq!(output, before);
    }
}

#[cfg(test)]
mod set_single_skill_source_tests {
    use super::*;
    use crate::data::affix_construction::{AffixCreationStat, AffixPropertyFunction};
    use crate::data::set_construction::SET_CREATION_TEMPLATES;
    use d2r_macros::settled_contract_test;
    fn copy(m: &AffixCreationModifier) -> AffixCreationModifier {
        AffixCreationModifier {
            slot: m.slot,
            code: m.code,
            source_min: m.source_min,
            source_max: m.source_max,
            source_param: m.source_param,
            resolved_parameter: m.resolved_parameter,
            stats: m.stats,
            property_functions: m.property_functions,
        }
    }
    fn stat(s: &AffixCreationStat) -> AffixCreationStat {
        AffixCreationStat {
            stat_id: s.stat_id,
            min: s.min,
            max: s.max,
            param: s.param,
            function: s.function,
            set_function: s.set_function,
        }
    }
    fn function(f: &AffixPropertyFunction) -> AffixPropertyFunction {
        AffixPropertyFunction {
            slot: f.slot,
            function: f.function,
            set_function: f.set_function,
            stat_name: f.stat_name,
            value: f.value,
        }
    }
    fn sources() -> impl Iterator<Item = &'static AffixCreationModifier> {
        SET_CREATION_TEMPLATES
            .iter()
            .flat_map(|t| t.primary.iter())
            .filter(|m| m.code == policy::SINGLE_SKILL_PROPERTY.0)
    }
    #[settled_contract_test]
    fn set_single_skill_source_preserves_three_resolved_keys_and_source_rolls() {
        let all: Vec<_> = sources().collect();
        assert_eq!(all.len(), 3);
        for m in all {
            for integer in [false, true] {
                let mut m = copy(m);
                if integer {
                    m.source_param =
                        AffixParameter::Integer(i64::from(m.resolved_parameter.unwrap()));
                }
                let mut output = BTreeMap::from([((39, 0), 40)]);
                assert!(
                    apply_parameterized_skill(
                        &mut output,
                        &m,
                        &AffixRoll::Maximum,
                        CreationFamily::Set
                    )
                    .unwrap()
                );
                assert_eq!(output.get(&(107, m.resolved_parameter.unwrap())), Some(&2));
                assert_eq!(output.get(&(39, 0)), Some(&40));
                let mut output = BTreeMap::new();
                assert!(
                    apply_parameterized_skill(
                        &mut output,
                        &m,
                        &AffixRoll::Minimum,
                        CreationFamily::Set
                    )
                    .unwrap()
                );
                assert_eq!(output.values().copied().collect::<Vec<_>>(), vec![1]);
            }
        }
    }
    #[settled_contract_test]
    fn set_single_skill_source_rejects_malformed_shapes_and_width_without_partial_output() {
        for case in 0..24 {
            let mut m = copy(sources().next().unwrap());
            let mut s = stat(&m.stats[0]);
            let mut f = function(&m.property_functions[0]);
            match case {
                0 => m.source_min = None,
                1 => m.source_max = None,
                2 => m.source_param = AffixParameter::Missing,
                3 => m.source_param = AffixParameter::Text(" "),
                4 => m.source_param = AffixParameter::Integer(62),
                5 => m.resolved_parameter = None,
                6 => {
                    m.resolved_parameter = Some(512);
                    m.source_param = AffixParameter::Integer(512);
                    s.param = 512;
                }
                7 => s.param = 62,
                8 => s.stat_id = 151,
                9 => s.function = Some(1),
                10 => s.set_function = Some(1),
                11 => f.function = Some(1),
                12 => f.slot = 2,
                13 => f.set_function = Some(1),
                14 => f.stat_name = Some("wrong"),
                15 => f.value = AffixParameter::Integer(1),
                16 => m.source_min = Some(3),
                17 => s.min = 0,
                18 => s.max = 3,
                19 | 20 => {}
                21 => {
                    m.source_min = Some(8);
                    m.source_max = Some(8);
                    s.min = 8;
                    s.max = 8;
                }
                22 => {
                    let key = SKILLS
                        .iter()
                        .find(|s| s.charclass.is_empty() && s.id < 512)
                        .unwrap()
                        .id;
                    m.resolved_parameter = Some(key);
                    m.source_param = AffixParameter::Integer(i64::from(key));
                    s.param = key;
                }
                23 => {
                    m.source_min = Some(0);
                    s.min = 0;
                }
                _ => unreachable!(),
            }
            m.stats = Box::leak(
                if case == 19 {
                    vec![stat(&s), s]
                } else {
                    vec![s]
                }
                .into_boxed_slice(),
            );
            m.property_functions = Box::leak(
                if case == 20 {
                    vec![function(&f), f]
                } else {
                    vec![f]
                }
                .into_boxed_slice(),
            );
            let mut out = BTreeMap::from([((39, 0), 40)]);
            let before = out.clone();
            assert!(
                apply_parameterized_skill(&mut out, &m, &AffixRoll::Minimum, CreationFamily::Set)
                    .is_err(),
                "case{case}"
            );
            assert_eq!(out, before, "case{case}");
        }
    }
    #[settled_contract_test]
    fn set_single_skill_source_keeps_saved_key_ownership_and_other_family_guards() {
        let m = sources().next().unwrap();
        let mut out = BTreeMap::from([((39, 0), 40), ((107, m.resolved_parameter.unwrap()), 1)]);
        let before = out.clone();
        assert_eq!(
            apply_parameterized_skill(&mut out, m, &AffixRoll::Maximum, CreationFamily::Set)
                .unwrap_err()
                .code,
            "overlapping_skill_effect"
        );
        assert_eq!(out, before);
        assert_eq!(
            apply_parameterized_skill(&mut out, m, &AffixRoll::Minimum, CreationFamily::Unique)
                .unwrap_err()
                .code,
            "overlapping_skill_effect"
        );
        assert_eq!(out, before);
        let mut text_unique = BTreeMap::new();
        assert!(
            apply_parameterized_skill(
                &mut text_unique,
                m,
                &AffixRoll::Maximum,
                CreationFamily::Unique
            )
            .unwrap()
        );
        assert_eq!(
            text_unique.get(&(107, m.resolved_parameter.unwrap())),
            Some(&2)
        );
        for family in [
            CreationFamily::Affix {
                item_level: Some(85),
                item_code: "oba",
            },
            CreationFamily::Runeword,
            CreationFamily::Crafted,
            CreationFamily::AutoMagic,
        ] {
            assert!(!apply_parameterized_skill(&mut out, m, &AffixRoll::Minimum, family).unwrap());
            assert_eq!(out, before);
        }
        let mut integer = copy(m);
        integer.source_param =
            AffixParameter::Integer(i64::from(integer.resolved_parameter.unwrap()));
        let mut unique = BTreeMap::new();
        assert!(
            apply_parameterized_skill(
                &mut unique,
                &integer,
                &AffixRoll::Maximum,
                CreationFamily::Unique
            )
            .unwrap()
        );
        assert_eq!(
            unique.get(&(107, integer.resolved_parameter.unwrap())),
            Some(&2)
        );
        let tab = SET_CREATION_TEMPLATES
            .iter()
            .flat_map(|t| t.primary.iter())
            .find(|m| {
                m.code == policy::SKILL_TAB_PROPERTY.0
                    && matches!(m.source_param, AffixParameter::Integer(_))
            })
            .unwrap();
        for family in [CreationFamily::Set, CreationFamily::Unique] {
            let mut output = BTreeMap::new();
            assert!(
                apply_parameterized_skill(&mut output, tab, &AffixRoll::Minimum, family).unwrap()
            );
            assert_eq!(
                output.get(&(
                    188,
                    policy::v3_skill_tab_parameter(tab.resolved_parameter.unwrap()).unwrap()
                )),
                tab.source_min.as_ref()
            );
        }
    }
}

#[cfg(test)]
mod set_ed_parameter_source_tests {
    use super::*;
    use crate::data::affix_construction::{
        AFFIX_CREATION_DEFINITIONS, AffixCreationStat, AffixPropertyFunction,
    };
    use d2r_macros::settled_contract_test;

    fn source() -> &'static AffixCreationModifier {
        &crate::data::set_construction::SET_CREATION_TEMPLATES
            .iter()
            .find(|t| t.id == 126)
            .unwrap()
            .primary[0]
    }
    fn copied(m: &AffixCreationModifier) -> AffixCreationModifier {
        AffixCreationModifier {
            slot: m.slot,
            code: m.code,
            source_min: m.source_min,
            source_max: m.source_max,
            source_param: m.source_param,
            resolved_parameter: m.resolved_parameter,
            stats: m.stats,
            property_functions: m.property_functions,
        }
    }
    fn stats(
        m: &AffixCreationModifier,
        param: u32,
        value: Option<i32>,
    ) -> &'static [AffixCreationStat] {
        Box::leak(
            m.stats
                .iter()
                .map(|s| AffixCreationStat {
                    stat_id: s.stat_id,
                    min: value.unwrap_or(s.min),
                    max: value.unwrap_or(s.max),
                    param,
                    function: s.function,
                    set_function: s.set_function,
                })
                .collect::<Vec<_>>()
                .into_boxed_slice(),
        )
    }
    fn is_ed(m: &AffixCreationModifier) -> bool {
        m.code == policy::ENHANCED_DAMAGE_PROPERTY.0
    }

    #[settled_contract_test]
    fn all_registered_ed_roles_preserve_source_provenance_and_emit_layer_zero() {
        let mut roles: Vec<(bool, &AffixCreationModifier)> = vec![];
        for t in AFFIX_CREATION_DEFINITIONS {
            roles.extend(t.modifiers.iter().filter(|m| is_ed(m)).map(|m| (true, m)));
        }
        for (_, list) in crate::data::automagic_construction::AUTOMAGIC_CREATION_EFFECTS {
            roles.extend(list.iter().filter(|m| is_ed(m)).map(|m| (false, m)));
        }
        for t in crate::data::crafted_construction::CRAFTED_CREATION_TEMPLATES {
            roles.extend(t.effects.iter().filter(|m| is_ed(m)).map(|m| (false, m)));
        }
        for t in crate::data::runeword_construction::RUNEWORD_CREATION_TEMPLATES {
            roles.extend(t.effects.iter().filter(|m| is_ed(m)).map(|m| (false, m)));
        }
        for t in crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES {
            roles.extend(t.primary.iter().filter(|m| is_ed(m)).map(|m| (false, m)));
        }
        for t in crate::data::set_construction::SET_CREATION_TEMPLATES {
            roles.extend(
                t.primary
                    .iter()
                    .chain(t.bonuses.iter().flat_map(|l| l.iter()))
                    .filter(|m| is_ed(m))
                    .map(|m| (false, m)),
            );
        }
        assert_eq!(roles.len(), 289);
        assert_eq!(roles.iter().filter(|(selected, _)| *selected).count(), 37);
        let mut nonneutral = 0;
        for (selected, m) in roles {
            let raw = m.source_param;
            let source_params: Vec<_> = m.stats.iter().map(|s| s.param).collect();
            let bounds = enhanced_damage_bounds(m, selected).unwrap();
            assert_eq!(bounds, (m.source_min.unwrap(), m.source_max.unwrap()));
            let mut out = BTreeMap::new();
            add_enhanced_damage(&mut out, m, &AffixRoll::Minimum, selected).unwrap();
            assert_eq!(
                out,
                BTreeMap::from([((17, 0), bounds.0), ((18, 0), bounds.0)])
            );
            assert_eq!(m.source_param, raw);
            assert_eq!(
                m.stats.iter().map(|s| s.param).collect::<Vec<_>>(),
                source_params
            );
            if !matches!(raw, AffixParameter::Missing | AffixParameter::Integer(0)) {
                nonneutral += 1;
                assert_eq!(raw, AffixParameter::Integer(2));
                assert_eq!(source_params, vec![2, 2]);
            }
        }
        assert_eq!(nonneutral, 1);
    }

    #[settled_contract_test]
    fn malformed_source_layers_shapes_widths_and_overlaps_preserve_output() {
        let original = source();
        for case in 0..15 {
            let mut m = copied(original);
            match case {
                0 => m.resolved_parameter = Some(3),
                1 => m.source_param = AffixParameter::Missing,
                2 => m.source_param = AffixParameter::Text("2"),
                3 => {
                    m.source_param = AffixParameter::Text("ignored");
                    m.resolved_parameter = None;
                    m.stats = stats(original, 0, None);
                }
                4 => {
                    m.resolved_parameter = None;
                    m.stats = stats(original, 0, None);
                }
                5 => {
                    m.source_param = AffixParameter::Integer(-1);
                    m.resolved_parameter = None;
                    m.stats = stats(original, 0, None);
                }
                6 => {
                    m.source_param = AffixParameter::Integer(i64::from(u32::MAX) + 1);
                    m.resolved_parameter = None;
                    m.stats = stats(original, 0, None);
                }
                7 => m.stats = stats(original, 0, None),
                8 => {
                    m.stats = Box::leak(
                        original
                            .stats
                            .iter()
                            .rev()
                            .map(|s| AffixCreationStat {
                                stat_id: s.stat_id,
                                min: s.min,
                                max: s.max,
                                param: s.param,
                                function: s.function,
                                set_function: s.set_function,
                            })
                            .collect::<Vec<_>>()
                            .into_boxed_slice(),
                    )
                }
                9 => m.stats = &original.stats[..1],
                10 => {
                    let f = &original.property_functions[0];
                    m.property_functions = Box::leak(
                        vec![AffixPropertyFunction {
                            slot: f.slot,
                            function: Some(8),
                            set_function: f.set_function,
                            stat_name: f.stat_name,
                            value: f.value,
                        }]
                        .into_boxed_slice(),
                    );
                }
                11 => m.source_min = Some(76),
                12 => {
                    m.source_min = Some(512);
                    m.source_max = Some(512);
                    m.stats = stats(original, 2, Some(512));
                }
                13 => {
                    let f = &original.property_functions[0];
                    m.property_functions = Box::leak(
                        (0..2)
                            .map(|_| AffixPropertyFunction {
                                slot: f.slot,
                                function: f.function,
                                set_function: f.set_function,
                                stat_name: f.stat_name,
                                value: f.value,
                            })
                            .collect::<Vec<_>>()
                            .into_boxed_slice(),
                    );
                }
                14 => {
                    m.stats = Box::leak(
                        original
                            .stats
                            .iter()
                            .map(|s| AffixCreationStat {
                                stat_id: s.stat_id,
                                min: s.min,
                                max: s.max,
                                param: s.param,
                                function: Some(7),
                                set_function: s.set_function,
                            })
                            .collect::<Vec<_>>()
                            .into_boxed_slice(),
                    )
                }
                _ => unreachable!(),
            }
            let mut out = BTreeMap::from([((39, 0), 40)]);
            let before = out.clone();
            assert!(
                add_enhanced_damage(&mut out, &m, &AffixRoll::Minimum, false).is_err(),
                "case{case}"
            );
            assert_eq!(out, before, "case{case}");
        }
        let mut out = BTreeMap::from([((18, 0), 1)]);
        let before = out.clone();
        assert!(add_enhanced_damage(&mut out, original, &AffixRoll::Minimum, false).is_err());
        assert_eq!(out, before);
    }

    #[settled_contract_test]
    fn unused_template_layers_do_not_relax_selected_affixes_or_consumed_duration() {
        let mut m = copied(source());
        m.source_param = AffixParameter::Integer(7);
        m.resolved_parameter = Some(7);
        m.stats = stats(source(), 7, None);
        let mut out = BTreeMap::new();
        add_enhanced_damage(&mut out, &m, &AffixRoll::Minimum, false).unwrap();
        assert_eq!(out, BTreeMap::from([((17, 0), 75), ((18, 0), 75)]));
        let before = out.clone();
        assert!(enhanced_damage_bounds(&m, true).is_err());
        assert_eq!(out, before);
        m.source_param = AffixParameter::Integer(0);
        m.resolved_parameter = Some(0);
        m.stats = stats(source(), 0, None);
        assert_eq!(enhanced_damage_bounds(&m, true).unwrap(), (75, 75));
        let cold = crate::data::set_construction::SET_CREATION_TEMPLATES
            .iter()
            .find(|t| t.id == 126)
            .unwrap()
            .primary
            .iter()
            .find(|m| m.code == policy::COLD_DAMAGE_PROPERTY_CODE)
            .unwrap();
        let mut out = BTreeMap::new();
        assert!(apply(&mut out, cold, &AffixRoll::Minimum).unwrap());
        assert_eq!(
            out,
            BTreeMap::from([((54, 0), 25), ((55, 0), 75), ((56, 0), 50)])
        );
        let mut bad = copied(cold);
        bad.source_param = AffixParameter::Integer(51);
        bad.resolved_parameter = Some(51);
        let mut out = BTreeMap::from([((39, 0), 40)]);
        let before = out.clone();
        assert!(apply(&mut out, &bad, &AffixRoll::Minimum).is_err());
        assert_eq!(out, before);
    }
}

#[cfg(test)]
mod unique_explicit_cold_tests {
    use super::*;
    use crate::data::affix_construction::AffixCreationStat;
    use crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES;
    use d2r_macros::settled_contract_test;

    fn copied(m: &AffixCreationModifier) -> AffixCreationModifier {
        AffixCreationModifier {
            slot: m.slot,
            code: m.code,
            source_min: m.source_min,
            source_max: m.source_max,
            source_param: m.source_param,
            resolved_parameter: m.resolved_parameter,
            stats: m.stats,
            property_functions: m.property_functions,
        }
    }
    fn source(id: u32, channels: &[u32]) -> Vec<AffixCreationModifier> {
        UNIQUE_CREATION_TEMPLATES
            .iter()
            .find(|t| t.id == id)
            .unwrap()
            .primary
            .iter()
            .filter(|m| m.stats.iter().any(|s| channels.contains(&s.stat_id)))
            .map(copied)
            .collect()
    }
    fn bounds(m: &mut AffixCreationModifier, min: i32, max: i32) {
        let s = &m.stats[0];
        m.stats = Box::leak(
            vec![AffixCreationStat {
                stat_id: s.stat_id,
                min,
                max,
                param: s.param,
                function: s.function,
                set_function: s.set_function,
            }]
            .into_boxed_slice(),
        );
        m.source_min = Some(min);
        m.source_max = Some(max);
    }
    fn unchanged_on_error(output: &mut BTreeMap<(u32, u32), i32>, mods: &[AffixCreationModifier]) {
        let before = output.clone();
        assert!(apply_unique_explicit_damage(output, mods, &AffixRoll::Minimum).is_err());
        assert_eq!(*output, before);
    }

    #[settled_contract_test]
    fn complete_cold_sources_keep_three_independent_rolls() {
        for (id, minimum, maximum) in [(12, [4, 8, 75], [4, 8, 75]), (118, [1, 3, 50], [2, 5, 250])]
        {
            let mods = source(id, &[54, 55, 56]);
            assert_eq!(mods.len(), 3);
            for (roll, values) in [(AffixRoll::Minimum, minimum), (AffixRoll::Maximum, maximum)] {
                let mut out = BTreeMap::from([((0, 0), 8)]);
                let slots = apply_unique_explicit_damage(&mut out, &mods, &roll).unwrap();
                assert_eq!(slots, mods.iter().map(|m| m.slot).collect::<Vec<_>>());
                for (id, value) in [54, 55, 56].into_iter().zip(values) {
                    assert_eq!(out.get(&(id, 0)), Some(&value));
                }
                assert_eq!(out.len(), 4);
            }
        }
        let mods = source(118, &[54, 55, 56]);
        let mut out = BTreeMap::new();
        apply_unique_explicit_damage(
            &mut out,
            &mods,
            &AffixRoll::Values(vec![(5, 2), (6, 3), (7, 250)]),
        )
        .unwrap();
        assert_eq!(
            out,
            BTreeMap::from([((54, 0), 2), ((55, 0), 3), ((56, 0), 250)])
        );
    }

    #[settled_contract_test]
    fn malformed_cold_sources_and_widths_preserve_output() {
        for scenario in 0..10 {
            let mut mods = source(12, &[54, 55, 56]);
            match scenario {
                0 => {
                    mods.pop();
                }
                1 => mods[1] = copied(&mods[0]),
                2 => mods[1].slot = mods[0].slot,
                3 => mods[0].source_param = AffixParameter::Integer(0),
                4 => mods[0].resolved_parameter = Some(0),
                5 => mods[0].source_min = Some(3),
                6 => bounds(&mut mods[0], -1, -1),
                7 => bounds(&mut mods[0], 9, 9),
                8 => bounds(&mut mods[2], 256, 256),
                _ => {
                    let s = &mods[0].stats[0];
                    mods[0].stats = Box::leak(
                        vec![AffixCreationStat {
                            stat_id: s.stat_id,
                            min: s.min,
                            max: s.max,
                            param: 1,
                            function: s.function,
                            set_function: s.set_function,
                        }]
                        .into_boxed_slice(),
                    );
                }
            }
            unchanged_on_error(&mut BTreeMap::from([((0, 0), 8)]), &mods);
        }
        unchanged_on_error(
            &mut BTreeMap::from([((54, 0), 4)]),
            &source(12, &[54, 55, 56]),
        );
    }

    #[settled_contract_test]
    fn pending_cold_group_is_atomic_and_grouped_sources_remain_unconsumed() {
        let mut mods = source(12, &[54, 55, 56]);
        let mut poison = source(4, &[57, 58, 59]);
        for modifier in &mut poison {
            modifier.slot += 10;
        }
        bounds(&mut poison[2], 0, 0);
        mods.extend(poison);
        unchanged_on_error(&mut BTreeMap::from([((0, 0), 8)]), &mods);
        for id in [256, 326] {
            let grouped = source(id, &[54, 55, 56]);
            assert_eq!(grouped.len(), 1);
            let mut out = BTreeMap::from([((0, 0), 8)]);
            let before = out.clone();
            assert!(
                apply_unique_explicit_damage(&mut out, &grouped, &AffixRoll::Minimum)
                    .unwrap()
                    .is_empty()
            );
            assert_eq!(out, before);
        }
    }
}

#[cfg(test)]
mod unique_single_skill_source_tests {
    use super::*;
    use crate::data::affix_construction::{AffixCreationStat, AffixPropertyFunction};
    use crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES;
    use d2r_macros::invariant_test;

    fn source() -> &'static AffixCreationModifier {
        UNIQUE_CREATION_TEMPLATES
            .iter()
            .find(|t| t.id == 310)
            .unwrap()
            .primary
            .iter()
            .find(|s| s.code == policy::SINGLE_SKILL_PROPERTY.0)
            .unwrap()
    }
    fn copy(source: &AffixCreationModifier) -> AffixCreationModifier {
        AffixCreationModifier { ..*source }
    }
    fn check_rejected(source: &AffixCreationModifier) {
        let mut out = BTreeMap::from([((39, 0), 45)]);
        let before = out.clone();
        assert!(
            apply_parameterized_skill(
                &mut out,
                source,
                &AffixRoll::Maximum,
                CreationFamily::Unique
            )
            .is_err()
        );
        assert_eq!(out, before);
    }
    #[invariant_test]
    fn unique_single_skill_all_source_keys_keep_text_integer_and_endpoint_parity() {
        let sources: Vec<_> = UNIQUE_CREATION_TEMPLATES
            .iter()
            .flat_map(|t| t.primary.iter())
            .filter(|s| s.code == policy::SINGLE_SKILL_PROPERTY.0)
            .collect();
        assert_eq!(sources.len(), 91);
        assert_eq!(
            sources
                .iter()
                .filter(|s| matches!(s.source_param, AffixParameter::Text(_)))
                .count(),
            27
        );
        for source in sources {
            for (roll, value) in [
                (AffixRoll::Minimum, source.source_min.unwrap()),
                (AffixRoll::Maximum, source.source_max.unwrap()),
            ] {
                let key = (107, source.resolved_parameter.unwrap());
                let mut out = BTreeMap::from([((39, 0), 45)]);
                assert!(
                    apply_parameterized_skill(&mut out, source, &roll, CreationFamily::Unique)
                        .unwrap()
                );
                assert_eq!(out, BTreeMap::from([((39, 0), 45), (key, value)]));
                let mut integer = copy(source);
                integer.source_param = AffixParameter::Integer(i64::from(key.1));
                let mut counterpart = BTreeMap::from([((39, 0), 45)]);
                assert!(
                    apply_parameterized_skill(
                        &mut counterpart,
                        &integer,
                        &roll,
                        CreationFamily::Unique
                    )
                    .unwrap()
                );
                assert_eq!(counterpart, out);
            }
        }
    }
    #[invariant_test]
    fn unique_single_skill_malformed_operands_reject_without_partial_output() {
        let original = source();
        for source in [
            AffixCreationModifier {
                source_param: AffixParameter::Missing,
                ..copy(original)
            },
            AffixCreationModifier {
                source_param: AffixParameter::Text(" \t"),
                ..copy(original)
            },
            AffixCreationModifier {
                resolved_parameter: None,
                ..copy(original)
            },
            AffixCreationModifier {
                source_min: Some(0),
                ..copy(original)
            },
            AffixCreationModifier {
                source_min: Some(3),
                ..copy(original)
            },
            AffixCreationModifier {
                source_param: AffixParameter::Integer(233),
                ..copy(original)
            },
        ] {
            check_rejected(&source);
        }
        for stat in [
            AffixCreationStat {
                stat_id: 108,
                ..original.stats[0]
            },
            AffixCreationStat {
                param: 233,
                ..original.stats[0]
            },
            AffixCreationStat {
                min: 2,
                ..original.stats[0]
            },
        ] {
            let stats = Box::leak(Box::new([stat]));
            check_rejected(&AffixCreationModifier {
                stats,
                ..copy(original)
            });
        }
        for function in [
            AffixPropertyFunction {
                function: Some(19),
                ..original.property_functions[0]
            },
            AffixPropertyFunction {
                stat_name: Some("wrong_stat_name"),
                ..original.property_functions[0]
            },
            AffixPropertyFunction {
                stat_name: None,
                ..original.property_functions[0]
            },
        ] {
            let property_functions = Box::leak(Box::new([function]));
            check_rejected(&AffixCreationModifier {
                property_functions,
                ..copy(original)
            });
        }
        let too_wide = Box::leak(Box::new([AffixCreationStat {
            max: 8,
            ..original.stats[0]
        }]));
        check_rejected(&AffixCreationModifier {
            source_max: Some(8),
            stats: too_wide,
            ..copy(original)
        });
        for skill in [0, 512] {
            let stats = Box::leak(Box::new([AffixCreationStat {
                param: skill,
                ..original.stats[0]
            }]));
            check_rejected(&AffixCreationModifier {
                source_param: AffixParameter::Integer(i64::from(skill)),
                resolved_parameter: Some(skill),
                stats,
                ..copy(original)
            });
        }
    }
    #[invariant_test]
    fn unique_single_skill_ownership_and_unrelated_family_guards_remain_explicit() {
        let source = source();
        let key = (107, source.resolved_parameter.unwrap());
        let mut out = BTreeMap::from([((39, 0), 45), (key, 1)]);
        let before = out.clone();
        assert_eq!(
            apply_parameterized_skill(
                &mut out,
                source,
                &AffixRoll::Minimum,
                CreationFamily::Unique
            )
            .unwrap_err()
            .code,
            "overlapping_skill_effect"
        );
        assert_eq!(out, before);
        for family in [CreationFamily::Unique, CreationFamily::Set] {
            let mut out = BTreeMap::new();
            assert!(
                apply_parameterized_skill(&mut out, source, &AffixRoll::Minimum, family).unwrap()
            );
            assert_eq!(out, BTreeMap::from([(key, 1)]));
        }
        for family in [
            CreationFamily::Affix {
                item_level: Some(99),
                item_code: "drb",
            },
            CreationFamily::Runeword,
            CreationFamily::Crafted,
            CreationFamily::AutoMagic,
        ] {
            let mut out = before.clone();
            assert!(
                !apply_parameterized_skill(&mut out, source, &AffixRoll::Minimum, family).unwrap()
            );
            assert_eq!(out, before);
        }
        let template = UNIQUE_CREATION_TEMPLATES
            .iter()
            .find(|t| t.id == 310)
            .unwrap();
        let tab = template
            .primary
            .iter()
            .find(|s| s.code == policy::SKILL_TAB_PROPERTY.0)
            .unwrap();
        let text = AffixCreationModifier {
            source_param: AffixParameter::Text("tab-text-control"),
            ..copy(tab)
        };
        for family in [CreationFamily::Unique, CreationFamily::Set] {
            let mut out = before.clone();
            assert!(
                apply_parameterized_skill(&mut out, &text, &AffixRoll::Minimum, family).is_err()
            );
            assert_eq!(out, before);
        }
    }
}
#[cfg(test)]
mod unique_socket_source_tests {
    use super::*;
    use d2r_macros::settled_contract_test;
    fn source(id: u32) -> &'static AffixCreationModifier {
        crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES
            .iter()
            .find(|t| t.id == id)
            .unwrap()
            .primary
            .iter()
            .find(|m| m.code == policy::UNIQUE_SOCKET_PROPERTY.0)
            .unwrap()
    }
    fn copy(m: &AffixCreationModifier) -> AffixCreationModifier {
        AffixCreationModifier {
            slot: m.slot,
            code: m.code,
            source_min: m.source_min,
            source_max: m.source_max,
            source_param: m.source_param,
            resolved_parameter: m.resolved_parameter,
            stats: m.stats,
            property_functions: m.property_functions,
        }
    }
    fn stat(
        m: &AffixCreationModifier,
        param: u32,
    ) -> &'static [crate::data::affix_construction::AffixCreationStat] {
        let s = &m.stats[0];
        Box::leak(
            vec![crate::data::affix_construction::AffixCreationStat {
                stat_id: s.stat_id,
                min: 0,
                max: 0,
                param,
                function: s.function,
                set_function: s.set_function,
            }]
            .into_boxed_slice(),
        )
    }
    #[settled_contract_test]
    fn unique_socket_all_actual_sources_decode_both_endpoints_before_host_bounding() {
        let mut count = 0;
        for t in crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES {
            for m in t
                .primary
                .iter()
                .filter(|m| m.code == policy::UNIQUE_SOCKET_PROPERTY.0)
            {
                count += 1;
                for (roll, bound) in [
                    (AffixRoll::Minimum, m.source_min),
                    (AffixRoll::Maximum, m.source_max),
                ] {
                    let expected = bound.unwrap_or(m.resolved_parameter.unwrap_or(0) as i32) as u8;
                    assert_eq!(
                        socket_capacity(m, &roll, CreationFamily::Unique).unwrap(),
                        expected,
                        "source{}",
                        t.id
                    );
                }
            }
        }
        assert_eq!(count, 16);
        assert_eq!(
            socket_capacity(source(157), &AffixRoll::Minimum, CreationFamily::Unique).unwrap(),
            3
        );
        assert_eq!(
            socket_capacity(source(371), &AffixRoll::Maximum, CreationFamily::Unique).unwrap(),
            3
        );
    }
    #[settled_contract_test]
    fn unique_socket_malformed_mirrors_width_and_named_function_are_rejected() {
        for case in 0..8 {
            let mut m = copy(source(157));
            match case {
                0 => m.source_min = Some(0),
                1 => m.source_param = AffixParameter::Integer(2),
                2 => m.resolved_parameter = None,
                3 => m.stats = stat(&m, 2),
                4 | 5 => {
                    let f = &m.property_functions[0];
                    m.property_functions = Box::leak(
                        vec![crate::data::affix_construction::AffixPropertyFunction {
                            slot: f.slot,
                            function: if case == 4 { Some(1) } else { f.function },
                            set_function: f.set_function,
                            stat_name: if case == 5 {
                                Some("wrong")
                            } else {
                                f.stat_name
                            },
                            value: f.value,
                        }]
                        .into_boxed_slice(),
                    );
                }
                6 | 7 => {
                    let param = if case == 6 { 16 } else { 0 };
                    m.source_param = AffixParameter::Integer(i64::from(param));
                    m.resolved_parameter = Some(param);
                    m.stats = stat(&m, param);
                }
                _ => unreachable!(),
            }
            assert_eq!(
                socket_capacity(&m, &AffixRoll::Minimum, CreationFamily::Unique)
                    .unwrap_err()
                    .code,
                "unsupported_socket_operands",
                "case{case}"
            );
        }
        assert_eq!(
            socket_capacity(
                source(371),
                &AffixRoll::Values(vec![(7, 4)]),
                CreationFamily::Unique
            )
            .unwrap_err()
            .code,
            "roll_out_of_range"
        );
        assert_eq!(
            socket_capacity(
                source(157),
                &AffixRoll::Values(vec![]),
                CreationFamily::Unique
            )
            .unwrap_err()
            .code,
            "missing_roll"
        );
    }
    #[settled_contract_test]
    fn unique_socket_parameter_form_does_not_expand_excluded_creation_families() {
        let m = source(157);
        for family in [
            CreationFamily::Runeword,
            CreationFamily::Crafted,
            CreationFamily::AutoMagic,
        ] {
            assert_eq!(
                socket_capacity(m, &AffixRoll::Minimum, family)
                    .unwrap_err()
                    .code,
                "unsupported_socket_operands"
            );
        }
        for family in [
            CreationFamily::Unique,
            CreationFamily::Set,
            CreationFamily::Affix {
                item_level: Some(99),
                item_code: "9fc",
            },
        ] {
            assert_eq!(socket_capacity(m, &AffixRoll::Minimum, family).unwrap(), 3);
        }
    }
}
#[cfg(test)]
mod reanimate_source_tests {
    use super::*;
    use crate::data::affix_construction::{AffixCreationStat, AffixPropertyFunction};
    use d2r_macros::settled_contract_test;
    fn sources() -> Vec<&'static AffixCreationModifier> {
        let mut sources = crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES
            .iter()
            .flat_map(|t| t.primary)
            .filter(|m| m.code == policy::REANIMATE_PROPERTY.0)
            .collect::<Vec<_>>();
        sources.extend(
            crate::data::runeword_construction::RUNEWORD_CREATION_TEMPLATES
                .iter()
                .flat_map(|t| t.effects)
                .filter(|m| m.code == policy::REANIMATE_PROPERTY.0),
        );
        sources
    }
    fn copy(m: &AffixCreationModifier) -> AffixCreationModifier {
        AffixCreationModifier {
            slot: m.slot,
            code: m.code,
            source_min: m.source_min,
            source_max: m.source_max,
            source_param: m.source_param,
            resolved_parameter: m.resolved_parameter,
            stats: m.stats,
            property_functions: m.property_functions,
        }
    }
    fn stat(m: &AffixCreationModifier, param: u32, value: i32) -> &'static [AffixCreationStat] {
        let s = &m.stats[0];
        Box::leak(
            vec![AffixCreationStat {
                stat_id: s.stat_id,
                min: value,
                max: value,
                param,
                function: s.function,
                set_function: s.set_function,
            }]
            .into_boxed_slice(),
        )
    }
    #[settled_contract_test]
    fn actual_unique_and_runeword_sources_keep_monster_parameter_and_selected_chance() {
        let sources = sources();
        assert_eq!(sources.len(), 2);
        for m in sources {
            for roll in [
                AffixRoll::Minimum,
                AffixRoll::Maximum,
                AffixRoll::Values(vec![(m.slot, 10)]),
            ] {
                let mut output = BTreeMap::from([((39, 0), 30)]);
                assert!(apply_reanimate(&mut output, m, &roll).unwrap());
                assert_eq!(output, BTreeMap::from([((39, 0), 30), ((155, 1), 10)]));
                encoded_property(155, 1, 10).unwrap();
            }
        }
    }
    #[settled_contract_test]
    fn malformed_reanimate_roles_widths_and_overlaps_preserve_output_atomically() {
        let m = sources()[0];
        let width = crate::domain::stats::stat_cost(155)
            .unwrap()
            .save_param_bits;
        let unknown = (0..1_u32 << width)
            .rev()
            .find(|id| !crate::data::monsters::MONSTERS.iter().any(|m| m.id == *id))
            .unwrap();
        for case in 0..12 {
            let mut m = copy(m);
            match case {
                0 => m.source_min = None,
                1 => m.source_param = AffixParameter::Integer(2),
                2 => m.resolved_parameter = None,
                3 => m.stats = stat(&m, 2, 10),
                4 | 5 | 10 | 11 => {
                    let f = &m.property_functions[0];
                    let function = AffixPropertyFunction {
                        slot: f.slot,
                        function: if case == 4 { Some(1) } else { f.function },
                        set_function: f.set_function,
                        stat_name: if case == 5 {
                            Some("wrong")
                        } else {
                            f.stat_name
                        },
                        value: if case == 10 {
                            AffixParameter::Integer(0)
                        } else {
                            f.value
                        },
                    };
                    let mut fields = vec![function];
                    if case == 11 {
                        fields.push(AffixPropertyFunction {
                            slot: f.slot,
                            function: f.function,
                            set_function: f.set_function,
                            stat_name: f.stat_name,
                            value: f.value,
                        });
                    }
                    m.property_functions = Box::leak(fields.into_boxed_slice());
                }
                6 => m.source_param = AffixParameter::Text("Returned"),
                7 => {
                    m.source_param = AffixParameter::Integer(i64::from(unknown));
                    m.resolved_parameter = Some(unknown);
                    m.stats = stat(&m, unknown, 10);
                }
                8 | 9 => {
                    let value = if case == 8 { 128 } else { 0 };
                    m.source_min = Some(value);
                    m.source_max = Some(value);
                    m.stats = stat(&m, 1, value);
                }
                _ => unreachable!(),
            }
            let mut output = BTreeMap::from([((39, 0), 30)]);
            let before = output.clone();
            assert_eq!(
                apply_reanimate(&mut output, &m, &AffixRoll::Minimum)
                    .unwrap_err()
                    .code,
                if case == 8 {
                    "encoding_range"
                } else {
                    "invalid_reanimate_operands"
                },
                "case{case}"
            );
            assert_eq!(output, before);
        }
        let mut output = BTreeMap::from([((155, 1), 10), ((39, 0), 30)]);
        let before = output.clone();
        assert_eq!(
            apply_reanimate(&mut output, m, &AffixRoll::Minimum)
                .unwrap_err()
                .code,
            "overlapping_reanimate"
        );
        assert_eq!(output, before);
        let mut output = BTreeMap::new();
        assert_eq!(
            apply_reanimate(&mut output, m, &AffixRoll::Values(vec![(m.slot, 11)]))
                .unwrap_err()
                .code,
            "roll_out_of_range"
        );
        assert!(output.is_empty());
    }
    #[settled_contract_test]
    fn zero_and_high_monster_keys_are_not_skill_ids_and_unrelated_codes_are_not_consumed() {
        for key in [0, 529] {
            assert!(crate::data::monsters::MONSTERS.iter().any(|m| m.id == key));
            let mut m = copy(sources()[0]);
            m.source_param = AffixParameter::Integer(i64::from(key));
            m.resolved_parameter = Some(key);
            m.stats = stat(&m, key, 10);
            let mut output = BTreeMap::new();
            assert!(apply_reanimate(&mut output, &m, &AffixRoll::Minimum).unwrap());
            assert_eq!(output, BTreeMap::from([((155, key), 10)]));
        }
        let mut m = copy(sources()[0]);
        m.code = "unregistered-reanimate";
        let mut output = BTreeMap::from([((39, 0), 30)]);
        let before = output.clone();
        assert!(!apply_reanimate(&mut output, &m, &AffixRoll::Minimum).unwrap());
        assert_eq!(output, before);
    }
}

#[cfg(test)]
mod elemental_damage_source_tests {
    use super::*;
    use crate::data::affix_construction::{AffixCreationStat, AffixPropertyFunction};
    use d2r_macros::settled_contract_test;

    fn unique() -> &'static AffixCreationModifier {
        crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES
            .iter()
            .find(|t| t.id == 328)
            .unwrap()
            .primary
            .iter()
            .find(|m| m.code == policy::ELEMENTAL_DAMAGE_PROPERTY_CODE)
            .unwrap()
    }
    fn runeword() -> &'static AffixCreationModifier {
        crate::data::runeword_construction::RUNEWORD_CREATION_TEMPLATES
            .iter()
            .find(|t| t.id == 48)
            .unwrap()
            .effects
            .iter()
            .find(|m| m.code == policy::ELEMENTAL_DAMAGE_PROPERTY_CODE)
            .unwrap()
    }
    fn copy(m: &AffixCreationModifier) -> AffixCreationModifier {
        AffixCreationModifier {
            slot: m.slot,
            code: m.code,
            source_min: m.source_min,
            source_max: m.source_max,
            source_param: m.source_param,
            resolved_parameter: m.resolved_parameter,
            stats: m.stats,
            property_functions: m.property_functions,
        }
    }
    fn stats(
        m: &AffixCreationModifier,
        mut map: impl FnMut(usize, &mut AffixCreationStat),
    ) -> &'static [AffixCreationStat] {
        Box::leak(
            m.stats
                .iter()
                .enumerate()
                .map(|(index, s)| {
                    let mut s = AffixCreationStat {
                        stat_id: s.stat_id,
                        min: s.min,
                        max: s.max,
                        param: s.param,
                        function: s.function,
                        set_function: s.set_function,
                    };
                    map(index, &mut s);
                    s
                })
                .collect::<Vec<_>>()
                .into_boxed_slice(),
        )
    }
    fn functions(
        m: &AffixCreationModifier,
        mut map: impl FnMut(usize, &mut AffixPropertyFunction),
    ) -> &'static [AffixPropertyFunction] {
        Box::leak(
            m.property_functions
                .iter()
                .enumerate()
                .map(|(index, f)| {
                    let mut f = AffixPropertyFunction {
                        slot: f.slot,
                        function: f.function,
                        set_function: f.set_function,
                        stat_name: f.stat_name,
                        value: f.value,
                    };
                    map(index, &mut f);
                    f
                })
                .collect::<Vec<_>>()
                .into_boxed_slice(),
        )
    }
    fn rejected(m: &AffixCreationModifier, roll: &AffixRoll, reason: &str) {
        let mut output = BTreeMap::from([((9, 0), 7)]);
        let before = output.clone();
        assert_eq!(apply(&mut output, m, roll).unwrap_err().code, reason);
        assert_eq!(output, before);
    }
    #[settled_contract_test]
    fn actual_composite_sources_keep_fixed_damage_and_distinct_duration_rolls() {
        for source in [unique(), runeword()] {
            assert!(super::super::AffixDamageGroup::for_code(source.code).is_none());
            assert!(super::super::AffixDamageGroup::for_template_code(source.code).is_some());
            for maximum in [false, true] {
                let roll = if maximum {
                    AffixRoll::Maximum
                } else {
                    AffixRoll::Minimum
                };
                let mut output = BTreeMap::new();
                assert!(apply(&mut output, source, &roll).unwrap());
                assert_eq!(output.len(), 7);
                for stat in source.stats {
                    assert_eq!(
                        output[&(stat.stat_id, stat.param)],
                        if maximum { stat.max } else { stat.min }
                    );
                }
                let properties =
                    super::super::ItemBuilder::template_damage_group_properties(source, &roll)
                        .unwrap();
                assert_eq!(
                    properties
                        .iter()
                        .map(|p| ((p.stat_id, p.param), p.value))
                        .collect::<BTreeMap<_, _>>(),
                    output
                );
            }
            let selected = if source.source_param == AffixParameter::Missing {
                160
            } else {
                63
            };
            let mut output = BTreeMap::new();
            assert!(
                apply(
                    &mut output,
                    source,
                    &AffixRoll::Values(vec![(source.slot, selected)])
                )
                .unwrap()
            );
            assert_eq!(
                output[&(56, 0)],
                if source.source_param == AffixParameter::Missing {
                    160
                } else {
                    33
                }
            );
            assert_eq!(output[&(48, 0)], source.source_min.unwrap());
            assert_eq!(output[&(49, 0)], source.source_max.unwrap());
        }
    }
    #[settled_contract_test]
    fn malformed_composite_operands_and_channel_mirrors_fail_atomically() {
        let original = unique();
        for case in 0..15 {
            let mut m = copy(original);
            match case {
                0 => m.source_min = None,
                1 => m.source_max = Some(0),
                2 => m.source_param = AffixParameter::Integer(0),
                3 => m.resolved_parameter = Some(34),
                4 => m.source_param = AffixParameter::Text("33"),
                5 => m.stats = &original.stats[..6],
                6 => m.property_functions = &original.property_functions[..6],
                7 => {
                    m.stats = stats(original, |i, s| {
                        if i == 6 {
                            s.param = 1
                        }
                    })
                }
                8 => {
                    m.stats = stats(original, |i, s| {
                        if i == 6 {
                            s.max = 34
                        }
                    })
                }
                9 => {
                    m.stats = stats(original, |i, s| {
                        if i == 6 {
                            s.function = Some(1)
                        }
                    })
                }
                10 => {
                    m.property_functions = functions(original, |i, f| {
                        if i == 6 {
                            f.slot = 6
                        }
                    })
                }
                11 => {
                    m.property_functions = functions(original, |i, f| {
                        if i == 6 {
                            f.stat_name = Some("firemindam")
                        }
                    })
                }
                12 => {
                    m.property_functions = functions(original, |i, f| {
                        if i == 6 {
                            f.value = AffixParameter::Integer(1)
                        }
                    })
                }
                13 => {
                    m.property_functions = functions(original, |i, f| {
                        if i == 6 {
                            f.set_function = Some(2)
                        }
                    })
                }
                14 => {
                    m.stats = stats(original, |i, s| {
                        if i == 6 {
                            s.stat_id = 55
                        }
                    })
                }
                _ => unreachable!(),
            }
            rejected(&m, &AffixRoll::Minimum, "unsupported_damage_shape");
        }
        let mut missing = copy(runeword());
        missing.resolved_parameter = Some(55);
        rejected(&missing, &AffixRoll::Maximum, "unsupported_damage_shape");
    }
    #[settled_contract_test]
    fn every_overlap_late_encoding_failure_and_bad_roll_preserve_existing_output() {
        let source = unique();
        for (_, id) in policy::ELEMENTAL_DAMAGE_CHANNELS {
            let mut output = BTreeMap::from([((id, 0), 1), ((9, 0), 7)]);
            let before = output.clone();
            assert_eq!(
                apply(&mut output, source, &AffixRoll::Minimum)
                    .unwrap_err()
                    .code,
                "overlapping_elemental_damage"
            );
            assert_eq!(output, before);
        }
        let mut bad = copy(source);
        bad.source_min = Some(64);
        bad.stats = stats(source, |_, s| {
            if s.function == Some(15) {
                s.min = 64;
                s.max = 64
            }
        });
        rejected(&bad, &AffixRoll::Minimum, "encoding_range");
        let mut late = copy(source);
        late.source_param = AffixParameter::Integer(256);
        late.resolved_parameter = Some(256);
        late.stats = stats(source, |_, s| {
            if s.function == Some(17) {
                s.min = 256;
                s.max = 256
            }
        });
        rejected(&late, &AffixRoll::Minimum, "encoding_range");
        rejected(
            source,
            &AffixRoll::Values(vec![(source.slot, 64)]),
            "roll_out_of_range",
        );
        rejected(
            runeword(),
            &AffixRoll::Values(vec![(2, 161)]),
            "roll_out_of_range",
        );
        rejected(source, &AffixRoll::Values(vec![]), "missing_roll");
        let mut unrelated = copy(source);
        unrelated.code = "not-a-property";
        let mut output = BTreeMap::from([((9, 0), 7)]);
        let before = output.clone();
        assert!(!apply(&mut output, &unrelated, &AffixRoll::Minimum).unwrap());
        assert_eq!(output, before);
    }
    mod cold {
        use super::*;
        fn sources() -> Vec<&'static AffixCreationModifier> {
            let mut sources = Vec::new();
            for id in [256, 326] {
                sources.push(
                    crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES
                        .iter()
                        .find(|t| t.id == id)
                        .unwrap()
                        .primary
                        .iter()
                        .find(|m| m.code == policy::COLD_DAMAGE_PROPERTY_CODE)
                        .unwrap(),
                );
            }
            for id in [70, 97] {
                sources.push(
                    crate::data::runeword_construction::RUNEWORD_CREATION_TEMPLATES
                        .iter()
                        .find(|t| t.id == id)
                        .unwrap()
                        .effects
                        .iter()
                        .find(|m| m.code == policy::COLD_DAMAGE_PROPERTY_CODE)
                        .unwrap(),
                );
            }
            sources
        }
        #[settled_contract_test]
        fn actual_missing_cold_sources_keep_damage_fixed_and_roll_duration() {
            for source in sources() {
                let low = source.source_min.unwrap();
                let high = source.source_max.unwrap();
                for duration in [low, high, high - 1] {
                    let roll = AffixRoll::Values(vec![(source.slot, duration)]);
                    let mut output = BTreeMap::new();
                    assert!(apply(&mut output, source, &roll).unwrap());
                    assert_eq!(
                        output,
                        BTreeMap::from([((54, 0), low), ((55, 0), high), ((56, 0), duration)])
                    );
                    let p = super::super::super::ItemBuilder::template_damage_group_properties(
                        source, &roll,
                    )
                    .unwrap();
                    assert_eq!(p.len(), 3);
                    assert_eq!(
                        p.iter()
                            .map(|p| ((p.stat_id, p.param), p.value))
                            .collect::<BTreeMap<_, _>>(),
                        output
                    );
                }
            }
        }
        #[settled_contract_test]
        fn malformed_missing_cold_and_late_overlap_leave_output_exact() {
            for source in sources() {
                let mut mismatch = copy(source);
                mismatch.source_max = Some(source.source_max.unwrap() + 1);
                rejected(&mismatch, &AffixRoll::Minimum, "unsupported_damage_shape");
                let mut alias = copy(source);
                alias.source_param = AffixParameter::Integer(0);
                alias.resolved_parameter = Some(0);
                rejected(&alias, &AffixRoll::Minimum, "unsupported_damage_shape");
                let mut name = copy(source);
                name.property_functions = functions(source, |index, f| {
                    if index == 2 {
                        f.stat_name = Some("unrelated");
                    }
                });
                rejected(&name, &AffixRoll::Minimum, "unsupported_damage_shape");
                let mut output = BTreeMap::from([((9, 0), 7), ((56, 0), 19)]);
                let before = output.clone();
                assert_eq!(
                    apply(&mut output, source, &AffixRoll::Maximum)
                        .unwrap_err()
                        .code,
                    "overlapping_cold_damage"
                );
                assert_eq!(output, before);
            }
        }
    }

}

#[cfg(test)]
mod selected_key_skill_source_tests {
    use super::*;
    use crate::data::affix_construction::{AffixCreationStat, AffixPropertyFunction};
    use d2r_macros::settled_contract_test;
    fn sources() -> Vec<&'static AffixCreationModifier> {
        crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES
            .iter()
            .flat_map(|t| t.primary)
            .filter(|m| {
                policy::SELECTED_KEY_SKILL_PROPERTIES
                    .iter()
                    .any(|p| p.code == m.code)
            })
            .collect()
    }
    fn copy(m: &AffixCreationModifier) -> AffixCreationModifier {
        AffixCreationModifier {
            slot: m.slot,
            code: m.code,
            source_min: m.source_min,
            source_max: m.source_max,
            source_param: m.source_param,
            resolved_parameter: m.resolved_parameter,
            stats: m.stats,
            property_functions: m.property_functions,
        }
    }
    fn stats(
        m: &AffixCreationModifier,
        update: impl Fn(&mut AffixCreationStat),
    ) -> &'static [AffixCreationStat] {
        Box::leak(
            m.stats
                .iter()
                .map(|s| {
                    let mut s = AffixCreationStat {
                        stat_id: s.stat_id,
                        min: s.min,
                        max: s.max,
                        param: s.param,
                        function: s.function,
                        set_function: s.set_function,
                    };
                    update(&mut s);
                    s
                })
                .collect::<Vec<_>>()
                .into_boxed_slice(),
        )
    }
    fn functions(
        m: &AffixCreationModifier,
        update: impl Fn(&mut AffixPropertyFunction),
    ) -> &'static [AffixPropertyFunction] {
        Box::leak(
            m.property_functions
                .iter()
                .map(|f| {
                    let mut f = AffixPropertyFunction {
                        slot: f.slot,
                        function: f.function,
                        set_function: f.set_function,
                        stat_name: f.stat_name,
                        value: f.value,
                    };
                    update(&mut f);
                    f
                })
                .collect::<Vec<_>>()
                .into_boxed_slice(),
        )
    }
    fn rejected(m: &AffixCreationModifier, roll: &AffixRoll, code: &str) {
        let mut output = BTreeMap::from([((9, 0), 7)]);
        let before = output.clone();
        assert_eq!(
            apply_registered_skill_bonus(&mut output, m, roll)
                .unwrap_err()
                .code,
            code
        );
        assert_eq!(output, before);
    }
    #[settled_contract_test]
    fn all_thirty_three_live_keys_keep_fixed_bonus_and_distinct_parameters() {
        let sources = sources();
        assert_eq!(sources.len(), 2);
        let mut count = 0;
        for m in sources {
            let id = m.stats[0].stat_id;
            for key in m.source_min.unwrap()..=m.source_max.unwrap() {
                let roll = AffixRoll::Values(vec![(m.slot, key)]);
                let p = registered_skill_bonus_property(m, &roll).unwrap().unwrap();
                assert_eq!(
                    (p.stat_id, p.param, p.value, p.raw_value),
                    (id, key as u32, 3, 3)
                );
                let mut output = BTreeMap::new();
                assert!(apply_registered_skill_bonus(&mut output, m, &roll).unwrap());
                assert_eq!(output, BTreeMap::from([((id, key as u32), 3)]));
                count += 1;
            }
        }
        assert_eq!(count, 33);
    }
    #[settled_contract_test]
    fn invalid_sources_encoding_and_late_key_overlap_are_atomic() {
        for source in sources() {
            let mut mismatch = copy(source);
            mismatch.stats = stats(source, |s| s.param += 1);
            rejected(
                &mismatch,
                &AffixRoll::Minimum,
                "invalid_selected_key_operands",
            );
            let mut name = copy(source);
            name.property_functions = functions(source, |f| f.stat_name = Some("unrelated"));
            rejected(&name, &AffixRoll::Minimum, "invalid_selected_key_operands");
            let mut opcode = copy(source);
            opcode.property_functions = functions(source, |f| f.function = Some(0));
            rejected(
                &opcode,
                &AffixRoll::Minimum,
                "invalid_selected_key_operands",
            );
            let role = policy::SELECTED_KEY_SKILL_PROPERTIES
                .iter()
                .find(|p| p.code == source.code)
                .unwrap();
            let mut wide = copy(source);
            match role.bonus_source {
                policy::SelectedKeyBonusSource::ModifierParameter => {
                    wide.source_param = AffixParameter::Integer(8);
                    wide.resolved_parameter = Some(8);
                    wide.stats = stats(source, |s| s.param = 8);
                }
                policy::SelectedKeyBonusSource::PropertyValue => {
                    wide.property_functions =
                        functions(source, |f| f.value = AffixParameter::Integer(8));
                }
            }
            rejected(&wide, &AffixRoll::Minimum, "encoding_range");
            for invalid in [
                source.source_min.unwrap() - 1,
                source.source_max.unwrap() + 1,
            ] {
                rejected(
                    source,
                    &AffixRoll::Values(vec![(source.slot, invalid)]),
                    "roll_out_of_range",
                );
            }
            let key = source.source_min.unwrap() as u32;
            let mut output = BTreeMap::from([((9, 0), 7), ((role.stat_id, key), 6)]);
            let before = output.clone();
            assert_eq!(
                apply_registered_skill_bonus(&mut output, source, &AffixRoll::Minimum)
                    .unwrap_err()
                    .code,
                "overlapping_skill_effect"
            );
            assert_eq!(output, before);
        }
    }
}
