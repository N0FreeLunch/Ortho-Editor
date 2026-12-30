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
use super::copy_modifier;

#[cfg(test)]
mod unique_explicit_damage_tests;

#[cfg(test)]
mod property_parameter_bonus_tests;

#[cfg(test)]
mod registered_skill_bonus_tests;

#[cfg(test)]
mod unique_explicit_poison_tests;

#[cfg(test)]
mod set_single_skill_source_tests;

#[cfg(test)]
mod set_ed_parameter_source_tests;

#[cfg(test)]
mod unique_explicit_cold_tests;

#[cfg(test)]
mod unique_single_skill_source_tests;
#[cfg(test)]
mod unique_socket_source_tests;
#[cfg(test)]
mod reanimate_source_tests;

#[cfg(test)]
mod elemental_damage_source_tests;

#[cfg(test)]
mod selected_key_skill_source_tests;
