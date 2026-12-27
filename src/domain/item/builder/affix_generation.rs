//! Deterministic affix effects for explicitly selected source definitions.

use super::{ItemBuilder, PROPERTY_TERMINATOR_ID, property_terminator};
#[cfg(test)]
use crate::data::affix_construction::AFFIX_CREATION_DEFINITIONS;
use crate::data::affix_construction::{
    AffixCreationDefinition, AffixCreationModifier, AffixCreationStat, AffixParameter,
};
use crate::data::affix_creation_policy as policy;
use crate::data::generated::set_construction::{SET_CREATION_REJECTIONS, SET_CREATION_TEMPLATES};
use crate::data::generated::unique_construction::{
    UNIQUE_CREATION_REJECTIONS, UNIQUE_CREATION_TEMPLATES,
};
use crate::domain::item::affix_catalog::{
    creation_affix_matches_types, creation_affix_rejection, matching_creation_affixes,
};
use crate::domain::item::{
    Item, ItemEditorExt, ItemQuality, subdomains::affix::RareAffixSegment, type_hierarchy,
};
use crate::domain::stats::{ItemProperty, stat_cost};
use std::collections::{BTreeMap, HashSet};

mod automagic;
mod crafted_template;
mod low_quality;
mod runeword_template;
mod staffmods;
mod superior;
mod template_effects;
mod unique_effect_plan;
pub use low_quality::{LowQualityDurability, LowQualityPhysicalFields};
pub use staffmods::StaffmodChoice;
pub use superior::SuperiorPhysicalRoll;

#[derive(Clone, Copy, Eq, PartialEq)]
enum CreationFamily<'a> {
    Affix {
        item_level: Option<u8>,
        item_code: &'a str,
    },
    Set,
    Unique,
    Runeword,
    Crafted,
    AutoMagic,
}

/// A roll selects a modifier's scalar. For a fixed elemental tuple an explicit
/// slot value selects its fixed minimum damage or rate. For a fixed trigger it
/// selects the source chance. For a level-derived charged affix, the roll
/// selects initial current charges within its source-derived range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AffixRoll {
    Minimum,
    Maximum,
    /// Exactly one value for each source modifier slot, without duplicate slots.
    Values(Vec<(u32, i32)>),
}

/// Roll policies for the primary list and each numbered Set-item bonus list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetTemplateRoll {
    pub primary: AffixRoll,
    pub bonuses: [AffixRoll; 5],
}

impl Default for SetTemplateRoll {
    fn default() -> Self {
        Self {
            primary: AffixRoll::Minimum,
            bonuses: [const { AffixRoll::Minimum }; 5],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AffixChoice {
    pub id: u16,
    pub roll: AffixRoll,
}

impl AffixChoice {
    pub fn new(id: u16, roll: AffixRoll) -> Self {
        Self { id, roll }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AffixGenerationError {
    pub code: &'static str,
    pub detail: String,
}

impl std::fmt::Display for AffixGenerationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.detail)
    }
}
impl std::error::Error for AffixGenerationError {}

fn error(code: &'static str, detail: impl Into<String>) -> AffixGenerationError {
    AffixGenerationError {
        code,
        detail: detail.into(),
    }
}

fn definition(
    kind: &str,
    id: u16,
) -> Result<&'static AffixCreationDefinition, AffixGenerationError> {
    if let Some(rejected) = creation_affix_rejection(kind, u32::from(id)) {
        return Err(error(
            "rejected_definition",
            format!("{kind}:{id}: {:?}", rejected.reasons),
        ));
    }
    matching_creation_affixes(kind, id)
        .next()
        .ok_or_else(|| error("unknown_affix", format!("{kind}:{id}")))
}

fn encoded_property(id: u32, param: u32, value: i32) -> Result<ItemProperty, AffixGenerationError> {
    let cost = stat_cost(id).ok_or_else(|| error("unknown_stat", id.to_string()))?;
    let raw = i64::from(value) + i64::from(cost.save_add);
    if !(1..=32).contains(&cost.save_bits)
        || raw < 0
        || raw >= (1_i64 << cost.save_bits)
        || raw > i64::from(i32::MAX)
        || cost.save_param_bits > 32
        || u64::from(param) >= (1_u64 << cost.save_param_bits)
    {
        return Err(error(
            "encoding_range",
            format!("stat={id}, value={value}, param={param}"),
        ));
    }
    Ok(ItemProperty::new(
        id,
        cost.name.into(),
        param,
        raw as i32,
        value,
        Default::default(),
    ))
}

fn modifier_value(
    modifier: &AffixCreationModifier,
    roll: &AffixRoll,
) -> Result<i32, AffixGenerationError> {
    let first = modifier
        .stats
        .first()
        .ok_or_else(|| error("empty_modifier", modifier.code))?;
    // These admitted functions use one correlated scalar for every output channel.
    if modifier
        .stats
        .iter()
        .any(|s| s.min != first.min || s.max != first.max)
    {
        return Err(error("unsupported_roll_shape", modifier.code));
    }
    let (minimum, maximum) = if first.min <= first.max {
        (first.min, first.max)
    } else {
        ItemBuilder::ordinary_additive_modifier(modifier)
            .map(|(_, bounds)| bounds)
            .ok_or_else(|| error("unsupported_roll_shape", modifier.code))?
    };
    select_value(modifier, roll, minimum, maximum)
}

fn select_value(
    modifier: &AffixCreationModifier,
    roll: &AffixRoll,
    min: i32,
    max: i32,
) -> Result<i32, AffixGenerationError> {
    select_slot_value(roll, modifier.slot, modifier.code, min, max)
}

fn select_slot_value(
    roll: &AffixRoll,
    slot: u32,
    code: &str,
    min: i32,
    max: i32,
) -> Result<i32, AffixGenerationError> {
    let value = match roll {
        AffixRoll::Minimum => min,
        AffixRoll::Maximum => max,
        AffixRoll::Values(values) => values
            .iter()
            .find(|(selected, _)| *selected == slot)
            .map(|(_, v)| *v)
            .ok_or_else(|| error("missing_roll", slot.to_string()))?,
    };
    if !(min..=max).contains(&value) {
        return Err(error(
            "roll_out_of_range",
            format!("{code} slot{slot}: {value} outside {min}..={max}"),
        ));
    }
    Ok(value)
}

/// Flat damage can have different saved channels depending on the host weapon.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum FlatDamageAffix {
    Minimum,
    Maximum,
}

impl FlatDamageAffix {
    pub(crate) const KINDS: [Self; 2] = [Self::Minimum, Self::Maximum];

    pub(crate) fn for_modifier(modifier: &AffixCreationModifier) -> Option<Self> {
        Self::KINDS.into_iter().find(|kind| kind.matches(modifier))
    }

