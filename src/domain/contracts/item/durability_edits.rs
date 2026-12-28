//! Evaluate stored durability before checking the effects of ordered stat edits.

use super::{FieldViolation, HashMap, Item, ItemBoundaryValidator, ItemWireDto, stat_edits};
use crate::data::item_codes::ItemTemplate;
use crate::engine::durability::{
    INDESTRUCTIBLE_STAT_ID, is_active_indestructible_property, is_max_durability_modifier,
};

pub(super) struct EvaluatedDurability<'a> {
    pub(super) current: Option<u32>,
    pub(super) maximum: Option<u32>,
    item: Option<&'a Item>,
    base_maximum: Option<u32>,
    effective_maximum: u32,
    ethereal_transition: bool,
}

fn missing_durability(item: Option<&Item>) -> FieldViolation {
    let code = item.map_or("item", |i| i.code.trim());
    FieldViolation::new(
        "invalid_attribute",
        format!("Item '{}' does not have durability.", code),
        "Durability can only be modified on extended equipment with durability.",
    )
}

fn above_maximum(cur: u32, maximum: u32) -> FieldViolation {
    FieldViolation::new(
        "invalid_state",
        format!("Current durability ({cur}) exceeds resulting max durability ({maximum})."),
        "Lower current durability alongside max_durability so durability does not exceed max durability.",
    )
    .with_rejected_value(cur)
    .with_constraint(ItemBoundaryValidator::MIN_DURABILITY as u64, maximum as u64)
}

impl<'a> EvaluatedDurability<'a> {
    pub(super) fn evaluate(
        dto: &ItemWireDto,
        current_item: Option<&'a Item>,
        template: Option<&ItemTemplate>,
        ethereal_transition: bool,
        errors: &mut HashMap<String, Vec<FieldViolation>>,
    ) -> Self {
        let lacks_durability_field = current_item.is_some_and(|item| {
            item.header.is_compact
                || (item.max_durability.is_none() && !template.is_some_and(|t| t.has_durability))
        });

        let evaluated_max_durability = if let Some(ref op) = dto.max_durability {
            if lacks_durability_field {
                ItemBoundaryValidator::record_numeric_violation(
                    errors,
                    "item.max_durability",
                    missing_durability(current_item),
                )
            } else {
                let current = current_item.and_then(|i| i.max_durability).unwrap_or(0);
                match ItemBoundaryValidator::evaluate_u32_op(
                    "item.max_durability",
                    *op,
                    current,
                    ItemBoundaryValidator::MIN_DURABILITY,
                    ItemBoundaryValidator::MAX_DURABILITY,
                ) {
                    Ok(val) => Some(val),
                    Err(violation) => ItemBoundaryValidator::record_numeric_violation(
                        errors,
                        "item.max_durability",
                        violation,
                    ),
                }
            }
        } else {
            None
        };

        let base_max_durability =
            evaluated_max_durability.or_else(|| current_item.and_then(|i| i.max_durability));
        let effective_max_durability = match (current_item, base_max_durability) {
            (Some(item), Some(base)) if base > 0 && crate::engine::is_explicit_v105(item) => {
                crate::engine::durability::effective_maximum_at_base(item, base, 0)
                    .unwrap_or(base)
                    .min(ItemBoundaryValidator::MAX_DURABILITY)
            }
            (_, Some(base)) => base.min(ItemBoundaryValidator::MAX_DURABILITY),
            (_, None) => ItemBoundaryValidator::MAX_DURABILITY,
        };

        let evaluated_durability = if let Some(ref op) = dto.durability {
            if lacks_durability_field {
                ItemBoundaryValidator::record_numeric_violation(
                    errors,
                    "item.durability",
                    missing_durability(current_item),
                )
            } else if current_item.is_some_and(|item| {
                item.current_durability.is_none() && effective_max_durability == 0
            }) {
                let code = current_item.map_or("item", |i| i.code.trim());
                ItemBoundaryValidator::record_numeric_violation(
                    errors,
                    "item.durability",
                    FieldViolation::new(
                        "no_durability",
                        format!("Item '{}' has zero maximum durability.", code),
                        "Items with zero maximum durability do not store current durability.",
                    ),
                )
            } else {
                let current = current_item.and_then(|i| i.current_durability).unwrap_or(0);
                match ItemBoundaryValidator::evaluate_u32_op(
                    "item.durability",
                    *op,
                    current,
                    ItemBoundaryValidator::MIN_DURABILITY,
                    if ethereal_transition {
                        ItemBoundaryValidator::MAX_DURABILITY
                    } else {
                        effective_max_durability
                    },
                ) {
                    Ok(val) => Some(val),
                    Err(violation) => ItemBoundaryValidator::record_numeric_violation(
                        errors,
                        "item.durability",
                        violation,
                    ),
                }
            }
        } else if evaluated_max_durability.is_some()
            && !ethereal_transition
            && let Some(cur) = current_item.and_then(|i| i.current_durability)
            && cur > effective_max_durability
        {
            ItemBoundaryValidator::record_numeric_violation(
                errors,
                "item.durability",
                above_maximum(cur, effective_max_durability),
            )
        } else {
            None
        };

        Self {
            current: evaluated_durability,
            maximum: evaluated_max_durability,
            item: current_item,
            base_maximum: base_max_durability,
            effective_maximum: effective_max_durability,
            ethereal_transition,
        }
    }

