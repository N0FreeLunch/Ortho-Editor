//! Ordered evaluation of item property edits before save mutation.

use super::{
    FieldViolation, HashMap, Item, ItemBoundaryValidator, ItemEditor, ItemWireDto,
    KeyedItemStatValue, NumericOp,
};

pub(super) struct EvaluatedStats {
    pub(super) enhanced_damage: Option<i32>,
    pub(super) min_damage: Option<i32>,
    pub(super) max_damage: Option<i32>,
    pub(super) replenish_durability: Option<i32>,
    pub(super) replenish_quantity: Option<i32>,
    pub(super) values: Vec<(u32, i32)>,
}

/// Apply only the edits relevant to the capacity being validated.
pub(super) fn capacity_preview(
    item: &Item,
    sockets: Option<u8>,
    identified: Option<bool>,
    stats: impl IntoIterator<Item = (u32, i32)>,
) -> Item {
    let mut preview = item.clone();
    let mut editor = ItemEditor::new(&mut preview);
    if let Some(sockets) = sockets {
        editor.set_sockets(sockets);
    }
    if let Some(identified) = identified {
        editor.set_identified(identified);
    }
    for (id, value) in stats {
        let already_present = item
            .properties
            .iter()
            .chain(&item.stats.properties)
            .chain(item.set_attributes.iter().flatten())
            .chain(&item.runeword_attributes)
            .any(|property| property.stat_id == id);
        if already_present {
            editor.set_stat(id, value);
        } else {
            editor.add_property(id, value);
        }
    }
    editor.commit();
    preview
}

fn upsert_stat(stats: &mut Vec<(u32, i32)>, stat_id: u32, value: i32) {
    if let Some((_, existing)) = stats.iter_mut().find(|(id, _)| *id == stat_id) {
        *existing = value;
    } else {
        stats.push((stat_id, value));
    }
}

fn saved_value(item: Option<&Item>, stat_id: u32) -> i32 {
    item.and_then(|item| {
        item.properties
            .iter()
            .chain(&item.stats.properties)
            .find(|property| property.stat_id == stat_id)
            .map(|property| property.value)
    })
    .unwrap_or(0)
}