    pub(crate) fn matches(self, modifier: &AffixCreationModifier) -> bool {
        match self {
            Self::Minimum => matches!(modifier.property_functions, [source]
                if source.function == Some(policy::JEWEL_MINIMUM_DAMAGE_FUNCTION)),
            Self::Maximum => modifier.code == policy::FLAT_MAXIMUM_DAMAGE_PROPERTY.0,
        }
    }

    pub(crate) fn all_channels(self) -> &'static [u32] {
        match self {
            Self::Minimum => policy::JEWEL_MINIMUM_DAMAGE_STATS,
            Self::Maximum => &policy::FLAT_MAXIMUM_DAMAGE_PROPERTY.2,
        }
    }

    pub(crate) fn channels(
        self,
        modifier: &AffixCreationModifier,
        host: &str,
    ) -> Result<Vec<u32>, AffixGenerationError> {
        match self {
            Self::Minimum => template_effects::flat_minimum_damage_channels(modifier, host),
            Self::Maximum => template_effects::flat_maximum_damage_channels(modifier, host),
        }
    }
}

/// Damage fields written as one group by selected-affix manufacture and Forge.
#[derive(Clone, Copy)]
pub(crate) struct AffixDamageGroup {
    pub(crate) code: &'static str,
    channels: DamageGroupChannels,
    pub(crate) overlap_error: &'static str,
}

