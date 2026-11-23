//! Deterministic affix effects for explicitly selected source definitions.

use super::ItemBuilder;
use crate::data::affix_construction::{
    AFFIX_CREATION_DEFINITIONS, AFFIX_CREATION_REJECTIONS, AffixCreationDefinition,
    AffixCreationModifier,
};
use crate::data::affix_creation_policy as policy;
use crate::domain::item::{ItemQuality, subdomains::affix::RareAffixSegment, type_hierarchy};
use crate::domain::stats::{ItemProperty, stat_cost};
use std::collections::{BTreeMap, HashSet};

/// A roll is shared by all stat channels produced by the same modifier slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AffixRoll {
    Minimum,
    Maximum,
    /// Exactly one value for each source modifier slot, without duplicate slots.
    Values(Vec<(u32, i32)>),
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
        || first.min > first.max
    {
        return Err(error("unsupported_roll_shape", modifier.code));
    }
    let value = match roll {
        AffixRoll::Minimum => first.min,
        AffixRoll::Maximum => first.max,
        AffixRoll::Values(values) => values
            .iter()
            .find(|(slot, _)| *slot == modifier.slot)
            .map(|(_, v)| *v)
            .ok_or_else(|| error("missing_roll", modifier.slot.to_string()))?,
    };
    if !(first.min..=first.max).contains(&value) {
        return Err(error(
            "roll_out_of_range",
            format!(
                "{} slot{}: {value} outside {}..={}",
                modifier.code, modifier.slot, first.min, first.max
            ),
        ));
    }
    Ok(value)
}

fn add_effects(
    output: &mut BTreeMap<(u32, u32), i32>,
    definition: &AffixCreationDefinition,
    roll: &AffixRoll,
    item_types: &[&str],
) -> Result<(), AffixGenerationError> {
    if let AffixRoll::Values(values) = roll {
        let slots: HashSet<_> = values.iter().map(|(slot, _)| *slot).collect();
        if slots.len() != values.len()
            || slots.len() != definition.modifiers.len()
            || definition
                .modifiers
                .iter()
                .any(|m| !slots.contains(&m.slot))
        {
            return Err(error(
                "invalid_roll_slots",
                format!("{}:{}", definition.kind, definition.id),
            ));
        }
    }
    for modifier in definition.modifiers {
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
        if !ordinary && !jewel_minimum {
            return Err(error(
                "unsupported_property_function",
                format!(
                    "{}:{} slot{} {}",
                    definition.kind, definition.id, modifier.slot, modifier.code
                ),
            ));
        }
        let value = modifier_value(modifier, roll)?;
        let mut effects = Vec::new();
        if jewel_minimum {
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
            effects.extend(modifier.stats.iter().map(|s| (s.stat_id, s.param)));
        }
        for key in effects {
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
    Ok(())
}

impl ItemBuilder {
    fn affix_creation_context(&self) -> Result<Vec<&'static str>, AffixGenerationError> {
        let item = &self.item;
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
        let types = type_hierarchy::get_all_item_types(&item.body.code);
        if types.is_empty() {
            return Err(error("unknown_item_code", &item.body.code));
        }
        Ok(types)
    }

    fn generate_affix_properties(
        &self,
        selected: &[(&str, &AffixChoice)],
        rare: bool,
    ) -> Result<Vec<ItemProperty>, AffixGenerationError> {
        let types = self.affix_creation_context()?;
        if selected.is_empty() {
            return Err(error("empty_selection", "Select at least one affix"));
        }
        let mut groups = HashSet::new();
        let mut output = BTreeMap::new();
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
            add_effects(&mut output, def, &choice.roll, &types)?;
        }
        let mut properties = output
            .into_iter()
            .map(|((id, param), value)| encoded_property(id, param, value))
            .collect::<Result<Vec<_>, _>>()?;
        let width =
            crate::data::generated::layout_policy::LEGACY_PROPERTY_STREAM_POLICY.stat_id_bits;
        properties.push(ItemProperty::new(
            (1_u32 << width) - 1,
            "terminator".into(),
            0,
            0,
            0,
            Default::default(),
        ));
        Ok(properties)
    }

    /// Resolves effects and replaces the entire primary property list.
    /// This is deterministic construction, independent of random affix selection.
    pub fn generated_magic_affixes(
        self,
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
        self,
        names: [u8; 2],
        choices: [Option<AffixChoice>; 6],
    ) -> Result<Self, AffixGenerationError> {
        let selected = choices
            .iter()
            .enumerate()
            .filter_map(|(i, a)| {
                a.as_ref()
                    .map(|a| (if i % 2 == 0 { "prefix" } else { "suffix" }, a))
            })
            .collect::<Vec<_>>();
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
