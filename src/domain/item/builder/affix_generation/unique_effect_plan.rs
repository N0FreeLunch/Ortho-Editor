//! Query the existing Unique factory for saved effects instead of legacy catalog aliases.

use super::*;
use crate::data::generated::layout_policy::D2R_V3_PAIRED_STAT_IDS;
use crate::domain::item::ItemHeader;
use crate::domain::item::entity::D2rV3AuxiliaryData;
use crate::domain::stats::semantics::decode_skill_param;

pub(crate) struct UniquePropertyEffect {
    pub(crate) property: ItemProperty,
    pub(crate) maximum: i32,
    pub(crate) active_value: Option<i32>,
}

pub(crate) struct UniqueEffectPlan {
    pub(crate) properties: Vec<UniquePropertyEffect>,
    socket_capacity: Option<u8>,
}

impl UniqueEffectPlan {
    /// Bounds for editing saved state, which may differ from factory initialization.
    pub(crate) fn property_edit_bounds(&self, stat_id: u32, param: u32) -> Option<(i32, i32)> {
        use crate::domain::stats::semantics::{
            CHARGED_SKILL_STAT_ID, decode_skill_charges_value, encode_skill_charges_value,
        };

        let effect = self
            .properties
            .iter()
            .find(|effect| (effect.property.stat_id, effect.property.param) == (stat_id, param))?;
        if stat_id != CHARGED_SKILL_STAT_ID {
            return Some((effect.property.value, effect.maximum));
        }
        let (_, minimum_capacity) = decode_skill_charges_value(effect.property.value);
        let (_, maximum_capacity) = decode_skill_charges_value(effect.maximum);
        if minimum_capacity == 0 || minimum_capacity != maximum_capacity {
            return None;
        }
        let capacity = u8::try_from(maximum_capacity).ok()?;
        Some((
            encode_skill_charges_value(0, capacity),
            encode_skill_charges_value(capacity, capacity),
        ))
    }

    pub(crate) fn properties_for_restore(
        &self,
        stat_id: Option<u32>,
        param: Option<u32>,
    ) -> Result<Vec<&UniquePropertyEffect>, AffixGenerationError> {
        if stat_id == Some(policy::UNIQUE_SOCKET_PROPERTY.2) && self.socket_capacity.is_some() {
            return Err(error(
                "unique_restore_structural_effect",
                "Use the socket editor to change structural socket capacity.",
            ));
        }
        let mut selected: HashSet<_> = self
            .properties
            .iter()
            .filter(|effect| {
                stat_id.is_none_or(|id| {
                    effect.property.stat_id == id
                        && param.is_none_or(|key| effect.property.param == key)
                })
            })
            .map(|effect| (effect.property.stat_id, effect.property.param))
            .collect();
        if stat_id.is_some() && selected.is_empty() {
            return Err(error(
                "unknown_unique_effect",
                "The requested saved key has no factory effect.",
            ));
        }
        let requested: Vec<_> = selected.iter().copied().collect();
        for (id, key) in requested {
            if let Some(&(primary, children)) = D2R_V3_PAIRED_STAT_IDS
                .iter()
                .find(|(primary, children)| *primary == id || children.contains(&id))
            {
                for dependency in std::iter::once(primary).chain(children.iter().copied()) {
                    if !self.properties.iter().any(|effect| {
                        (effect.property.stat_id, effect.property.param) == (dependency, key)
                    }) {
                        return Err(error(
                            "unique_restore_missing_dependency",
                            "The factory plan does not own every required wire companion.",
                        ));
                    }
                    selected.insert((dependency, key));
                }
            }
        }
        Ok(self
            .properties
            .iter()
            .filter(|effect| selected.contains(&(effect.property.stat_id, effect.property.param)))
            .collect())
    }
}

fn prototype(item: &Item, id: u16, roll: &AffixRoll) -> Result<Item, AffixGenerationError> {
    Ok(ItemBuilder::new()
        .header(ItemHeader {
            is_identified: true,
            is_compact: false,
            save_is_alpha: false,
            level: item.header.level,
            ..Default::default()
        })
        .code(item.body.code.clone())
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: policy::AFFIX_CREATION_SAVE_VERSION,
            ..Default::default()
        })
        .generated_unique_template_with_base_policy(id, roll, true)?
        .build())
}

fn property_map(item: Item) -> BTreeMap<(u32, u32), ItemProperty> {
    let terminator = property_terminator().stat_id;
    item.properties
        .into_iter()
        .filter(|property| property.stat_id != terminator)
        .map(|property| ((property.stat_id, property.param), property))
        .collect()
}

fn active_value(item: &Item, property: &ItemProperty) -> Result<Option<i32>, AffixGenerationError> {
    let mut present = item
        .stats
        .properties
        .iter()
        .filter(|saved| (saved.stat_id, saved.param) == (property.stat_id, property.param));
    let Some(saved) = present.next() else {
        return Ok(None);
    };
    if present.next().is_some() {
        return Err(error(
            "unique_restore_typed_key_ambiguous",
            "A saved key occurs more than once.",
        ));
    }
    if !saved.is_verified() || saved.is_opaque || saved.opaque_bits.is_some() {
        return Err(error(
            "unique_restore_opaque_key",
            "The existing saved key is not a verified property.",
        ));
    }
    Ok(Some(saved.value))
}