    pub(super) fn validate_effects(
        &self,
        evaluated_stats: &[(u32, i32)],
        errors: &mut HashMap<String, Vec<FieldViolation>>,
    ) {
        // Preview the same modifiers that trigger the effective maximum check.
        let mut bonuses = evaluated_stats
            .iter()
            .copied()
            .filter(|&(id, _)| is_max_durability_modifier(id))
            .peekable();
        let edited_durability_bonus_stat = bonuses.peek().is_some();
        let final_effective_max_durability = if edited_durability_bonus_stat
            && !self.ethereal_transition
            && let Some(item) = self.item
            && let Some(base) = self.base_maximum.filter(|&base| base > 0)
            && crate::engine::is_explicit_v105(item)
        {
            let preview = stat_edits::capacity_preview(item, None, None, bonuses);
            crate::engine::durability::effective_maximum_at_base(&preview, base, 0)
                .unwrap_or(base)
                .min(ItemBoundaryValidator::MAX_DURABILITY)
        } else {
            self.effective_maximum
        };
        if edited_durability_bonus_stat
            && !self.ethereal_transition
            && let Some(item) = self.item
            && let Some(cur) = self.current.or(item.current_durability)
            && cur > final_effective_max_durability
            && !errors.contains_key("item.durability")
        {
            ItemBoundaryValidator::record_numeric_violation::<()>(
                errors,
                "item.durability",
                above_maximum(cur, final_effective_max_durability),
            );
        }

        let evaluated_indestructible_stat = evaluated_stats
            .iter()
            .find_map(|&(id, value)| (id == INDESTRUCTIBLE_STAT_ID).then_some(value));
        let is_indestructible_active = match evaluated_indestructible_stat {
            Some(value) => value > 0,
            None => self.item.is_some_and(|it| {
                it.stats
                    .properties
                    .iter()
                    .any(|p| p.stat_id == INDESTRUCTIBLE_STAT_ID && p.raw_value > 0)
                    || it.properties.iter().any(is_active_indestructible_property)
            }),
        };
        let explicit_indestructible_enable = evaluated_indestructible_stat.is_some_and(|v| v > 0);
        if is_indestructible_active {
            let check_existing_durability = !self.ethereal_transition
                && (explicit_indestructible_enable
                    || self.maximum.is_some()
                    || edited_durability_bonus_stat);
            let resulting_durability = self.current.or_else(|| {
                if check_existing_durability && self.base_maximum.is_some() {
                    self.item.and_then(|i| i.current_durability)
                } else {
                    None
                }
            });
            if resulting_durability == Some(0) {
                errors.entry("item.durability".to_string()).or_default().push(
                    FieldViolation::new(
                        "invalid_state",
                        "Indestructible items cannot have 0 durability.",
                        "Indestructible items never lose durability; durability must equal maximum durability.",
                    )
                    .with_rejected_value(0),
                );
            } else if let Some(cur) = resulting_durability {
                if !self.ethereal_transition && cur < final_effective_max_durability {
                    errors.entry("item.durability".to_string()).or_default().push(
                        FieldViolation::new(
                            "invalid_state",
                            format!(
                                "Indestructible item durability ({}) cannot be less than max durability ({}).",
                                cur, final_effective_max_durability
                            ),
                            "Indestructible items maintain full durability at all times.",
                        )
                        .with_rejected_value(cur)
                        .with_constraint(
                            final_effective_max_durability as u64,
                            final_effective_max_durability as u64,
                        ),
                    );
                }
            }
        }
    }
}
