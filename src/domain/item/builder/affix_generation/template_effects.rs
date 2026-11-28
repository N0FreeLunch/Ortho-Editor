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
    if template.item_type == Some(policy::JEWEL_MINIMUM_DAMAGE_TYPE) {
        return Ok(policy::JEWEL_MINIMUM_DAMAGE_STATS.to_vec());
    }
    let unsupported = || error("unsupported_minimum_damage_host", item_code);
    let item_type = template.item_type.ok_or_else(unsupported)?;
    if !template.is_weapon {
        return Err(unsupported());
    }
    let base = get_base_item_spec(item_code).ok_or_else(unsupported)?;
    let throwable = THROWABLE_ITEM_TYPES.binary_search(&item_type).is_ok();
    if base.min_dmg == 0 || (throwable && base.min_dmg2h > 0) {
        return Err(unsupported());
    }
    let mut channels = vec![*primary];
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
    if !single_channel(modifier, opcode, id) {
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
            if matches!(family, CreationFamily::Affix { .. })
                && layer == i64::from(param)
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

pub(super) fn class_skill_property(
    modifier: &AffixCreationModifier,
    roll: &AffixRoll,
) -> Result<Option<ItemProperty>, AffixGenerationError> {
    let (opcode, stat_id) = policy::CLASS_SKILL_PROPERTY;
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
    let (Some(min), Some(max), AffixParameter::Integer(class)) =
        (modifier.source_min, modifier.source_max, source.value)
    else {
        return Err(invalid());
    };
    let class = u32::try_from(class).map_err(|_| invalid())?;
    if min < 1
        || min > max
        || !matches!(
            (&modifier.source_param, modifier.resolved_parameter),
            (AffixParameter::Missing, None) | (AffixParameter::Integer(0), Some(0))
        )
        || source.slot != 1
        || source.set_function.is_some_and(|set| set != 0)
        || !matches!(modifier.stats, [stat] if (stat.stat_id,stat.function,stat.param,stat.min,stat.max)==(stat_id,Some(opcode),0,min,max)
            && stat.set_function.is_none_or(|set| set == 0))
    {
        return Err(invalid());
    }
    encoded_property(stat_id, class, select_value(modifier, roll, min, max)?).map(Some)
}

pub(super) fn apply_parameterized_skill(
    output: &mut BTreeMap<(u32, u32), i32>,
    modifier: &AffixCreationModifier,
    roll: &AffixRoll,
    family: CreationFamily<'_>,
) -> Result<bool, AffixGenerationError> {
    let (code, opcode, id) = match modifier.code {
        code if code == policy::SKILL_TAB_PROPERTY.0 => policy::SKILL_TAB_PROPERTY,
        code if code == policy::SINGLE_SKILL_PROPERTY.0 && family == CreationFamily::Unique => {
            policy::SINGLE_SKILL_PROPERTY
        }
        _ => return Ok(false),
    };
    let invalid = || error("invalid_skill_operands", code);
    let (Some(min), Some(max), Some(source_param)) = (
        modifier.source_min,
        modifier.source_max,
        modifier.resolved_parameter,
    ) else {
        return Err(invalid());
    };
    if !(1..=max).contains(&min)
        || modifier.source_param != AffixParameter::Integer(i64::from(source_param))
        || !single_channel(modifier, opcode, id)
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

pub(super) fn apply(
    output: &mut BTreeMap<(u32, u32), i32>,
    modifier: &AffixCreationModifier,
    roll: &AffixRoll,
) -> Result<bool, AffixGenerationError> {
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
    let parameter_is_valid = if selected_affix {
        matches!(
            (modifier.source_param, modifier.resolved_parameter),
            (AffixParameter::Missing, None) | (AffixParameter::Integer(0), Some(0))
        )
    } else {
        modifier.resolved_parameter.is_none()
    };
    if min < 0
        || min > max
        || !parameter_is_valid
        || !matches!(modifier.property_functions, [source] if source.slot == 1
            && source.function == Some(opcode) && source.stat_name.is_none()
            && source.set_function.is_none_or(|set| set == 0) && source.value == AffixParameter::Missing)
        || modifier.stats.len() != channels.len()
        || !modifier.stats.iter().zip(channels).all(|(stat, id)| {
            (stat.stat_id, stat.param, stat.min, stat.max) == (id, 0, min, max)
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
    output.extend(properties.into_iter().map(|p| ((p.stat_id, p.param), p.value)));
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