#[derive(Clone, Copy)]
enum DamageGroupChannels {
    Fixed(&'static [(u32, u32)]),
    SharedRoll(&'static [u32; 2]),
}

impl AffixDamageGroup {
    pub(crate) const POISON: Self = Self {
        code: policy::POISON_DAMAGE_PROPERTY_CODE,
        channels: DamageGroupChannels::Fixed(&policy::POISON_DAMAGE_CHANNELS),
        overlap_error: "overlapping_poison_damage",
    };

    pub(crate) const ENHANCED: Self = Self {
        code: policy::ENHANCED_DAMAGE_PROPERTY.0,
        channels: DamageGroupChannels::SharedRoll(&policy::ENHANCED_DAMAGE_PROPERTY.2),
        overlap_error: "overlapping_enhanced_damage",
    };

    pub(crate) const GROUPS: [Self; 5] = [
        Self::POISON,
        Self {
            code: policy::COLD_DAMAGE_PROPERTY_CODE,
            channels: DamageGroupChannels::Fixed(&policy::COLD_DAMAGE_CHANNELS),
            overlap_error: "overlapping_cold_damage",
        },
        Self {
            code: policy::FIRE_DAMAGE_PROPERTY_CODE,
            channels: DamageGroupChannels::Fixed(&policy::FIRE_DAMAGE_CHANNELS),
            overlap_error: "overlapping_fire_damage",
        },
        Self {
            code: policy::LIGHTNING_DAMAGE_PROPERTY_CODE,
            channels: DamageGroupChannels::Fixed(&policy::LIGHTNING_DAMAGE_CHANNELS),
            overlap_error: "overlapping_lightning_damage",
        },
        Self::ENHANCED,
    ];

    pub(crate) fn for_code(code: &str) -> Option<Self> {
        Self::GROUPS.into_iter().find(|group| group.matches(code))
    }

    pub(crate) fn for_template_code(code: &str) -> Option<Self> {
        Self::for_code(code).or_else(|| {
            [
                Self {
                    code: policy::NORMAL_DAMAGE_PROPERTY_CODE,
                    channels: DamageGroupChannels::Fixed(&policy::NORMAL_DAMAGE_CHANNELS),
                    overlap_error: "overlapping_normal_damage",
                },
                Self {
                    code: policy::ELEMENTAL_DAMAGE_PROPERTY_CODE,
                    channels: DamageGroupChannels::Fixed(&policy::ELEMENTAL_DAMAGE_CHANNELS),
                    overlap_error: "overlapping_elemental_damage",
                },
                Self {
                    code: policy::AUTOMAGIC_MAGIC_DAMAGE.0,
                    channels: DamageGroupChannels::Fixed(&policy::AUTOMAGIC_MAGIC_DAMAGE.1),
                    overlap_error: "overlapping_magic_damage",
                },
            ]
            .into_iter()
            .find(|group| group.matches(code))
        })
    }

    pub(crate) fn matches(self, code: &str) -> bool {
        code.eq_ignore_ascii_case(self.code)
    }

    pub(crate) fn contains(self, stat_id: u32) -> bool {
        match self.channels {
            DamageGroupChannels::Fixed(channels) => channels.iter().any(|&(_, id)| id == stat_id),
            DamageGroupChannels::SharedRoll(channels) => channels.contains(&stat_id),
        }
    }

    pub(crate) fn touches(self, modifier: &AffixCreationModifier) -> bool {
        self.matches(modifier.code) || modifier.stats.iter().any(|stat| self.contains(stat.stat_id))
    }

    pub(crate) fn roll_for_saved_group(
        self,
        item: &Item,
        modifier: &AffixCreationModifier,
    ) -> AffixRoll {
        if let DamageGroupChannels::SharedRoll([first, _]) = self.channels
            && let Some(property) = item
                .properties
                .iter()
                .find(|p| (p.stat_id, p.param) == (*first, 0))
        {
            return AffixRoll::Values(vec![(modifier.slot, property.value)]);
        }
        AffixRoll::Maximum
    }

    fn apply(
        self,
        output: &mut BTreeMap<(u32, u32), i32>,
        modifier: &AffixCreationModifier,
        roll: &AffixRoll,
    ) -> Result<(), AffixGenerationError> {
        if self.code == Self::POISON.code {
            add_poison_damage(output, modifier, roll)
        } else if matches!(self.channels, DamageGroupChannels::SharedRoll(_)) {
            template_effects::add_enhanced_damage(output, modifier, roll, true)
        } else if template_effects::apply(output, modifier, roll)? {
            Ok(())
        } else {
            Err(error("unsupported_damage_shape", modifier.code))
        }
    }
}

fn add_poison_damage(
    output: &mut BTreeMap<(u32, u32), i32>,
    modifier: &AffixCreationModifier,
    roll: &AffixRoll,
) -> Result<(), AffixGenerationError> {
    add_fixed_damage(
        output,
        modifier,
        roll,
        policy::POISON_DAMAGE_CHANNELS,
        "overlapping_poison_damage",
    )
}

fn add_fixed_damage(
    output: &mut BTreeMap<(u32, u32), i32>,
    modifier: &AffixCreationModifier,
    roll: &AffixRoll,
    channels: [(u32, u32); 3],
    overlap_error: &'static str,
) -> Result<(), AffixGenerationError> {
    let invalid = || error("unsupported_damage_shape", modifier.code);
    let (Some(min), Some(max), AffixParameter::Integer(duration)) = (
        modifier.source_min,
        modifier.source_max,
        modifier.source_param,
    ) else {
        return Err(invalid());
    };
    let duration = i32::try_from(duration).map_err(|_| invalid())?;
    if min < 0 || max < min || duration <= 0 || modifier.resolved_parameter != Some(duration as u32)
    {
        return Err(invalid());
    }
    add_fixed_damage_values(
        output,
        modifier,
        roll,
        &channels,
        &[min, max, duration],
        overlap_error,
    )
}

fn add_fixed_damage_values(
    output: &mut BTreeMap<(u32, u32), i32>,
    modifier: &AffixCreationModifier,
    roll: &AffixRoll,
    channels: &[(u32, u32)],
    values: &[i32],
    overlap_error: &'static str,
) -> Result<(), AffixGenerationError> {
    let invalid = || error("unsupported_damage_shape", modifier.code);
    let Some(&minimum) = values.first() else {
        return Err(invalid());
    };
    if modifier.stats.len() != channels.len()
        || modifier.property_functions.len() != channels.len()
        || values.len() != channels.len()
    {
        return Err(invalid());
    }
    select_value(modifier, roll, minimum, minimum)?;
    for (i, (&(opcode, id), &value)) in channels.iter().zip(values).enumerate() {
        let source = &modifier.property_functions[i];
        let stat = &modifier.stats[i];
        if source.function != Some(opcode)
            || source.slot != i as u32 + 1
            || source.set_function.is_some_and(|set| set != 0)
            || source.value != AffixParameter::Missing
            || stat.function != Some(opcode)
            || stat.set_function.is_some_and(|set| set != 0)
            || (stat.stat_id, stat.param, stat.min, stat.max) != (id, 0, value, value)
        {
            return Err(invalid());
        }
        if output.contains_key(&(id, 0)) {
            return Err(error(overlap_error, modifier.code));
        }
        encoded_property(id, 0, value)?;
    }
    output.extend(
        channels
            .iter()
            .zip(values)
            .map(|(&(_, id), &value)| ((id, 0), value)),
    );
    Ok(())
}

#[derive(Default)]
struct AppliedEffects {
    socket_capacity: Option<u8>,
    armor_defense_applications: u32,
    enhanced_damage_roll: Option<i32>,
}

fn add_effects(
    output: &mut BTreeMap<(u32, u32), i32>,
    modifiers: &[AffixCreationModifier],
    owner: &str,
    roll: &AffixRoll,
    item_types: &[&str],
    family: CreationFamily<'_>,
) -> Result<AppliedEffects, AffixGenerationError> {
    add_effects_with_flat_damage_host(output, modifiers, owner, roll, item_types, family, None)
}

fn add_effects_with_flat_damage_host(
    output: &mut BTreeMap<(u32, u32), i32>,
    modifiers: &[AffixCreationModifier],
    owner: &str,
    roll: &AffixRoll,
    item_types: &[&str],
    family: CreationFamily<'_>,
    flat_damage_host: Option<&str>,
) -> Result<AppliedEffects, AffixGenerationError> {
    if let AffixRoll::Values(values) = roll {
        let slots: HashSet<_> = values.iter().map(|(slot, _)| *slot).collect();
        if slots.len() != values.len()
            || slots.len() != modifiers.len()
            || modifiers.iter().any(|m| !slots.contains(&m.slot))
        {
            return Err(error("invalid_roll_slots", owner));
        }
    }
    let (item_level, affix_host) = match family {
        CreationFamily::Affix {
            item_level,
            item_code,
        } => (item_level, Some(item_code)),
        _ => (None, None),
    };
    let has_structural_sockets = matches!(
        family,
        CreationFamily::Unique | CreationFamily::Set | CreationFamily::Affix { .. }
    );
    let mut applied = AppliedEffects::default();
    let explicit_damage_slots = if family == CreationFamily::Unique {
        template_effects::apply_unique_explicit_damage(output, modifiers, roll)?
    } else {
        Vec::new()
    };
    for modifier in modifiers {
        if explicit_damage_slots.contains(&modifier.slot) {
            continue;
        }
        if let Some(property) = ItemBuilder::selected_indestructible_property(modifier, roll)? {
            let key = (property.stat_id, property.param);
            if output
                .get(&key)
                .is_some_and(|&value| value != property.value)
            {
                return Err(error("conflicting_indestructible_effect", owner));
            }
            output.insert(key, property.value);
            continue;
        }
        if has_structural_sockets && modifier.code == policy::UNIQUE_SOCKET_PROPERTY.0 {
            if applied.socket_capacity.is_some() {
                return Err(error("overlapping_socket_effects", owner));
            }
            applied.socket_capacity =
                Some(template_effects::socket_capacity(modifier, roll, family)?);
            continue;
        }
        if modifier.code == policy::POISON_DAMAGE_PROPERTY_CODE {
            add_poison_damage(output, modifier, roll)?;
            continue;
        }
        if template_effects::apply_charged_skill(output, modifier, roll, item_level)? {
            continue;
        }
        if matches!(
            family,
            CreationFamily::Affix { .. } | CreationFamily::Crafted
        ) && let Some(group) = AffixDamageGroup::for_code(modifier.code)
        {
            if group.code == AffixDamageGroup::ENHANCED.code {
                let (min, max) = template_effects::enhanced_damage_bounds(modifier, true)?;
                let value = select_value(modifier, roll, min, max)?;
                if applied.enhanced_damage_roll.replace(value).is_some() {
                    return Err(error(group.overlap_error, owner));
                }
            } else {
                group.apply(output, modifier, roll)?;
            }
            continue;
        }
        let use_template_codec = matches!(
            family,
            CreationFamily::Unique
                | CreationFamily::Runeword
                | CreationFamily::Crafted
                | CreationFamily::AutoMagic
                | CreationFamily::Set
        );
        if use_template_codec && template_effects::apply(output, modifier, roll)?
        {
            continue;
        }
        if matches!(family, CreationFamily::Affix { .. })
            && template_effects::apply_trigger(output, modifier, roll)?
        {
            continue;
        }
        if matches!(
            family,
            CreationFamily::Unique
                | CreationFamily::Runeword
                | CreationFamily::Affix { .. }
                | CreationFamily::Set
        )
            && template_effects::apply_class_skill(output, modifier, roll)?
        {
            continue;
        }
        if matches!(family, CreationFamily::Unique | CreationFamily::Runeword)
            && template_effects::apply_runeword_aura(output, modifier, roll)?
        {
            continue;
        }
        if template_effects::apply_parameterized_skill(output, modifier, roll, family)? {
            continue;
        }
        if family == CreationFamily::AutoMagic && automagic::apply_special(output, modifier, roll)?
        {
            continue;
        }
        let flat_damage = affix_host
            .or(flat_damage_host)
            .and_then(|host| FlatDamageAffix::for_modifier(modifier).map(|kind| (kind, host)));
        let functions = modifier.property_functions;
        let jewel_minimum = functions.len() == 1
            && functions[0].function == Some(policy::JEWEL_MINIMUM_DAMAGE_FUNCTION)
            && item_types.contains(&policy::JEWEL_MINIMUM_DAMAGE_TYPE);
        let ordinary = !functions.is_empty()
            && functions.iter().all(|f| {
                f.function
                    .is_some_and(|opcode| policy::ADDITIVE_AFFIX_FUNCTIONS.contains(&opcode))
                    && f.set_function.is_none_or(|set| set == 0)
            })
            && modifier
                .stats
                .iter()
                .all(|stat| stat.set_function.is_none_or(|set| set == 0));
        let speed_properties = match family {
            CreationFamily::Affix { .. } => policy::AFFIX_SPEED_PROPERTIES,
            CreationFamily::AutoMagic => &[][..],
            CreationFamily::Runeword => &[policy::RUNEWORD_ATTACK_SPEED_PROPERTY][..],
            CreationFamily::Set => policy::AFFIX_SPEED_PROPERTIES,
            CreationFamily::Unique => policy::AFFIX_SPEED_PROPERTIES,
            CreationFamily::Crafted => policy::CRAFTED_SPEED_PROPERTIES,
        };
        let speed_extra: &[(&str, u32, u32)] = match family {
            CreationFamily::Unique | CreationFamily::Set => policy::UNIQUE_EXTRA_SPEED_PROPERTIES,
            _ => &[],
        };
        let speed_requires_source_proof = affix_host.is_some() || family == CreationFamily::Set;
        let speed = speed_properties
            .iter()
            .chain(speed_extra.iter())
            .any(|&(code, opcode, id)| {
                if modifier.code != code || !template_effects::single_channel(modifier, opcode, id)
                {
                    return false;
                }
                let stat = &modifier.stats[0];
                stat.param == 0
                    && (!speed_requires_source_proof
                        || (modifier.source_param == AffixParameter::Missing
                            && modifier.resolved_parameter.is_none()
                            && stat.min > 0
                            && modifier.source_min == Some(stat.min)
                            && modifier.source_max == Some(stat.max)
                            && stat_cost(id).is_some_and(|cost| {
                                modifier.property_functions[0].stat_name == Some(cost.name)
                            })))
            });
        if !ordinary && !jewel_minimum && !speed && flat_damage.is_none() {
            return Err(error(
                "unsupported_property_function",
                format!("{owner} slot{} {}", modifier.slot, modifier.code),
            ));
        }
        if !matches!(family, CreationFamily::Affix { .. }) && modifier.source_min.is_none() {
            let parameter_sets_value = modifier
                .resolved_parameter
                .and_then(|param| i32::try_from(param).ok())
                .filter(|&param| param > 0)
                .is_some_and(|param| {
                    modifier.stats.iter().all(|stat| {
                        stat.function == Some(policy::PARAMETER_VALUE_FUNCTION)
                            && (stat.min, stat.max, stat.param) == (param, param, 0)
                    })
                });
            if !parameter_sets_value {
                return Err(error(
                    "missing_source_value",
                    format!("{owner} slot{} {}", modifier.slot, modifier.code),
                ));
            }
        }
        let value = modifier_value(modifier, roll)?;
        let (defense_code, defense_stat) = policy::SUPERIOR_DEFENSE_PERCENT;
        if modifier.code == defense_code
            && value > 0
            && template_effects::single_channel(modifier, 2, defense_stat)
            && modifier.stats[0].param == 0
        {
            applied.armor_defense_applications += 1;
        }
        let mut effects = Vec::new();
        if let Some((kind, item_code)) = flat_damage {
            effects.extend(
                kind.channels(modifier, item_code)?
                    .into_iter()
                    .map(|id| (id, 0)),
            );
        } else if jewel_minimum {
            if modifier.stats.len() != 1
                || modifier.stats[0].stat_id != policy::JEWEL_MINIMUM_DAMAGE_STATS[0]
                || modifier.stats[0].param != 0
                || value <= 0
                || modifier.stats[0].min <= 0
            {
                return Err(error("unsupported_damage_shape", modifier.code));
            }
            effects.extend(policy::JEWEL_MINIMUM_DAMAGE_STATS.iter().map(|id| (*id, 0)));
        } else {
            let (ignore_code, ignore_func, ignore_stat) = policy::UNIQUE_IGNORE_TARGET_AC_PROPERTY;
            effects.extend(modifier.stats.iter().map(|s| {
                let param = if family == CreationFamily::Unique
                    && modifier.code == ignore_code
                    && s.stat_id == ignore_stat
                    && s.function == Some(ignore_func)
                    && s.param == 1
                    && stat_cost(s.stat_id).is_some_and(|c| c.save_param_bits == 0)
                {
                    0
                } else {
                    s.param
                };
                (s.stat_id, param)
            }));
        }
        for key in effects {
            if has_structural_sockets && key.0 == policy::UNIQUE_SOCKET_PROPERTY.2 {
                return Err(error("unsupported_socket_stat", modifier.code));
            }
            let explicit_auto_channel = family == CreationFamily::AutoMagic
                && policy::AUTOMAGIC_EXPLICIT_CHANNELS.contains(&(modifier.code, key.0))
                && key.1 == 0
                && template_effects::single_channel(modifier, 1, key.0);
            if policy::POISON_DAMAGE_CHANNELS
                .iter()
                .any(|&(_, id)| id == key.0)
                && !explicit_auto_channel
            {
                return Err(error("unsupported_poison_channel", modifier.code));
            }
            if (matches!(
                family,
                CreationFamily::Unique
                    | CreationFamily::Runeword
                    | CreationFamily::Crafted
                    | CreationFamily::AutoMagic
            ) && template_effects::reserved_channel(key.0)
                && !explicit_auto_channel)
                || (matches!(family, CreationFamily::Runeword | CreationFamily::Unique)
                    && key.0 == policy::CLASS_SKILL_PROPERTY.1)
                || (family == CreationFamily::Unique && key.0 == policy::SINGLE_SKILL_PROPERTY.2)
                || key.0 == policy::SKILL_TAB_PROPERTY.2
            {
                return Err(error(
                    "unsupported_paired_or_trigger_channel",
                    modifier.code,
                ));
            }
            let combined = output
                .get(&key)
                .copied()
                .unwrap_or(0)
                .checked_add(value)
                .ok_or_else(|| error("value_overflow", modifier.code))?;
            encoded_property(key.0, key.1, combined)?;
            output.insert(key, combined);
        }
    }
    Ok(applied)
}

fn finish_properties(
    output: BTreeMap<(u32, u32), i32>,
) -> Result<Vec<ItemProperty>, AffixGenerationError> {
    let mut properties = output
        .into_iter()
        .map(|((id, param), value)| encoded_property(id, param, value))
        .collect::<Result<Vec<_>, _>>()?;
    properties.push(property_terminator());
    Ok(properties)
}

fn checked_template_id(id: u16) -> Result<u32, AffixGenerationError> {
    use crate::data::generated::layout_policy::ItemAffixWireWidths;

    let identity = u32::from(id);
    if identity >= 1_u32 << ItemAffixWireWidths::UNIQUE_OR_SET_ID {
        return Err(error("template_id_width", id.to_string()));
    }
    Ok(identity)
}

fn generate_set_list(
    modifiers: &[AffixCreationModifier],
    owner: &str,
    roll: &AffixRoll,
    types: &[&str],
    host: &str,
    primary: bool,
) -> Result<(Vec<ItemProperty>, Option<u8>), AffixGenerationError> {
    let mut output = BTreeMap::new();
    let effects = add_effects_with_flat_damage_host(
        &mut output,
        modifiers,
        owner,
        roll,
        types,
        CreationFamily::Set,
        Some(host),
    )?;
    if !primary && effects.socket_capacity.is_some() {
        return Err(error("unsupported_set_bonus_socket_effect", owner));
    }
    Ok((finish_properties(output)?, effects.socket_capacity))
}

#[derive(Debug)]
struct SetTemplateEffects {
    primary: Vec<ItemProperty>,
    flags: [bool; 5],
    bonuses: Vec<Vec<ItemProperty>>,
    socket_capacity: Option<u8>,
}

fn generate_set_template_effects(
    source: &crate::data::generated::set_construction::SetCreationTemplate,
    rolls: &SetTemplateRoll,
    types: &[&str],
    host: &str,
) -> Result<SetTemplateEffects, AffixGenerationError> {
    let id = source.id;
    let conditional = match source.add_func {
        None | Some(0) => false,
        Some(function) if function == policy::SET_ITEM_BONUS_ADD_FUNCTION => true,
        Some(1)
            if u16::try_from(id)
                .ok()
                .and_then(crate::domain::item::specification::lookup_set_item)
                .filter(|row| row.add_func == 1 && row.code == source.code)
                .is_some_and(|row| {
                    let members: Vec<_> = crate::data::sets::get_set_items(row.set_id).collect();
                    (2..=6).contains(&members.len())
                        && members.iter().any(|member| member.id == id)
                        && members.iter().enumerate().all(|(index, member)| {
                            members[..index].iter().all(|other| other.id != member.id)
                        })
                        && source
                            .bonuses
                            .iter()
                            .enumerate()
                            .all(|(ordinal, list)| list.is_empty() || ordinal < members.len() - 1)
                }) =>
        {
            true
        }
        _ => {
            return Err(error(
                "unsupported_set_activation",
                format!("set:{id} add func {:?}", source.add_func),
            ));
        }
    };
    let (mut primary, mut socket_capacity) = generate_set_list(
        source.primary,
        &format!("set:{id} primary"),
        &rolls.primary,
        types,
        host,
        true,
    )?;
    let mut ordinary: BTreeMap<_, _> = primary
        .iter()
        .filter(|property| property.stat_id != PROPERTY_TERMINATOR_ID)
        .map(|property| ((property.stat_id, property.param), property.value))
        .collect();
    let mut bonuses = Vec::new();
    for (index, (list, roll)) in source.bonuses.iter().zip(&rolls.bonuses).enumerate() {
        let owner = format!("set:{id} bonus {}", index + 1);
        if !list.is_empty() {
            if conditional {
                let (properties, _) = generate_set_list(list, &owner, roll, types, host, false)?;
                bonuses.push(properties);
            } else {
                let effects = add_effects_with_flat_damage_host(
                    &mut ordinary,
                    list,
                    &owner,
                    roll,
                    types,
                    CreationFamily::Set,
                    Some(host),
                )?;
                if let Some(capacity) = effects.socket_capacity
                    && socket_capacity.replace(capacity).is_some()
                {
                    return Err(error("overlapping_socket_effects", owner));
                }
            }
        } else if matches!(roll, AffixRoll::Values(values) if !values.is_empty()) {
            return Err(error("invalid_roll_slots", owner));
        }
    }
    if !conditional {
        primary = finish_properties(ordinary)?;
    }
    Ok(SetTemplateEffects {
        primary,
        flags: if conditional {
            source.bonuses.map(|list| !list.is_empty())
        } else {
            [false; 5]
        },
        bonuses,
        socket_capacity,
    })
}

impl ItemBuilder {
    pub(crate) fn selected_indestructible_property(
        modifier: &AffixCreationModifier,
        roll: &AffixRoll,
    ) -> Result<Option<ItemProperty>, AffixGenerationError> {
        let (code, opcode, id) = policy::INDESTRUCTIBLE_PROPERTY;
        if modifier.code != code {
            return Ok(None);
        }
        if !template_effects::single_channel(modifier, opcode, id)
            || modifier.stats[0].param != 0
            || (modifier.stats[0].min, modifier.stats[0].max) != (1, 1)
            || modifier.source_param != AffixParameter::Missing
            || modifier.resolved_parameter.is_some()
            || !stat_cost(id).is_some_and(|cost| {
                cost.save_bits == 1 && cost.save_param_bits == 0 && cost.save_add == 0
            })
        {
            return Err(error("unsupported_indestructible_shape", modifier.code));
        }
        let value = select_value(modifier, roll, 1, 1)?;
        encoded_property(id, 0, value).map(Some)
    }

    pub(crate) fn ordinary_additive_modifier(
        modifier: &AffixCreationModifier,
    ) -> Option<(&AffixCreationStat, (i32, i32))> {
        let ([stat], [function]) = (modifier.stats, modifier.property_functions) else {
            return None;
        };
        let mapped_speed = policy::AFFIX_SPEED_PROPERTIES
            .iter()
            .chain(policy::CRAFTED_SPEED_PROPERTIES)
            .any(|&(code, opcode, id)| {
                modifier.code == code && function.function == Some(opcode) && stat.stat_id == id
            })
            && function.slot == 1
            && function.value == AffixParameter::Missing
            && modifier.source_param == AffixParameter::Missing
            && modifier.resolved_parameter.is_none()
            && stat.param == 0
            && stat.min > 0
            && stat.min <= stat.max
            && stat_cost(stat.stat_id).is_some_and(|cost| {
                (1..=32).contains(&cost.save_bits)
                    && cost.save_param_bits == 0
                    && function.stat_name == Some(cost.name)
            });
        let ordinary = (function
            .function
            .is_some_and(|opcode| policy::ADDITIVE_AFFIX_FUNCTIONS.contains(&opcode))
            || mapped_speed)
            && function.function == stat.function
            && function.set_function.is_none_or(|set| set == 0)
            && stat.set_function.is_none_or(|set| set == 0)
            && modifier.source_min == Some(stat.min)
            && modifier.source_max == Some(stat.max);
        if !ordinary {
            return None;
        }
        // Descending negative scalars differ from packed chance/level operands.
        if stat.min > stat.max
            && !(stat.min < 0
                && stat.max < 0
                && stat.param == 0
                && function.slot == 1
                && function.value == AffixParameter::Missing
                && modifier.source_param == AffixParameter::Missing
                && modifier.resolved_parameter.is_none()
                && stat_cost(stat.stat_id).is_some_and(|cost| cost.signed))
        {
            return None;
        }
        Some((stat, (stat.min.min(stat.max), stat.min.max(stat.max))))
    }

    fn plain_quality_context(
        &self,
        context_error: &'static str,
    ) -> Result<Vec<&'static str>, AffixGenerationError> {
        use crate::data::generated::layout_policy::D2rV3ItemHeaderFlags;

        let types = self.affix_creation_context()?;
        let item = &self.item;
        let code = item.body.code.trim();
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
                .any(|p| p.stat_id != PROPERTY_TERMINATOR_ID || p.is_opaque)
        {
            return Err(error(context_error, code));
        }
        Ok(types)
    }

    fn affix_creation_context(&self) -> Result<Vec<&'static str>, AffixGenerationError> {
        if self.item.has_class_specific_data || self.item.class_specific_bits.is_some() {
            return Err(error(
                "automatic_affix_order",
                "Apply AutoMagic after generating the primary affixes",
            ));
        }
        self.affix_augmentation_context()
    }

