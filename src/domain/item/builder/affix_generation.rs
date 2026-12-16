//! Deterministic affix effects for explicitly selected source definitions.

use super::ItemBuilder;
use crate::data::affix_construction::{
    AFFIX_CREATION_DEFINITIONS, AFFIX_CREATION_REJECTIONS, AffixCreationDefinition,
    AffixCreationModifier, AffixCreationStat, AffixParameter,
};
use crate::data::affix_creation_policy as policy;
use crate::data::generated::set_construction::{SET_CREATION_REJECTIONS, SET_CREATION_TEMPLATES};
use crate::data::generated::unique_construction::{
    UNIQUE_CREATION_REJECTIONS, UNIQUE_CREATION_TEMPLATES,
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
    if let Some(rejected) = AFFIX_CREATION_REJECTIONS
        .iter()
        .find(|a| a.kind == kind && a.id == u32::from(id))
    {
        return Err(error(
            "rejected_definition",
            format!("{kind}:{id}: {:?}", rejected.reasons),
        ));
    }
    AFFIX_CREATION_DEFINITIONS
        .iter()
        .find(|a| a.kind == kind && a.id == u32::from(id))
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

pub(super) fn property_terminator() -> ItemProperty {
    let width = crate::data::generated::layout_policy::LEGACY_PROPERTY_STREAM_POLICY.stat_id_bits;
    ItemProperty::new(
        (1_u32 << width) - 1,
        "terminator".into(),
        0,
        0,
        0,
        Default::default(),
    )
}

fn checked_template_id(id: u16) -> Result<u32, AffixGenerationError> {
    use crate::data::generated::layout_policy::ItemAffixWireWidths;

    let identity = u32::from(id);
    if identity >= 1_u32 << ItemAffixWireWidths::UNIQUE_OR_SET_ID {
        return Err(error("template_id_width", id.to_string()));
    }
    Ok(identity)
}

fn selected_named_affixes(choices: &[Option<AffixChoice>; 6]) -> Vec<(&'static str, &AffixChoice)> {
    choices
        .iter()
        .enumerate()
        .filter_map(|(i, a)| {
            a.as_ref()
                .map(|a| (if i % 2 == 0 { "prefix" } else { "suffix" }, a))
        })
        .collect::<Vec<_>>()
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
    let terminator = property_terminator().stat_id;
    let mut ordinary: BTreeMap<_, _> = primary
        .iter()
        .filter(|property| property.stat_id != terminator)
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
        use crate::data::generated::layout_policy::{
            D2rV3ItemHeaderFlags, LEGACY_PROPERTY_STREAM_POLICY,
        };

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
        selected: &[(&str, &AffixChoice)],
        rare: bool,
        fixed_enhanced_damage: Option<i32>,
    ) -> Result<u32, AffixGenerationError> {
        if selected.is_empty() {
            return Err(error("empty_selection", "Select at least one affix"));
        }
        let mut groups = HashSet::new();
        let mut socket_roll = None;
        let mut armor_defense_applications = 0;
        let mut enhanced_damage = fixed_enhanced_damage;
        for (kind, choice) in selected {
            let def = definition(kind, choice.id)?;
            if !def.spawnable {
                return Err(error("disabled_affix", format!("{kind}:{}", choice.id)));
            }
            if rare && !def.rare {
                return Err(error("not_rare_eligible", format!("{kind}:{}", choice.id)));
            }
            if (!def.include_types.is_empty()
                && !def.include_types.iter().any(|t| types.contains(t)))
                || def.exclude_types.iter().any(|t| types.contains(t))
            {
                return Err(error(
                    "ineligible_item_type",
                    format!("{} {kind}:{}", self.item.body.code, choice.id),
                ));
            }
            if def.group != 0 && !groups.insert((*kind, def.group)) {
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
        selected: &[(&str, &AffixChoice)],
        rare: bool,
    ) -> Result<Vec<ItemProperty>, AffixGenerationError> {
        let types = self.affix_creation_context()?;
        let mut output = BTreeMap::new();
        let selected_defense =
            self.add_selected_affixes(&mut output, &types, selected, rare, None)?;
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
            .quality(ItemQuality::Unique)
            .unique_or_set_id(Some(id))
            .magic_affixes(None, None)
            .rare_affixes(RareAffixSegment::default())
            .quality_subtype(None)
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
            .quality(ItemQuality::Set)
            .unique_or_set_id(Some(id))
            .magic_affixes(None, None)
            .rare_affixes(RareAffixSegment::default())
            .quality_subtype(None)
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
        let mut selected = Vec::new();
        if let Some(choice) = &prefix {
            selected.push(("prefix", choice));
        }
        if let Some(choice) = &suffix {
            selected.push(("suffix", choice));
        }
        let properties = self.generate_affix_properties(&selected, false)?;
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
        let selected = selected_named_affixes(&choices);
        let properties = self.generate_affix_properties(&selected, true)?;
        let affixes = std::array::from_fn(|i| choices[i].as_ref().map(|a| a.id));
        Ok(self
            .quality(ItemQuality::Rare)
            .magic_affixes(None, None)
            .unique_or_set_id(None)
            .rare_affixes(RareAffixSegment {
                names: names.map(Some),
                affixes,
            })
            .properties(properties)
            .properties_complete(true))
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod set_template_codec_routing_tests {
    use super::*;
    use d2r_macros::settled_contract_test;
    fn source(id: u32) -> &'static crate::data::set_construction::SetCreationTemplate {
        SET_CREATION_TEMPLATES.iter().find(|t| t.id == id).unwrap()
    }
    fn run(
        output: &mut BTreeMap<(u32, u32), i32>,
        mods: &[AffixCreationModifier],
        roll: &AffixRoll,
    ) -> Result<AppliedEffects, AffixGenerationError> {
        add_effects(
            output,
            mods,
            "set-route",
            roll,
            &type_hierarchy::get_all_item_types("wsp"),
            CreationFamily::Set,
        )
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
    #[settled_contract_test]
    fn set_template_codec_routing_keeps_complete_primary_and_conditional_roles() {
        let mut out = BTreeMap::new();
        run(&mut out, source(22).primary, &AffixRoll::Minimum).unwrap();
        assert_eq!(out.get(&(17, 0)), Some(&50));
        assert_eq!(out.get(&(18, 0)), Some(&50));
        assert_eq!(out.get(&(83, 3)), Some(&1));
        let mut bonus = BTreeMap::new();
        run(&mut bonus, source(46).bonuses[0], &AffixRoll::Maximum).unwrap();
        assert_eq!(bonus, BTreeMap::from([((17, 0), 50), ((18, 0), 50)]));
        let mut cold = BTreeMap::new();
        run(&mut cold, source(49).bonuses[0], &AffixRoll::Minimum).unwrap();
        assert_eq!(
            cold,
            BTreeMap::from([((54, 0), 25), ((55, 0), 75), ((56, 0), 75)])
        );
    }
    #[settled_contract_test]
    fn set_template_codec_routing_validates_variable_ed_without_claiming_full_template_support() {
        let m = source(83)
            .primary
            .iter()
            .find(|m| m.code == policy::ENHANCED_DAMAGE_PROPERTY.0)
            .unwrap();
        for (roll, value) in [(AffixRoll::Minimum, 200), (AffixRoll::Maximum, 240)] {
            let mut out = BTreeMap::from([((39, 0), 40)]);
            run(&mut out, std::slice::from_ref(m), &roll).unwrap();
            assert_eq!(
                out,
                BTreeMap::from([((17, 0), value), ((18, 0), value), ((39, 0), 40)])
            );
        }
        let mut out = BTreeMap::from([((39, 0), 40)]);
        let before = out.clone();
        assert!(
            run(
                &mut out,
                std::slice::from_ref(m),
                &AffixRoll::Values(vec![(m.slot, 241)])
            )
            .is_err()
        );
        assert_eq!(out, before);
    }
    #[settled_contract_test]
    fn set_template_codec_routing_retains_shape_overlap_and_width_guards() {
        let original = source(22)
            .primary
            .iter()
            .find(|m| m.code == policy::ENHANCED_DAMAGE_PROPERTY.0)
            .unwrap();
        for case in 0..3 {
            let mut m = copy(original);
            if case == 0 {
                m.stats = &m.stats[..1];
            } else if case == 1 {
                m.resolved_parameter = Some(1);
            } else {
                m.source_min = Some(512);
                m.source_max = Some(512);
                m.stats = Box::leak(
                    m.stats
                        .iter()
                        .map(|s| AffixCreationStat {
                            stat_id: s.stat_id,
                            min: 512,
                            max: 512,
                            param: s.param,
                            function: s.function,
                            set_function: s.set_function,
                        })
                        .collect::<Vec<_>>()
                        .into_boxed_slice(),
                );
            }
            let mut out = BTreeMap::from([((39, 0), 40)]);
            let before = out.clone();
            assert!(run(&mut out, &[m], &AffixRoll::Minimum).is_err());
            assert_eq!(out, before);
        }
        let mut out = BTreeMap::from([((18, 0), 1)]);
        let before = out.clone();
        assert!(
            run(
                &mut out,
                std::slice::from_ref(original),
                &AffixRoll::Minimum
            )
            .is_err()
        );
        assert_eq!(out, before);
    }
}

#[cfg(test)]
mod set_speed_source_validation_tests {
    use super::*;
    use d2r_macros::settled_contract_test;
    fn registered(m: &AffixCreationModifier) -> bool {
        policy::AFFIX_SPEED_PROPERTIES
            .iter()
            .chain(policy::UNIQUE_EXTRA_SPEED_PROPERTIES.iter())
            .any(|&(code, _, _)| m.code == code)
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
    fn run(
        output: &mut BTreeMap<(u32, u32), i32>,
        m: &AffixCreationModifier,
    ) -> Result<AppliedEffects, AffixGenerationError> {
        add_effects(
            output,
            std::slice::from_ref(m),
            "set-speed",
            &AffixRoll::Minimum,
            &[],
            CreationFamily::Set,
        )
    }
    fn source() -> AffixCreationModifier {
        copy(
            &SET_CREATION_TEMPLATES
                .iter()
                .find(|t| t.id == 137)
                .unwrap()
                .bonuses[0][0],
        )
    }
    #[settled_contract_test]
    fn set_speed_source_validation_routes_every_observed_alias_and_retains_logical_raw_offset() {
        let mut codes = HashSet::new();
        for m in SET_CREATION_TEMPLATES
            .iter()
            .flat_map(|t| {
                t.primary
                    .iter()
                    .chain(t.bonuses.iter().flat_map(|s| s.iter()))
            })
            .filter(|m| registered(m))
        {
            codes.insert(m.code);
            for roll in [AffixRoll::Minimum, AffixRoll::Maximum] {
                let mut out = BTreeMap::new();
                add_effects(
                    &mut out,
                    std::slice::from_ref(m),
                    "set-speed",
                    &roll,
                    &[],
                    CreationFamily::Set,
                )
                .unwrap();
                let fields = finish_properties(out).unwrap();
                let p = fields
                    .iter()
                    .find(|p| p.stat_id == m.stats[0].stat_id)
                    .unwrap();
                let value = if roll == AffixRoll::Minimum {
                    m.source_min.unwrap()
                } else {
                    m.source_max.unwrap()
                };
                assert_eq!((p.param, p.value, p.raw_value), (0, value, value + 20));
            }
        }
        assert_eq!(codes.len(), 14);
    }
    #[settled_contract_test]
    fn set_speed_source_validation_rejects_malformed_operand_name_bounds_and_shape() {
        for case in 0..8 {
            let mut m = source();
            match case {
                0 => m.source_param = AffixParameter::Integer(1),
                1 => m.resolved_parameter = Some(1),
                2 => m.source_min = None,
                3 => m.source_min = Some(29),
                4 => {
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
                5 | 6 => {
                    let f = &m.property_functions[0];
                    m.property_functions = Box::leak(
                        vec![crate::data::affix_construction::AffixPropertyFunction {
                            slot: if case == 5 { 2 } else { f.slot },
                            function: f.function,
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
                7 => {
                    m.source_min = Some(0);
                    let s = &m.stats[0];
                    m.stats = Box::leak(
                        vec![AffixCreationStat {
                            stat_id: s.stat_id,
                            min: 0,
                            max: s.max,
                            param: 0,
                            function: s.function,
                            set_function: s.set_function,
                        }]
                        .into_boxed_slice(),
                    );
                }
                _ => unreachable!(),
            };
            let mut out = BTreeMap::from([((39, 0), 40)]);
            let before = out.clone();
            assert!(run(&mut out, &m).is_err(), "case {case}");
            assert_eq!(out, before);
        }
    }
    #[settled_contract_test]
    fn set_speed_source_validation_keeps_unknown_alias_and_width_guards() {
        for unknown in [false, true] {
            let mut m = source();
            if unknown {
                m.code = "unregistered-speed";
            } else {
                m.source_min = Some(108);
                m.source_max = Some(108);
                let s = &m.stats[0];
                m.stats = Box::leak(
                    vec![AffixCreationStat {
                        stat_id: s.stat_id,
                        min: 108,
                        max: 108,
                        param: 0,
                        function: s.function,
                        set_function: s.set_function,
                    }]
                    .into_boxed_slice(),
                );
            }
            let mut out = BTreeMap::from([((39, 0), 40)]);
            let before = out.clone();
            assert!(run(&mut out, &m).is_err());
            assert_eq!(out, before);
        }
    }
}

#[cfg(test)]
mod set_socket_source_tests {
    use super::*;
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
    fn source(id: u32) -> &'static AffixCreationModifier {
        SET_CREATION_TEMPLATES
            .iter()
            .find(|t| t.id == id)
            .unwrap()
            .primary
            .iter()
            .find(|m| m.code == policy::UNIQUE_SOCKET_PROPERTY.0)
            .unwrap()
    }
    #[settled_contract_test]
    fn set_socket_source_routes_every_actual_range_and_fixed_parameter_without_stat194() {
        let mut count = 0;
        for t in SET_CREATION_TEMPLATES {
            for m in t
                .primary
                .iter()
                .chain(t.bonuses.iter().flat_map(|s| s.iter()))
                .filter(|m| m.code == policy::UNIQUE_SOCKET_PROPERTY.0)
            {
                count += 1;
                for roll in [AffixRoll::Minimum, AffixRoll::Maximum] {
                    let (fields, capacity) = generate_set_list(
                        std::slice::from_ref(m),
                        "set-socket",
                        &roll,
                        &[],
                        t.code,
                        true,
                    )
                    .unwrap();
                    let expected = (if roll == AffixRoll::Minimum {
                        m.source_min
                    } else {
                        m.source_max
                    })
                    .unwrap_or(m.resolved_parameter.unwrap_or(0) as i32);
                    assert_eq!(capacity, Some(expected as u8));
                    assert!(fields.iter().all(|p| p.stat_id != 194));
                }
            }
        }
        assert_eq!(count, 9);
        assert_eq!(
            template_effects::socket_capacity(
                source(84),
                &AffixRoll::Minimum,
                CreationFamily::Unique
            )
            .unwrap(),
            3
        );
    }
    #[settled_contract_test]
    fn set_socket_source_rejects_malformed_duplicate_unknown_and_conditional_roles() {
        for case in 0..7 {
            let mut m = copy(source(if case == 6 { 84 } else { 66 }));
            match case {
                0 => m.source_min = None,
                1 => {
                    m.source_param = AffixParameter::Integer(1);
                    m.resolved_parameter = Some(1);
                }
                2 => {
                    let f = &m.property_functions[0];
                    m.property_functions = Box::leak(
                        vec![crate::data::affix_construction::AffixPropertyFunction {
                            slot: f.slot,
                            function: f.function,
                            set_function: f.set_function,
                            stat_name: Some("wrong"),
                            value: f.value,
                        }]
                        .into_boxed_slice(),
                    );
                }
                3 | 4 | 5 => {
                    let s = &m.stats[0];
                    let value = if case == 5 { 16 } else { s.min };
                    if case == 5 {
                        m.source_min = Some(16);
                        m.source_max = Some(16);
                    }
                    m.stats = Box::leak(
                        vec![AffixCreationStat {
                            stat_id: s.stat_id,
                            min: value,
                            max: if case == 5 { 16 } else { s.max },
                            param: if case == 4 { 1 } else { s.param },
                            function: if case == 3 { Some(1) } else { s.function },
                            set_function: s.set_function,
                        }]
                        .into_boxed_slice(),
                    );
                }
                6 => m.resolved_parameter = Some(4),
                _ => unreachable!(),
            };
            let mut out = BTreeMap::from([((39, 0), 40)]);
            let before = out.clone();
            assert!(
                add_effects(
                    &mut out,
                    std::slice::from_ref(&m),
                    "set-socket-invalid",
                    &AffixRoll::Minimum,
                    &[],
                    CreationFamily::Set
                )
                .is_err(),
                "case{case}"
            );
            assert_eq!(out, before);
        }
        let first = copy(source(66));
        let mut second = copy(&first);
        second.slot += 100;
        let mut out = BTreeMap::from([((39, 0), 40)]);
        let before = out.clone();
        assert_eq!(
            add_effects(
                &mut out,
                &[copy(&first), second],
                "duplicate",
                &AffixRoll::Minimum,
                &[],
                CreationFamily::Set
            )
            .err()
            .unwrap()
            .code,
            "overlapping_socket_effects"
        );
        assert_eq!(out, before);
        assert_eq!(
            generate_set_list(
                std::slice::from_ref(&first),
                "conditional",
                &AffixRoll::Minimum,
                &[],
                "dr8",
                false
            )
            .unwrap_err()
            .code,
            "unsupported_set_bonus_socket_effect"
        );
        let mut unknown = copy(&first);
        unknown.code = "unknown-socket";
        assert!(
            add_effects(
                &mut out,
                &[unknown],
                "unknown",
                &AffixRoll::Minimum,
                &[],
                CreationFamily::Set
            )
            .is_err()
        );
        assert_eq!(out, before);
    }
    #[settled_contract_test]
    fn set_socket_source_requires_coherent_empty_physical_context_and_retains_equal_capacity() {
        use crate::projection::manufacture::{
            ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy, manufacture_v3_item,
        };
        let normal = manufacture_v3_item(
            &ManufactureItemSpec {
                code: "9mt".into(),
                kind: ManufactureKind::ManufactureNormal,
                roll: ManufactureRollPolicy::RollMinimum,
                item_level: Some(85),
                quantity: None,
                ethereal: false,
                sockets: None,
                staffmods: vec![],
                automagic_row_id: None,
                graphics: None,
            },
            0xA1310001,
        )
        .unwrap();
        let rolls = SetTemplateRoll {
            primary: AffixRoll::Maximum,
            bonuses: [const { AffixRoll::Maximum }; 5],
        };
        for case in 0..5 {
            let mut item = normal.clone();
            match case {
                0 => item.header.level = None,
                1 => item.sockets = Some(3),
                2 => {
                    item.edit().set_sockets(2).commit();
                }
                3 => item.num_socketed_items = 1,
                4 => item.body.d2r_v3_auxiliary.as_mut().unwrap().filled_sockets = 1,
                _ => unreachable!(),
            };
            assert_eq!(
                ItemBuilder::with_item(item)
                    .generated_set_template(68, &rolls)
                    .unwrap_err()
                    .code,
                "set_socket_capacity",
                "case{case}"
            );
        }
        let mut preallocated = normal.clone();
        preallocated.edit().set_sockets(3).commit();
        let item = ItemBuilder::with_item(preallocated)
            .generated_set_template(68, &rolls)
            .unwrap()
            .build();
        assert_eq!(item.sockets, Some(3));
        assert!(item.socketed_items.is_empty());
        assert!(item.properties.iter().all(|p| p.stat_id != 194));
    }
}

#[cfg(test)]
mod set_minimum_host_tests {
    use super::*;
    use crate::data::affix_construction::AffixPropertyFunction;
    use d2r_macros::settled_contract_test;
    fn source(id: u32) -> &'static AffixCreationModifier {
        SET_CREATION_TEMPLATES
            .iter()
            .find(|t| t.id == id)
            .unwrap()
            .primary
            .iter()
            .find(|m| m.code == "dmg-min")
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
    #[settled_contract_test]
    fn set_minimum_host_selects_all_actual_source_channels_for_either_list_owner() {
        let mut count = 0;
        for t in SET_CREATION_TEMPLATES {
            for m in t
                .primary
                .iter()
                .chain(t.bonuses.iter().flat_map(|s| s.iter()))
                .filter(|m| m.code == "dmg-min")
            {
                count += 1;
                for primary in [false, true] {
                    for roll in [AffixRoll::Minimum, AffixRoll::Maximum] {
                        let (properties, capacity) = generate_set_list(
                            std::slice::from_ref(m),
                            "minimum-source",
                            &roll,
                            &[],
                            t.code,
                            primary,
                        )
                        .unwrap();
                        assert!(capacity.is_none());
                        let expected = if t.id == 12 {
                            vec![21, 23, 159]
                        } else {
                            vec![21]
                        };
                        assert_eq!(
                            properties
                                .iter()
                                .filter(|p| p.stat_id != 511)
                                .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
                                .collect::<Vec<_>>(),
                            expected
                                .iter()
                                .map(|&id| (id, 0, m.source_min.unwrap(), m.source_min.unwrap()))
                                .collect::<Vec<_>>()
                        );
                    }
                }
            }
        }
        assert_eq!(count, 3);
    }
    #[settled_contract_test]
    fn set_minimum_host_preserves_source_shape_and_first_field_width_rejections() {
        for case in 0..14 {
            let mut m = copy(source(12));
            let old = &m.stats[0];
            let mut s = AffixCreationStat {
                stat_id: old.stat_id,
                min: old.min,
                max: old.max,
                param: old.param,
                function: old.function,
                set_function: old.set_function,
            };
            let old = &m.property_functions[0];
            let mut f = AffixPropertyFunction {
                slot: old.slot,
                function: old.function,
                set_function: old.set_function,
                stat_name: old.stat_name,
                value: old.value,
            };
            match case {
                0 => m.source_min = None,
                1 => m.source_max = None,
                2 => m.source_param = AffixParameter::Integer(1),
                3 => m.resolved_parameter = Some(1),
                4 => s.param = 1,
                5 => s.stat_id = 22,
                6 => s.function = Some(1),
                7 => f.slot = 2,
                8 => f.stat_name = Some("mindamage"),
                9 => f.value = AffixParameter::Integer(1),
                10 => s.set_function = Some(1),
                11 => f.set_function = Some(1),
                12 => {
                    m.source_min = Some(64);
                    m.source_max = Some(64);
                    s.min = 64;
                    s.max = 64;
                }
                13 => {}
                _ => unreachable!(),
            }
            m.stats = Box::leak(if case == 13 { vec![] } else { vec![s] }.into_boxed_slice());
            m.property_functions = Box::leak(vec![f].into_boxed_slice());
            let mut output = BTreeMap::from([((39, 0), 40)]);
            let before = output.clone();
            assert!(
                add_effects_with_flat_damage_host(
                    &mut output,
                    std::slice::from_ref(&m),
                    "invalid-minimum",
                    &AffixRoll::Minimum,
                    &[],
                    CreationFamily::Set,
                    Some("tbl")
                )
                .is_err(),
                "case{case}"
            );
            assert_eq!(output, before, "case{case}");
        }
        assert!(
            generate_set_list(
                std::slice::from_ref(source(12)),
                "unknown-host",
                &AffixRoll::Minimum,
                &[],
                "not-a-game-code",
                true
            )
            .is_err()
        );
    }
    #[settled_contract_test]
    fn set_minimum_host_reuses_registered_host_solver_and_keeps_missing_context_explicit() {
        let m = source(13);
        for (host, expected) in [
            ("dgr", vec![21]),
            ("gax", vec![23]),
            ("flb", vec![21, 23]),
            ("tax", vec![21, 159]),
            ("rin", vec![21, 23, 159]),
        ] {
            let mut set = BTreeMap::new();
            let mut unique = BTreeMap::new();
            add_effects_with_flat_damage_host(
                &mut set,
                std::slice::from_ref(m),
                "set-host",
                &AffixRoll::Minimum,
                &[],
                CreationFamily::Set,
                Some(host),
            )
            .unwrap();
            add_effects_with_flat_damage_host(
                &mut unique,
                std::slice::from_ref(m),
                "unique-host",
                &AffixRoll::Minimum,
                &[],
                CreationFamily::Unique,
                Some(host),
            )
            .unwrap();
            assert_eq!(set, unique);
            assert_eq!(
                set.keys()
                    .map(|&(id, param)| {
                        assert_eq!(param, 0);
                        id
                    })
                    .collect::<Vec<_>>(),
                expected
            );
        }
        let mut output = BTreeMap::from([((39, 0), 40)]);
        let before = output.clone();
        assert_eq!(
            add_effects(
                &mut output,
                std::slice::from_ref(m),
                "missing-host",
                &AffixRoll::Minimum,
                &[],
                CreationFamily::Set
            )
            .err()
            .unwrap()
            .code,
            "unsupported_property_function"
        );
        assert_eq!(output, before);
    }
}

#[cfg(test)]
mod set_unconditional_source_tests {
    use super::*;
    use crate::data::generated::set_construction::SetCreationTemplate;
    use d2r_macros::settled_contract_test;

    fn source(id: u32) -> &'static SetCreationTemplate {
        SET_CREATION_TEMPLATES.iter().find(|t| t.id == id).unwrap()
    }
    fn mode(t: &SetCreationTemplate, add_func: Option<u32>) -> SetCreationTemplate {
        SetCreationTemplate {
            id: t.id,
            code: t.code,
            spawnable: t.spawnable,
            add_func,
            primary: t.primary,
            bonuses: t.bonuses,
        }
    }
    fn rows(properties: &[ItemProperty]) -> Vec<(u32, u32, i32, i32)> {
        properties
            .iter()
            .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
            .collect()
    }

    #[settled_contract_test]
    fn all_unconditional_sources_preserve_default_zero_equivalence_and_conditional_controls() {
        let actual: Vec<_> = SET_CREATION_TEMPLATES
            .iter()
            .filter(|t| {
                matches!(t.add_func, None | Some(0)) && t.bonuses.iter().any(|l| !l.is_empty())
            })
            .collect();
        assert_eq!(actual.iter().map(|t| t.id).collect::<Vec<_>>(), vec![2, 88]);
        for t in actual {
            let a =
                generate_set_template_effects(t, &SetTemplateRoll::default(), &[], t.code).unwrap();
            let b = generate_set_template_effects(
                &mode(t, Some(0)),
                &SetTemplateRoll::default(),
                &[],
                t.code,
            )
            .unwrap();
            assert_eq!(rows(&a.primary), rows(&b.primary));
            assert_eq!(a.flags, [false; 5]);
            assert_eq!(b.flags, [false; 5]);
            assert!(a.bonuses.is_empty() && b.bonuses.is_empty());
            assert_eq!(a.socket_capacity, None);
            let id = if t.id == 2 { 218 } else { 332 };
            assert_eq!(a.primary.iter().filter(|p| p.stat_id == id).count(), 1);
        }
        for id in [12, 22, 43, 57] {
            let t = source(id);
            let a =
                generate_set_template_effects(t, &SetTemplateRoll::default(), &[], t.code).unwrap();
            let (primary, capacity) =
                generate_set_list(t.primary, "control", &AffixRoll::Minimum, &[], t.code, true)
                    .unwrap();
            assert_eq!(rows(&a.primary), rows(&primary));
            assert_eq!(a.socket_capacity, capacity);
            assert_eq!(a.flags, t.bonuses.map(|l| !l.is_empty()));
            assert_eq!(a.bonuses.len(), a.flags.into_iter().filter(|v| *v).count());
        }
    }

    #[settled_contract_test]
    fn original_auxiliary_roll_slots_and_unknown_activation_remain_explicit() {
        for (id, ordinal, value) in [(2, 0, 8), (88, 2, 25)] {
            let t = source(id);
            let mut rolls = SetTemplateRoll::default();
            rolls.bonuses[ordinal] = AffixRoll::Values(vec![(1, value)]);
            assert!(generate_set_template_effects(t, &rolls, &[], t.code).is_ok());
            rolls.bonuses[ordinal] = AffixRoll::Values(vec![(1, value + 1)]);
            assert_eq!(
                generate_set_template_effects(t, &rolls, &[], t.code)
                    .unwrap_err()
                    .code,
                "roll_out_of_range"
            );
            rolls.bonuses[ordinal] = AffixRoll::Values(vec![(2, value)]);
            assert_eq!(
                generate_set_template_effects(t, &rolls, &[], t.code)
                    .unwrap_err()
                    .code,
                "invalid_roll_slots"
            );
            rolls = SetTemplateRoll::default();
            rolls.bonuses[4] = AffixRoll::Values(vec![(1, 1)]);
            assert_eq!(
                generate_set_template_effects(t, &rolls, &[], t.code)
                    .unwrap_err()
                    .code,
                "invalid_roll_slots"
            );
            for function in [1, 3, 42] {
                assert_eq!(
                    generate_set_template_effects(
                        &mode(t, Some(function)),
                        &SetTemplateRoll::default(),
                        &[],
                        t.code
                    )
                    .unwrap_err()
                    .code,
                    "unsupported_set_activation"
                );
            }
        }
        let t = source(0);
        let member = generate_set_template_effects(t, &SetTemplateRoll::default(), &[], t.code)
            .unwrap();
        assert_eq!(member.flags, [true, true, false, false, false]);
        assert_eq!(member.bonuses.len(), 2);
        assert!(member.primary.iter().all(|p| !matches!(p.stat_id, 9 | 45)));
    }

    #[settled_contract_test]
    fn unconditional_structural_capacity_is_escrowed_and_never_silently_discarded() {
        let t = SET_CREATION_TEMPLATES
            .iter()
            .find(|t| {
                t.primary
                    .iter()
                    .any(|m| m.code == policy::UNIQUE_SOCKET_PROPERTY.0)
            })
            .unwrap();
        let socket = t
            .primary
            .iter()
            .find(|m| m.code == policy::UNIQUE_SOCKET_PROPERTY.0)
            .unwrap();
        let sockets = std::slice::from_ref(socket);
        let mut synthetic = SetCreationTemplate {
            id: t.id,
            code: t.code,
            spawnable: true,
            add_func: None,
            primary: &[],
            bonuses: [sockets, &[], &[], &[], &[]],
        };
        let a = generate_set_template_effects(&synthetic, &SetTemplateRoll::default(), &[], t.code)
            .unwrap();
        let expected =
            template_effects::socket_capacity(socket, &AffixRoll::Minimum, CreationFamily::Set)
                .unwrap();
        assert_eq!(a.socket_capacity, Some(expected));
        assert_eq!(rows(&a.primary), vec![(511, 0, 0, 0)]);
        assert_eq!(a.flags, [false; 5]);
        assert!(a.bonuses.is_empty());
        synthetic.primary = sockets;
        assert_eq!(
            generate_set_template_effects(&synthetic, &SetTemplateRoll::default(), &[], t.code)
                .unwrap_err()
                .code,
            "overlapping_socket_effects"
        );
        synthetic.primary = &[];
        synthetic.add_func = Some(policy::SET_ITEM_BONUS_ADD_FUNCTION);
        assert_eq!(
            generate_set_template_effects(&synthetic, &SetTemplateRoll::default(), &[], t.code)
                .unwrap_err()
                .code,
            "unsupported_set_bonus_socket_effect"
        );
    }
}

#[cfg(test)]
mod set_member_activation_source_tests {
    use super::*;
    use crate::data::set_construction::{SET_CREATION_TEMPLATES, SetCreationTemplate};
    use d2r_macros::settled_contract_test;

    #[settled_contract_test]
    fn set_member_activation_validates_canonical_owner_and_sparse_list_ordinals() {
        let source = SET_CREATION_TEMPLATES
            .iter()
            .find(|row| row.id == 0)
            .unwrap();
        let template = || SetCreationTemplate {
            id: source.id,
            code: source.code,
            spawnable: source.spawnable,
            add_func: source.add_func,
            primary: source.primary,
            bonuses: source.bonuses,
        };
        let mut sparse = template();
        sparse.bonuses[0] = &[];
        let result =
            generate_set_template_effects(&sparse, &SetTemplateRoll::default(), &[], sparse.code)
                .unwrap();
        assert_eq!(result.flags, [false, true, false, false, false]);
        assert_eq!(result.bonuses.len(), 1);
        assert_eq!(result.bonuses[0][0].stat_id, 45);
        for case in 0..5 {
            let mut malformed = template();
            match case {
                0 => malformed.id = 4000,
                1 => malformed.code = "cap",
                2 => {
                    malformed.id = 1;
                    malformed.code = "amu";
                }
                3 => malformed.bonuses[2] = source.bonuses[0],
                _ => malformed.add_func = Some(3),
            }
            assert_eq!(
                generate_set_template_effects(
                    &malformed,
                    &SetTemplateRoll::default(),
                    &[],
                    malformed.code
                )
                .unwrap_err()
                .code,
                "unsupported_set_activation"
            );
        }
    }
}


#[cfg(test)]
mod unique_aura_source_tests {
    use super::*;
    use crate::data::affix_construction::AffixCreationStat;
    use crate::data::runeword_construction::RUNEWORD_CREATION_TEMPLATES;
    use crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES;
    use d2r_macros::settled_contract_test;

    fn source() -> &'static AffixCreationModifier {
        UNIQUE_CREATION_TEMPLATES
            .iter()
            .find(|t| t.id == 301)
            .unwrap()
            .primary
            .iter()
            .find(|m| m.code == "aura")
            .unwrap()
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

    #[settled_contract_test]
    fn unique_aura_source_routes_with_native_mapped_rune_shapes_and_retains_family_guards() {
        let mut sources = vec![(CreationFamily::Unique, source())];
        for id in [170, 176] {
            let modifier = RUNEWORD_CREATION_TEMPLATES
                .iter()
                .find(|t| t.id == id)
                .unwrap()
                .effects
                .iter()
                .find(|m| m.code == "aura")
                .unwrap();
            sources.push((CreationFamily::Runeword, modifier));
        }
        for (family, modifier) in sources {
            for (roll, value) in [
                (AffixRoll::Minimum, modifier.source_min.unwrap()),
                (AffixRoll::Maximum, modifier.source_max.unwrap()),
            ] {
                let mut out = BTreeMap::new();
                add_effects(
                    &mut out,
                    std::slice::from_ref(modifier),
                    "aura-contract",
                    &roll,
                    &["weap"],
                    family,
                )
                .unwrap();
                assert_eq!(
                    out,
                    BTreeMap::from([((151, modifier.resolved_parameter.unwrap()), value)])
                );
            }
        }
        for family in [
            CreationFamily::Set,
            CreationFamily::AutoMagic,
            CreationFamily::Crafted,
            CreationFamily::Affix {
                item_level: Some(85),
                item_code: "7cr",
            },
        ] {
            let mut out = BTreeMap::from([((0, 0), 8)]);
            let before = out.clone();
            assert!(
                add_effects(
                    &mut out,
                    std::slice::from_ref(source()),
                    "aura-excluded",
                    &AffixRoll::Minimum,
                    &["weap"],
                    family
                )
                .is_err()
            );
            assert_eq!(out, before);
        }
    }

    #[settled_contract_test]
    fn unique_aura_source_rejects_bad_mirrors_widths_and_existing_keys_without_writing() {
        for scenario in 0..8 {
            let mut m = copied(source());
            let s = &m.stats[0];
            let (mut min, mut max, mut param, mut function) = (s.min, s.max, s.param, s.function);
            match scenario {
                0 => {
                    min = 0;
                    m.source_min = Some(min);
                }
                1 => {
                    max = 9;
                    m.source_max = Some(max);
                }
                2 => param = 118,
                3 => {
                    param = 0;
                    m.resolved_parameter = Some(param);
                }
                4 => {
                    param = 512;
                    m.resolved_parameter = Some(param);
                }
                5 => {
                    min = 32;
                    max = 32;
                    m.source_min = Some(min);
                    m.source_max = Some(max);
                }
                6 => function = Some(1),
                _ => m.source_min = None,
            }
            m.stats = Box::leak(
                vec![AffixCreationStat {
                    stat_id: s.stat_id,
                    min,
                    max,
                    param,
                    function,
                    set_function: s.set_function,
                }]
                .into_boxed_slice(),
            );
            let mut out = BTreeMap::from([((0, 0), 8)]);
            let before = out.clone();
            assert!(
                add_effects(
                    &mut out,
                    &[m],
                    "aura-invalid",
                    &AffixRoll::Minimum,
                    &["weap"],
                    CreationFamily::Unique
                )
                .is_err()
            );
            assert_eq!(out, before);
        }
        for (initial, roll) in [
            (BTreeMap::from([((151, 119), 7)]), AffixRoll::Minimum),
            (
                BTreeMap::from([((0, 0), 8)]),
                AffixRoll::Values(vec![(3, 14)]),
            ),
        ] {
            let mut out = initial.clone();
            assert!(
                add_effects(
                    &mut out,
                    std::slice::from_ref(source()),
                    "aura-collision",
                    &roll,
                    &["weap"],
                    CreationFamily::Unique
                )
                .is_err()
            );
            assert_eq!(out, initial);
        }
    }
}

#[cfg(test)]
mod template_damage_range_source_tests {
    use super::*;
    use d2r_macros::invariant_test;

    #[invariant_test]
    fn template_groups_preserve_selected_affix_and_unused_layer_rules() {
        assert_eq!(AffixDamageGroup::GROUPS.len(), 5);
        for code in [
            policy::NORMAL_DAMAGE_PROPERTY_CODE,
            policy::AUTOMAGIC_MAGIC_DAMAGE.0,
        ] {
            assert!(AffixDamageGroup::for_code(code).is_none());
            assert!(AffixDamageGroup::for_template_code(code).is_some());
        }
        let set = SET_CREATION_TEMPLATES.iter().find(|t| t.id == 126).unwrap();
        let source = set
            .primary
            .iter()
            .find(|s| s.code == policy::ENHANCED_DAMAGE_PROPERTY.0)
            .unwrap();
        assert_eq!(source.source_param, AffixParameter::Integer(2));
        for roll in [AffixRoll::Minimum, AffixRoll::Maximum] {
            let output = ItemBuilder::template_damage_group_properties(source, &roll).unwrap();
            assert_eq!(
                output
                    .iter()
                    .map(|p| (p.stat_id, p.param, p.value))
                    .collect::<Vec<_>>(),
                [(17, 0, 75), (18, 0, 75)]
            );
            assert!(ItemBuilder::selected_damage_group_properties(source, &roll).is_err());
        }
    }

    #[invariant_test]
    fn template_decoder_rejects_incomplete_and_inconsistent_operands() {
        let unique = UNIQUE_CREATION_TEMPLATES
            .iter()
            .find(|t| t.id == 301)
            .unwrap();
        let magic = unique
            .primary
            .iter()
            .find(|s| s.code == policy::AUTOMAGIC_MAGIC_DAMAGE.0)
            .unwrap();
        for source in [
            AffixCreationModifier {
                source_min: None,
                ..*magic
            },
            AffixCreationModifier {
                source_min: Some(249),
                ..*magic
            },
            AffixCreationModifier {
                source_max: Some(249),
                ..*magic
            },
            AffixCreationModifier {
                source_param: AffixParameter::Integer(1),
                resolved_parameter: Some(1),
                ..*magic
            },
            AffixCreationModifier {
                code: "str",
                ..*magic
            },
        ] {
            assert!(
                ItemBuilder::template_damage_group_properties(&source, &AffixRoll::Minimum)
                    .is_err()
            );
        }
        let cold = unique
            .primary
            .iter()
            .find(|s| s.code == policy::COLD_DAMAGE_PROPERTY_CODE)
            .unwrap();
        let missing = AffixCreationModifier {
            source_param: AffixParameter::Missing,
            resolved_parameter: None,
            ..*cold
        };
        assert!(
            ItemBuilder::template_damage_group_properties(&missing, &AffixRoll::Minimum).is_err()
        );
        let set = SET_CREATION_TEMPLATES.iter().find(|t| t.id == 126).unwrap();
        let ed = set
            .primary
            .iter()
            .find(|s| s.code == policy::ENHANCED_DAMAGE_PROPERTY.0)
            .unwrap();
        let inconsistent = AffixCreationModifier {
            resolved_parameter: Some(0),
            ..*ed
        };
        assert!(
            ItemBuilder::template_damage_group_properties(&inconsistent, &AffixRoll::Maximum)
                .is_err()
        );
    }
}