impl ItemBoundaryValidator {
    pub(super) fn evaluate_stats(
        dto: &ItemWireDto,
        current_item: Option<&Item>,
        is_compact_item: bool,
        errors: &mut HashMap<String, Vec<FieldViolation>>,
    ) -> EvaluatedStats {
        let has_property_edit = dto.enhanced_damage.is_some()
            || dto.min_damage.is_some()
            || dto.max_damage.is_some()
            || dto.replenish_durability.is_some()
            || dto.replenish_quantity.is_some()
            || dto.is_indestructible.is_some()
            || !dto.stats.is_empty()
            || !dto.keyed_stats.is_empty();
        if has_property_edit && let Some(item) = current_item {
            if is_compact_item {
                errors
                    .entry("item.stats".to_string())
                    .or_default()
                    .push(FieldViolation::new(
                        "invalid_attribute",
                        format!(
                            "Compact item '{}' does not support property stats.",
                            item.code.trim()
                        ),
                        "Properties can only be modified on identified extended items.",
                    ));
            } else if let Err(violation) = Self::validate_v3_property_edit(item, dto.is_identified)
            {
                errors
                    .entry("item.stats".to_string())
                    .or_default()
                    .push(violation);
            }
        }

        let mut evaluated_stats = Vec::new();
        let mut named = |field: &str, id: u32, op: Option<NumericOp<i32>>, min, max| {
            let op = op?;
            let current = saved_value(current_item, id);
            match Self::evaluate_i32_op(field, op, current, min, max) {
                Ok(value) => {
                    upsert_stat(&mut evaluated_stats, id, value);
                    // Enhanced damage initializes both channels before any raw overrides.
                    if id == 17 {
                        upsert_stat(&mut evaluated_stats, 18, value);
                    }
                    Some(value)
                }
                Err(violation) => Self::record_numeric_violation(errors, field, violation),
            }
        };
        let enhanced_damage = named(
            "item.enhanced_damage",
            17,
            dto.enhanced_damage,
            Self::MIN_ENHANCED_DAMAGE,
            Self::MAX_ENHANCED_DAMAGE,
        );
        let min_damage = named(
            "item.min_damage",
            21,
            dto.min_damage,
            Self::MIN_DAMAGE_BONUS,
            Self::MAX_DAMAGE_BONUS,
        );
        let max_damage = named(
            "item.max_damage",
            22,
            dto.max_damage,
            Self::MIN_DAMAGE_BONUS,
            Self::MAX_DAMAGE_BONUS,
        );
        let replenish_durability = named(
            "item.replenish_durability",
            252,
            dto.replenish_durability,
            Self::MIN_REPLENISH_DURABILITY,
            Self::MAX_REPLENISH_DURABILITY,
        );
        let replenish_quantity = named(
            "item.replenish_quantity",
            253,
            dto.replenish_quantity,
            Self::MIN_REPLENISH_QUANTITY,
            Self::MAX_REPLENISH_QUANTITY,
        );

        // Indestructible flag (stat 152)
        if let Some(indestructible) = dto.is_indestructible {
            upsert_stat(
                &mut evaluated_stats,
                152,
                if indestructible { 1 } else { 0 },
            );
        }

        // Raw stat operations see the last accepted named or raw value for the same ID.
        let v3_wire_values =
            !is_compact_item && current_item.is_some_and(crate::engine::is_explicit_v105);
        for (idx, stat_op) in dto.stats.iter().enumerate() {
            let field_name = format!("item.stats[{}].value", idx);
            let stat_id = stat_op.stat_id;
            if let Some(item) = current_item
                && let Err(violation) = Self::validate_unambiguous_v3_stat(item, stat_id)
            {
                errors.entry(field_name).or_default().push(violation);
                continue;
            }
            let current = evaluated_stats
                .iter()
                .find_map(|&(id, value)| (id == stat_id).then_some(value))
                .unwrap_or_else(|| saved_value(current_item, stat_id));
            let bounds = v3_wire_values
                .then_some(stat_id)
                .and_then(crate::domain::stats::stat_cost)
                .filter(|stat| (1..=32).contains(&stat.save_bits))
                .map_or((Self::MIN_STAT_VALUE, Self::MAX_STAT_VALUE), |stat| {
                    let encoded_max = (1_i64 << stat.save_bits) - 1;
                    let logical_max =
                        i32::try_from(encoded_max - i64::from(stat.save_add)).unwrap_or(i32::MAX);
                    (
                        Self::MIN_STAT_VALUE.max(stat.save_add.saturating_neg()),
                        Self::MAX_STAT_VALUE.min(logical_max),
                    )
                });

            match Self::evaluate_i32_op(&field_name, stat_op.op, current, bounds.0, bounds.1) {
                Ok(val) => upsert_stat(&mut evaluated_stats, stat_id, val),
                Err(violation) => {
                    errors.entry(field_name).or_default().push(violation);
                }
            }
        }

        EvaluatedStats {
            enhanced_damage,
            min_damage,
            max_damage,
            replenish_durability,
            replenish_quantity,
            values: evaluated_stats,
        }
    }

    pub(super) fn evaluate_keyed_stats(
        dto: &ItemWireDto,
        current_item: Option<&Item>,
        evaluated_stats: &[(u32, i32)],
        errors: &mut HashMap<String, Vec<FieldViolation>>,
    ) -> Vec<KeyedItemStatValue> {
        let mut evaluated_keyed_stats: Vec<KeyedItemStatValue> = Vec::new();
        for (index, request) in dto.keyed_stats.iter().enumerate() {
            let field = format!("item.keyed_stats[{index}].value");
            let Some(item) = current_item else {
                errors
                    .entry(field)
                    .or_default()
                    .push(Self::keyed_stat_violation("A saved item is required"));
                continue;
            };
            let (position, bounds, _) = match ItemEditor::primary_parameterized_stat(
                item,
                request.stat_id,
                request.param,
            ) {
                Ok(target) => target,
                Err(message) => {
                    errors
                        .entry(field)
                        .or_default()
                        .push(Self::keyed_stat_violation(message));
                    continue;
                }
            };
            let previous = evaluated_keyed_stats
                .iter_mut()
                .find(|change| change.stat_id == request.stat_id && change.param == request.param);
            let current = previous
                .as_ref()
                .map(|change| change.value)
                .or_else(|| {
                    evaluated_stats
                        .iter()
                        .find_map(|&(id, value)| (id == request.stat_id).then_some(value))
                })
                .unwrap_or(item.properties[position].value);
            match Self::evaluate_i32_op(&field, request.op, current, *bounds.start(), *bounds.end())
            {
                Ok(value) => {
                    if let Some(change) = previous {
                        change.value = value;
                    } else {
                        evaluated_keyed_stats.push(KeyedItemStatValue {
                            stat_id: request.stat_id,
                            param: request.param,
                            value,
                        });
                    }
                }
                Err(violation) => errors.entry(field).or_default().push(violation),
            }
        }
        evaluated_keyed_stats
    }
}