    fn validate_affix_augmentation_context(item: &Item) -> Result<(), AffixGenerationError> {
        if item.header.save_is_alpha
            || item.header.is_compact
            || !item.header.is_identified
            || item.body.d2r_v3_auxiliary.as_ref().is_none_or(|a| {
                a.save_version != policy::AFFIX_CREATION_SAVE_VERSION || a.concealed_stats.is_some()
            })
            || item.header.is_runeword
            || !item.set_attributes.is_empty()
            || !item.runeword_attributes.is_empty()
        {
            return Err(error(
                "unsupported_item_context",
                "Expected an identified noncompact public V3 item with no Set/runeword owner",
            ));
        }
        Ok(())
    }

    fn affix_augmentation_context(&self) -> Result<Vec<&'static str>, AffixGenerationError> {
        Self::validate_affix_augmentation_context(&self.item)?;
        let types = type_hierarchy::get_all_item_types(&self.item.body.code);
        if types.is_empty() {
            return Err(error("unknown_item_code", &self.item.body.code));
        }
        Ok(types)
    }

    fn add_selected_affixes(
        &mut self,
        output: &mut BTreeMap<(u32, u32), i32>,
        types: &[&str],
        choices: &[Option<AffixChoice>],
        rare: bool,
        fixed_enhanced_damage: Option<i32>,
    ) -> Result<u32, AffixGenerationError> {
        if choices.iter().all(Option::is_none) {
            return Err(error("empty_selection", "Select at least one affix"));
        }
        let mut groups = HashSet::new();
        let mut socket_roll = None;
        let mut armor_defense_applications = 0;
        let mut enhanced_damage = fixed_enhanced_damage;
        for (slot, choice) in choices.iter().enumerate() {
            let Some(choice) = choice else {
                continue;
            };
            let kind = if slot.is_multiple_of(2) { "prefix" } else { "suffix" };
            let def = definition(kind, choice.id)?;
            if !def.spawnable {
                return Err(error("disabled_affix", format!("{kind}:{}", choice.id)));
            }
            if rare && !def.rare {
                return Err(error("not_rare_eligible", format!("{kind}:{}", choice.id)));
            }
            if !creation_affix_matches_types(def, types) {
                return Err(error(
                    "ineligible_item_type",
                    format!("{} {kind}:{}", self.item.body.code, choice.id),
                ));
            }
            if def.group != 0 && !groups.insert((kind, def.group)) {
                return Err(error(
                    "duplicate_affix_group",
                    format!("{kind}:{}", def.group),
                ));
            }
            let applied = add_effects(
                output,
                def.modifiers,
                &format!("{kind}:{}", def.id),
                &choice.roll,
                types,
                CreationFamily::Affix {
                    item_level: self.item.header.level,
                    item_code: &self.item.body.code,
                },
            )?;
            armor_defense_applications += applied.armor_defense_applications;
            if let Some(roll) = applied.enhanced_damage_roll {
                let total = enhanced_damage
                    .unwrap_or_default()
                    .checked_add(roll)
                    .ok_or_else(|| error("enhanced_damage_overflow", &self.item.body.code))?;
                enhanced_damage = Some(total);
            }
            if let Some(roll) = applied.socket_capacity
                && socket_roll.replace(roll).is_some()
            {
                return Err(error("overlapping_socket_effects", &self.item.body.code));
            }
        }
        if let Some(total) = enhanced_damage {
            template_effects::write_enhanced_damage(output, total)?;
        }
        if let Some(roll) = socket_roll {
            let limit = Self::socket_affix_host_limit(&self.item, types)?;
            Self::set_affix_socket_capacity(&mut self.item, roll.min(limit))?;
        }
        Ok(armor_defense_applications)
    }

    fn socket_affix_host_limit(item: &Item, types: &[&str]) -> Result<u8, AffixGenerationError> {
        let code = item.body.code.trim();
        item.header
            .level
            .and_then(|level| {
                crate::domain::item::socket_policy::v3_socket_limit(code, types.to_vec(), level)
            })
            .ok_or_else(|| error("affix_socket_capacity", code))
    }

    fn set_affix_socket_capacity(
        item: &mut Item,
        capacity: u8,
    ) -> Result<(), AffixGenerationError> {
        let filled = item.socketed_items.len();
        if capacity == 0
            || item.header.is_socketed != item.sockets.is_some()
            || item.sockets.is_some_and(|existing| existing != capacity)
            || filled > usize::from(item.sockets.unwrap_or(0))
            || usize::from(item.num_socketed_items) != filled
            || item
                .body
                .d2r_v3_auxiliary
                .as_ref()
                .is_some_and(|aux| usize::from(aux.filled_sockets) != filled)
        {
            return Err(error("affix_socket_capacity", &item.body.code));
        }
        if item.sockets.is_none() {
            item.edit().set_sockets(capacity).commit();
        }
        Ok(())
    }

    /// Applies a selected socket modifier to an existing item without replacing its properties.
    pub(crate) fn apply_socket_affix_effect(
        item: &mut Item,
        types: &[&str],
        modifier: &AffixCreationModifier,
        reapplying: bool,
    ) -> Result<(), AffixGenerationError> {
        Self::validate_affix_augmentation_context(item)?;
        if item
            .properties
            .iter()
            .chain(&item.stats.properties)
            .any(|property| property.stat_id == policy::UNIQUE_SOCKET_PROPERTY.2)
        {
            return Err(error("affix_socket_property_conflict", &item.body.code));
        }
        let allowed = Self::socket_affix_capacity_range(item, types, modifier)?;
        let capacity = if let Some(existing) = item.sockets.filter(|_| reapplying) {
            if !allowed.contains(&existing) {
                return Err(error("affix_socket_capacity", &item.body.code));
            }
            existing
        } else {
            *allowed.end()
        };
        Self::set_affix_socket_capacity(item, capacity)
    }

    pub(crate) fn socket_affix_capacity_range(
        item: &Item,
        types: &[&str],
        modifier: &AffixCreationModifier,
    ) -> Result<std::ops::RangeInclusive<u8>, AffixGenerationError> {
        let limit = Self::socket_affix_host_limit(item, types)?;
        let family = CreationFamily::Affix {
            item_level: item.header.level,
            item_code: &item.body.code,
        };
        let raw_min = template_effects::socket_capacity(modifier, &AffixRoll::Minimum, family)?;
        let raw_max = template_effects::socket_capacity(modifier, &AffixRoll::Maximum, family)?;
        Ok(raw_min.min(limit)..=raw_max.min(limit))
    }

    pub(crate) fn selected_trigger_property(
        modifier: &AffixCreationModifier,
        roll: &AffixRoll,
    ) -> Result<Option<ItemProperty>, AffixGenerationError> {
        template_effects::trigger_property(modifier, roll)
    }

    pub(crate) fn selected_charged_property(
        modifier: &AffixCreationModifier,
        roll: &AffixRoll,
        item_level: Option<u8>,
    ) -> Result<Option<ItemProperty>, AffixGenerationError> {
        template_effects::charged_skill_property(modifier, roll, item_level)
    }

    pub(crate) fn selected_class_skill_property(
        modifier: &AffixCreationModifier,
        roll: &AffixRoll,
    ) -> Result<Option<ItemProperty>, AffixGenerationError> {
        template_effects::class_skill_property(modifier, roll)
    }

    pub(crate) fn selected_registered_skill_bonus_property(
        modifier: &AffixCreationModifier,
        roll: &AffixRoll,
    ) -> Result<Option<ItemProperty>, AffixGenerationError> {
        template_effects::registered_skill_bonus_property(modifier, roll)
    }

    pub(crate) fn template_damage_group_properties(
        modifier: &AffixCreationModifier,
        roll: &AffixRoll,
    ) -> Result<Vec<ItemProperty>, AffixGenerationError> {
        let group = AffixDamageGroup::for_template_code(modifier.code)
            .ok_or_else(|| error("unsupported_damage_shape", modifier.code))?;
        let mut output = BTreeMap::new();
        if group.code == AffixDamageGroup::POISON.code {
            add_poison_damage(&mut output, modifier, roll)?;
        } else if !template_effects::apply(&mut output, modifier, roll)? {
            return Err(error("unsupported_damage_shape", modifier.code));
        }
        output
            .into_iter()
            .map(|((id, param), value)| encoded_property(id, param, value))
            .collect()
    }

    pub(crate) fn selected_damage_group_properties(
        modifier: &AffixCreationModifier,
        roll: &AffixRoll,
    ) -> Result<Vec<ItemProperty>, AffixGenerationError> {
        let mut output = BTreeMap::new();
        let group = AffixDamageGroup::for_code(modifier.code)
            .ok_or_else(|| error("unsupported_damage_shape", modifier.code))?;
        group.apply(&mut output, modifier, roll)?;
        output
            .into_iter()
            .map(|((id, param), value)| encoded_property(id, param, value))
            .collect()
    }

    pub(crate) fn selected_enhanced_damage_bounds(
        modifier: &AffixCreationModifier,
    ) -> Result<(i32, i32), AffixGenerationError> {
        template_effects::enhanced_damage_bounds(modifier, true)
    }

    pub(crate) fn enhanced_damage_properties(
        value: i32,
    ) -> Result<[ItemProperty; 2], AffixGenerationError> {
        template_effects::enhanced_damage_properties(value)
    }

    fn generate_affix_properties(
        &mut self,
        choices: &[Option<AffixChoice>],
        rare: bool,
    ) -> Result<Vec<ItemProperty>, AffixGenerationError> {
        let types = self.affix_creation_context()?;
        let mut output = BTreeMap::new();
        let selected_defense =
            self.add_selected_affixes(&mut output, &types, choices, rare, None)?;
        self.apply_generated_armor_defense(selected_defense, 0)?;
        finish_properties(output)
    }

    fn apply_generated_armor_defense(
        &mut self,
        selected_applications: u32,
        recipe_applications: u32,
    ) -> Result<(), AffixGenerationError> {
        let Some(source) = self.generated_armor_defense else {
            return Ok(());
        };

        let mut defense = source.ordinary;
        if source.maximum != 0 {
            // A selected modifier raises the ordinary defense before Ethereal conversion.
            if selected_applications != 0 {
                defense = source.maximum + selected_applications;
                if self.item.header.is_ethereal {
                    defense = super::ethereal_defense(defense);
                }
            }
            // Cube modifiers are applied to the resulting item, one increase per effect.
            if recipe_applications != 0 {
                defense = defense.max(source.maximum) + recipe_applications;
            }
        }
        if !crate::domain::stats::fits_unsigned_save_field(31, defense) {
            return Err(error("affix_defense_width", &self.item.body.code));
        }
        self.item.set_defense(Some(defense));
        Ok(())
    }

    fn with_template_identity(self, quality: ItemQuality, id: u16) -> Self {
        self.quality(quality)
            .unique_or_set_id(Some(id))
            .magic_affixes(None, None)
            .rare_affixes(RareAffixSegment::default())
            .quality_subtype(None)
    }

    fn with_template_base(self, source_code: &str) -> Result<Self, AffixGenerationError> {
        let current = self.item.body.code.trim();
        if current.is_empty() {
            Ok(self.code(format!("{source_code: <4}")))
        } else if current == source_code {
            Ok(self)
        } else {
            Err(error(
                "template_base_mismatch",
                format!("{current} != {source_code}"),
            ))
        }
    }

    /// Creates the base code, primary effects, and source socket capacity of a public V3 Unique.
    /// Physical base values, placement, identity and layout inputs belong to the caller.
    pub fn generated_unique_template(
        self,
        id: u16,
        roll: &AffixRoll,
    ) -> Result<Self, AffixGenerationError> {
        self.generated_unique_template_with_base_policy(id, roll, false)
    }

    /// Creates a public V3 Unique item from a source template.
    /// When `allow_base_mismatch` is `true` (Free mode), keeps a non-empty
    /// existing item base code instead of requiring it to match `source.code`.
    pub fn generated_unique_template_with_base_policy(
        self,
        id: u16,
        roll: &AffixRoll,
        allow_base_mismatch: bool,
    ) -> Result<Self, AffixGenerationError> {
        let identity = checked_template_id(id)?;
        if let Some((_, reason)) = UNIQUE_CREATION_REJECTIONS
            .iter()
            .find(|(key, _)| *key == identity)
        {
            return Err(error("rejected_unique_template", *reason));
        }
        let source = UNIQUE_CREATION_TEMPLATES
            .iter()
            .find(|row| row.id == identity)
            .ok_or_else(|| error("unknown_unique_template", id.to_string()))?;
        if !source.spawnable {
            return Err(error("disabled_unique_template", id.to_string()));
        }
        let mut builder = if allow_base_mismatch && !self.item.body.code.trim().is_empty() {
            self
        } else {
            self.with_template_base(source.code)?
        };
        let types = builder.affix_creation_context()?;
        if builder.item.set_list_count != 0
            || builder
                .item
                .body
                .d2r_v3_auxiliary
                .as_ref()
                .is_some_and(|a| a.set_property_flags.is_some())
            || !builder.item.stats.set_attributes.is_empty()
            || !builder.item.stats.runeword_attributes.is_empty()
        {
            return Err(error(
                "unsupported_item_context",
                "Unique creation requires no prior bonus-list owner",
            ));
        }
        let mut output = BTreeMap::new();
        let socket_capacity = add_effects_with_flat_damage_host(
            &mut output,
            source.primary,
            &format!("unique:{id}"),
            roll,
            &types,
            CreationFamily::Unique,
            Some(builder.item.body.code.trim()),
        )?
        .socket_capacity;
        if let Some(capacity) = socket_capacity {
            let item = &mut builder.item;
            let effective_code = if allow_base_mismatch {
                item.body.code.trim()
            } else {
                source.code
            };
            let limit = item.header.level.and_then(|level| {
                crate::domain::item::socket_policy::v3_socket_limit(effective_code, types, level)
            });
            let capacity = match limit {
                Some(limit) if limit > 0 => capacity.min(limit),
                _ => {
                    return Err(error(
                        "unique_socket_capacity",
                        format!("unique:{id} capacity={capacity}"),
                    ));
                }
            };
            if item.sockets.is_some_and(|existing| existing != capacity)
                || item.header.is_socketed != item.sockets.is_some()
                || item.num_socketed_items != 0
                || !item.socketed_items.is_empty()
                || item
                    .body
                    .d2r_v3_auxiliary
                    .as_ref()
                    .is_some_and(|aux| aux.filled_sockets != 0)
            {
                return Err(error(
                    "unique_socket_capacity",
                    format!("unique:{id} capacity={capacity}"),
                ));
            }
            item.edit().set_sockets(capacity);
        }
        Ok(builder
            .with_template_identity(ItemQuality::Unique, id)
            .properties(finish_properties(output)?)
            .properties_complete(true))
    }

    /// Creates an identified public V3 Set item using its source template.
    /// The template supplies the base code when the builder has no code, and
    /// supplies all primary properties and item-owned bonus lists.
    pub fn generated_set_template(
        self,
        id: u16,
        rolls: &SetTemplateRoll,
    ) -> Result<Self, AffixGenerationError> {
        let identity = checked_template_id(id)?;
        if let Some((_, reason)) = SET_CREATION_REJECTIONS
            .iter()
            .find(|(key, _)| *key == identity)
        {
            return Err(error("rejected_set_template", *reason));
        }
        let source = SET_CREATION_TEMPLATES
            .iter()
            .find(|row| row.id == identity)
            .ok_or_else(|| error("unknown_set_template", id.to_string()))?;
        if !source.spawnable {
            return Err(error("disabled_set_template", id.to_string()));
        }
        let mut builder = self.with_template_base(source.code)?;
        let types = builder.affix_creation_context()?;
        let SetTemplateEffects {
            primary,
            flags,
            bonuses,
            socket_capacity,
        } = generate_set_template_effects(source, rolls, &types, builder.item.body.code.trim())?;
        if let Some(raw) = socket_capacity {
            let invalid = || error("set_socket_capacity", format!("set:{id} capacity={raw}"));
            let limit =
                Self::socket_affix_host_limit(&builder.item, &types).map_err(|_| invalid())?;
            if builder.item.num_socketed_items != 0
                || !builder.item.socketed_items.is_empty()
                || builder
                    .item
                    .body
                    .d2r_v3_auxiliary
                    .as_ref()
                    .is_some_and(|aux| aux.filled_sockets != 0)
            {
                return Err(invalid());
            }
            Self::set_affix_socket_capacity(&mut builder.item, raw.min(limit))
                .map_err(|_| invalid())?;
        }
        builder
            .with_template_identity(ItemQuality::Set, id)
            .properties(primary)
            .properties_complete(true)
            .d2r_v3_set_data(flags, bonuses)
            .map_err(|detail| error("unsupported_item_context", detail))
    }

    /// Resolves effects and replaces the entire primary property list.
    /// This is deterministic construction, independent of random affix selection.
    pub fn generated_magic_affixes(
        mut self,
        prefix: Option<AffixChoice>,
        suffix: Option<AffixChoice>,
    ) -> Result<Self, AffixGenerationError> {
        let choices = [prefix, suffix];
        let properties = self.generate_affix_properties(&choices, false)?;
        let [prefix, suffix] = choices;
        Ok(self
            .quality(ItemQuality::Magic)
            .magic_affixes(
                Some(prefix.as_ref().map_or(0, |a| a.id)),
                Some(suffix.as_ref().map_or(0, |a| a.id)),
            )
            .rare_affixes(RareAffixSegment::default())
            .unique_or_set_id(None)
            .properties(properties)
            .properties_complete(true))
    }

    /// Alternating prefix/suffix slots; replaces the entire primary property list.
    pub fn generated_rare_affixes(
        mut self,
        names: [u8; 2],
        choices: [Option<AffixChoice>; 6],
    ) -> Result<Self, AffixGenerationError> {
        let properties = self.generate_affix_properties(&choices, true)?;
        Ok(self
            .quality(ItemQuality::Rare)
            .magic_affixes(None, None)
            .unique_or_set_id(None)
            .finish_named_affixes(names, choices, properties))
    }

    fn finish_named_affixes(
        self,
        names: [u8; 2],
        choices: [Option<AffixChoice>; 6],
        properties: Vec<ItemProperty>,
    ) -> Self {
        self.rare_affixes(RareAffixSegment {
            names: names.map(Some),
            affixes: choices.map(|choice| choice.map(|affix| affix.id)),
        })
        .properties(properties)
        .properties_complete(true)
    }
}

#[cfg(test)]
fn copy_modifier(source: &AffixCreationModifier) -> AffixCreationModifier {
    AffixCreationModifier { ..*source }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod set_template_codec_routing_tests;

#[cfg(test)]
mod set_speed_source_validation_tests;

#[cfg(test)]
mod set_socket_source_tests;

#[cfg(test)]
mod set_minimum_host_tests;

#[cfg(test)]
mod set_unconditional_source_tests;

#[cfg(test)]
mod set_member_activation_source_tests;


#[cfg(test)]
mod unique_aura_source_tests;

#[cfg(test)]
mod template_damage_range_source_tests;