impl ItemBuilder {
    pub(crate) fn unique_effect_plan(
        item: &Item,
        requested: Option<(u32, u32)>,
    ) -> Result<UniqueEffectPlan, AffixGenerationError> {
        Self::validate_affix_augmentation_context(item)?;
        if item.header.quality != Some(ItemQuality::Unique) {
            return Err(error(
                "unique_restore_unsupported",
                "Expected a Unique item.",
            ));
        }
        let id = item
            .unique_id
            .ok_or_else(|| error("unique_restore_missing_id", "Missing Unique ID."))?;
        let source = UNIQUE_CREATION_TEMPLATES
            .iter()
            .find(|source| source.id == u32::from(id))
            .ok_or_else(|| error("unknown_unique_template", id.to_string()))?;
        let minimum_item = prototype(item, id, &AffixRoll::Minimum)?;
        let maximum_item = prototype(item, id, &AffixRoll::Maximum)?;
        let socket_capacity = minimum_item.sockets;
        let mut minimum = property_map(minimum_item);
        let mut maximum = property_map(maximum_item);
        let mut variable = Vec::new();
        for modifier in source.primary {
            let selected = policy::SELECTED_KEY_SKILL_PROPERTIES
                .iter()
                .any(|role| role.code == modifier.code);
            let trigger = modifier.source_max == Some(0)
                && policy::FIXED_TRIGGER_CHANNELS
                    .iter()
                    .any(|(code, _)| modifier.code.eq_ignore_ascii_case(code));
            if !selected && !trigger {
                continue;
            }
            let decode = |roll: &AffixRoll| {
                if selected {
                    template_effects::registered_skill_bonus_property(modifier, roll)
                } else {
                    template_effects::trigger_property(modifier, roll)
                }
            };
            let invalid = || {
                error(
                    "unique_effect_plan_key_owner",
                    "A variable key has no unique factory owner.",
                )
            };
            let low = decode(&AffixRoll::Minimum)?.ok_or_else(invalid)?;
            let high = decode(&AffixRoll::Maximum)?.ok_or_else(invalid)?;
            let low_key = (low.stat_id, low.param);
            let high_key = (high.stat_id, high.param);
            if minimum
                .remove(&low_key)
                .is_none_or(|actual| actual.value != low.value)
                || maximum
                    .remove(&high_key)
                    .is_none_or(|actual| actual.value != high.value)
                || low.stat_id != high.stat_id
                || low.value != high.value
            {
                return Err(invalid());
            }
            let for_key = |key: u32| {
                let scalar = if selected {
                    i32::try_from(key).ok()?
                } else {
                    decode_skill_param(key).1 as i32
                };
                decode(&AffixRoll::Values(vec![(modifier.slot, scalar)]))
                    .ok()
                    .flatten()
                    .filter(|property| property.param == key)
            };
            let present: Vec<_> = item
                .stats
                .properties
                .iter()
                .filter(|property| {
                    property.stat_id == low.stat_id && for_key(property.param).is_some()
                })
                .collect();
            if present.len() > 1 {
                return Err(error(
                    "unique_restore_typed_key_ambiguous",
                    "Multiple saved keys claim one variable source.",
                ));
            }
            let explicit = requested
                .filter(|(stat, _)| *stat == low.stat_id)
                .and_then(|(_, key)| for_key(key));
            let property = if let Some(property) = explicit {
                property
            } else if let Some(property) = present.first() {
                for_key(property.param).ok_or_else(invalid)?
            } else {
                low
            };
            if present
                .first()
                .is_some_and(|saved| saved.param != property.param)
            {
                return Err(error(
                    "unique_restore_selected_key_conflict",
                    "The source effect already has another valid key.",
                ));
            }
            let active = active_value(item, &property)?;
            variable.push(UniquePropertyEffect {
                property,
                maximum: high.value,
                active_value: active,
            });
        }
        if minimum.keys().ne(maximum.keys()) {
            return Err(error(
                "unique_effect_plan_key_shape",
                "Unresolved factory endpoint key changes.",
            ));
        }
        let mut effects = Vec::new();
        for (key, property) in minimum {
            let max = maximum.remove(&key).ok_or_else(|| {
                error("unique_effect_plan_key_shape", "Missing maximum property.")
            })?;
            if property.value > max.value {
                return Err(error(
                    "unique_effect_plan_value_order",
                    "Factory value bounds are reversed.",
                ));
            }
            let active = active_value(item, &property)?;
            effects.push(UniquePropertyEffect {
                property,
                maximum: max.value,
                active_value: active,
            });
        }
        effects.extend(variable);
        effects.sort_by_key(|effect| (effect.property.stat_id, effect.property.param));
        if effects.windows(2).any(|pair| {
            (pair[0].property.stat_id, pair[0].property.param)
                == (pair[1].property.stat_id, pair[1].property.param)
        }) {
            return Err(error(
                "unique_effect_plan_key_owner",
                "Multiple factory sources claim the requested key.",
            ));
        }
        Ok(UniqueEffectPlan {
            properties: effects,
            socket_capacity,
        })
    }
}
