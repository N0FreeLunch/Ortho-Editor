//! Wire DTOs, boundary validators, and domain contracts for item mutations.
//!
//! Provides granular mutation operators (assignment, relative delta) for item
//! defense, durability, sockets, ethereal status, identification, and properties/stats.

use std::collections::HashMap;
use std::str::FromStr;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use schemars::JsonSchema;

use super::character::NumericOp;
use super::validation::{FieldViolation, ValidationErrorResponse};
use crate::domain::item::{Item, ItemEditor, stream::ItemStreamDialect};
use crate::engine::quantity::{EXTRA_STACK_STAT_ID, capacity_for_v3_edit, uses_v3_stack_quantity};

/// Target specification to find an item within a character's inventory or body slots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default, JsonSchema)]
pub struct ItemTarget {
    /// 0-based index in the character's item list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index: Option<usize>,

    /// 3-letter item code (e.g. "amu", "rin", "mau"). Case-insensitive.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,

    /// Semantic equipment slot name (e.g. "head", "neck", "torso", "left_arm", "right_arm").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot: Option<String>,
}

impl ItemTarget {
    pub fn by_index(index: usize) -> Self {
        Self {
            index: Some(index),
            code: None,
            slot: None,
        }
    }

    pub fn by_code(code: impl Into<String>) -> Self {
        Self {
            index: None,
            code: Some(code.into()),
            slot: None,
        }
    }

    pub fn by_slot(slot: impl Into<String>) -> Self {
        Self {
            index: None,
            code: None,
            slot: Some(slot.into()),
        }
    }

    pub(crate) fn find_matching_index(
        &self,
        items: &[Item],
        dialect: Option<ItemStreamDialect>,
    ) -> Option<usize> {
        items.iter().enumerate().find_map(|(index, item)| {
            let slot = dialect.and_then(|mode| mode.placement(item).equipment_slot);
            self.matches(index, item, slot).then_some(index)
        })
    }

    /// Evaluates whether an item matches this target filter.
    pub fn matches(&self, idx: usize, item: &Item, equipment_slot: Option<&str>) -> bool {
        if let Some(target_idx) = self.index {
            if target_idx != idx {
                return false;
            }
        }

        if let Some(ref code) = self.code {
            if !item.code.trim().eq_ignore_ascii_case(code.trim()) {
                return false;
            }
        }

        if let Some(ref target_slot) = self.slot {
            match equipment_slot {
                Some(slot) => {
                    if !slot.eq_ignore_ascii_case(target_slot) {
                        return false;
                    }
                }
                None => return false,
            }
        }

        // If no criteria specified, match the first item (idx == 0)
        if self.index.is_none() && self.code.is_none() && self.slot.is_none() {
            return idx == 0;
        }

        true
    }
}

/// Stat operation DTO for modifying an individual item property.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ItemStatOpWireDto {
    /// Numerical stat ID (e.g. 9 for max mana, 127 for all skills).
    pub stat_id: u32,

    /// Mutation operation (Set, Add, or Sub).
    pub op: NumericOp<i32>,
}

impl ItemStatOpWireDto {
    pub fn new(stat_id: u32, op: NumericOp<i32>) -> Self {
        Self { stat_id, op }
    }
}

impl FromStr for ItemStatOpWireDto {
    type Err = String;

    /// Parses string formatted as "stat_id:op" (e.g. "9:+20", "127:=2", "31:-5").
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (id_field, op_field) = s
            .split_once(':')
            .ok_or_else(|| format!("Expected 'stat_id:op' format, found: {}", s))?;

        let stat_id = id_field
            .trim()
            .parse::<u32>()
            .map_err(|_| format!("Invalid stat_id: {}", id_field))?;

        Ok(ItemStatOpWireDto { stat_id, op: parse_stat_operation(op_field)? })
    }
}

fn parse_stat_operation(input: &str) -> Result<NumericOp<i32>, String> {
    let input = input.trim();
    if let Some(value) = input.strip_prefix('=') {
        value.parse::<i32>().map(NumericOp::Set).map_err(|_| format!("Invalid number: {value}"))
    } else {
        NumericOp::<i32>::from_str(input)
    }
}

/// Value operation on one existing parameterized V3 primary item property.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KeyedItemStatOpWireDto {
    pub stat_id: u32,
    pub param: u32,
    pub op: NumericOp<i32>,
}

impl FromStr for KeyedItemStatOpWireDto {
    type Err = String;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let invalid = || format!("Expected 'stat_id:param:op' format, found: {input}");
        let (stat_id, tail) = input.split_once(':').ok_or_else(invalid)?;
        let (param, operation) = tail.split_once(':').ok_or_else(invalid)?;
        let stat_id = stat_id.trim().parse().map_err(|_| invalid())?;
        let param = param.trim().parse().map_err(|_| invalid())?;
        Ok(Self { stat_id, param, op: parse_stat_operation(operation)? })
    }
}

/// An explicit edit to the personalized name on V3 equipment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", content = "value")]
pub enum ItemPersonalization {
    Set(String),
    Clear,
}

impl ItemPersonalization {
    pub(crate) fn name(&self) -> Option<&str> {
        match self {
            Self::Set(name) => Some(name),
            Self::Clear => None,
        }
    }
}

/// Inbound wire DTO representing an item mutation request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default, JsonSchema)]
pub struct ItemWireDto {
    /// Target criteria to locate the item.
    #[serde(default)]
    pub target: ItemTarget,

    /// Defense modifier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub defense: Option<NumericOp<u32>>,

    /// Current durability modifier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub durability: Option<NumericOp<u32>>,

    /// Maximum durability modifier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_durability: Option<NumericOp<u32>>,

    /// Stack quantity modifier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quantity: Option<NumericOp<u32>>,

    /// Total socket count (0..=6).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sockets: Option<u8>,

    /// Ethereal status.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_ethereal: Option<bool>,

    /// Identified status.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_identified: Option<bool>,

    /// Set or clear the name on identified V3 equipment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub personalization: Option<ItemPersonalization>,

    /// Enhanced damage modifier (%) (stat 17).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enhanced_damage: Option<NumericOp<i32>>,

    /// Flat minimum damage bonus (stat 21).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_damage: Option<NumericOp<i32>>,

    /// Flat maximum damage bonus (stat 22).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_damage: Option<NumericOp<i32>>,

    /// Replenish durability rate (stat 252).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replenish_durability: Option<NumericOp<i32>>,

    /// Replenish quantity rate (stat 253).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replenish_quantity: Option<NumericOp<i32>>,

    /// Indestructible status (stat 152).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_indestructible: Option<bool>,

    /// Ordered property modifications, applied after the named stat fields.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stats: Vec<ItemStatOpWireDto>,

    /// Ordered operations on existing primary properties, applied after ID-only stats.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keyed_stats: Vec<KeyedItemStatOpWireDto>,
}

/// Errors occurring during item mutation contract validation or resolution.
#[derive(Debug, Error)]
pub enum ItemContractError {
    #[error("Validation failed: {0}")]
    ValidationFailed(String),

    #[error("Target item not found matching criteria: {0}")]
    ItemNotFound(String),

    #[error("Field validation violations encountered")]
    FieldViolations(HashMap<String, Vec<FieldViolation>>),
}

impl From<ItemContractError> for ValidationErrorResponse {
    fn from(err: ItemContractError) -> Self {
        match err {
            ItemContractError::ValidationFailed(msg) => {
                Self::single(
                    "item",
                    FieldViolation::new(
                        "validation_failed",
                        msg,
                        "Ensure the item payload matches specification.",
                    ),
                )
            }
            ItemContractError::ItemNotFound(msg) => {
                Self::single(
                    "item.target",
                    FieldViolation::new(
                        "not_found",
                        msg,
                        "Check the item target index, code, or slot.",
                    ),
                )
            }
            ItemContractError::FieldViolations(errors) => Self {
                status: "validation_error",
                code: 422,
                message: "Validation failed for item mutation payload.",
                errors,
            },
        }
    }
}

/// Infallible domain contract for item mutations with validated values.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ItemMutationContract {
    pub target: ItemTarget,
    pub defense: Option<u32>,
    pub durability: Option<u32>,
    pub max_durability: Option<u32>,
    pub quantity: Option<u32>,
    pub sockets: Option<u8>,
    pub is_ethereal: Option<bool>,
    pub is_identified: Option<bool>,
    pub personalization: Option<ItemPersonalization>,
    pub is_indestructible: Option<bool>,
    pub enhanced_damage: Option<i32>,
    pub min_damage: Option<i32>,
    pub max_damage: Option<i32>,
    pub replenish_durability: Option<i32>,
    pub replenish_quantity: Option<i32>,
    pub stats: Vec<(u32, i32)>,
    pub keyed_stats: Vec<KeyedItemStatValue>,
}

/// Evaluated value for one saved primary property key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyedItemStatValue {
    pub stat_id: u32,
    pub param: u32,
    pub value: i32,
}

/// Boundary validator applying domain rules and invariants to item mutations.
pub struct ItemBoundaryValidator;

impl ItemBoundaryValidator {
    pub const MIN_DEFENSE: u32 = 0;
    pub const MAX_DEFENSE: u32 = 10_000;

    pub const MIN_DURABILITY: u32 = 0;
    pub const MAX_DURABILITY: u32 = 255;

    pub const MIN_QUANTITY: u32 = 0;
    pub const MAX_QUANTITY: u32 = 511;

    pub const MIN_SOCKETS: u8 = 0;
    pub const MAX_SOCKETS: u8 = 6;

    pub const MIN_STAT_VALUE: i32 = -32_768;
    pub const MAX_STAT_VALUE: i32 = 32_767;

    pub const MIN_ENHANCED_DAMAGE: i32 = -100;
    pub const MAX_ENHANCED_DAMAGE: i32 = 1000;

    pub const MIN_DAMAGE_BONUS: i32 = 0;
    pub const MAX_DAMAGE_BONUS: i32 = 500;

    pub const MIN_REPLENISH_DURABILITY: i32 = 1;
    pub const MAX_REPLENISH_DURABILITY: i32 = 100;

    pub const MIN_REPLENISH_QUANTITY: i32 = 1;
    pub const MAX_REPLENISH_QUANTITY: i32 = 100;

    pub(crate) fn validate_personalization(
        item: Option<&Item>,
        operation: &ItemPersonalization,
        identification: Option<bool>,
    ) -> Result<(), FieldViolation> {
        if identification == Some(false) {
            return Err(Self::personalization_violation("The result must remain identified."));
        }
        ItemEditor::validate_v3_personalized_name(item, operation.name())
            .map_err(Self::personalization_violation)
    }

    pub(crate) fn personalization_violation(message: &'static str) -> FieldViolation {
        FieldViolation::new(
            "invalid_personalization",
            message,
            "Use Set with a supported name or Clear on identified V3 equipment.",
        )
    }

    pub(crate) fn validate_v3_property_edit(
        item: &Item,
        requested_identification: Option<bool>,
    ) -> Result<(), FieldViolation> {
        if (!item.header.is_identified || requested_identification == Some(false))
            && item
                .body
                .d2r_v3_auxiliary
                .as_ref()
                .is_some_and(|aux| aux.save_version == 0x69)
        {
            return Err(FieldViolation::new(
                "unidentified_item",
                format!("D2R v3 item '{}' must be identified before and after a property edit.", item.code.trim()),
                "Identify the item in a separate operation before modifying its properties or stats.",
            ));
        }
        Ok(())
    }

    pub(crate) fn validate_unambiguous_v3_stat(item: &Item, stat_id: u32) -> Result<(), FieldViolation> {
        if !crate::engine::is_explicit_v105(item)
            || !crate::domain::stats::stat_cost(stat_id).is_some_and(|stat| stat.save_param_bits > 0)
        {
            return Ok(());
        }

        let mut matches = item.properties
            .iter()
            .chain(item.set_attributes.iter().flatten())
            .chain(&item.runeword_attributes)
            .filter(|property| property.stat_id == stat_id);
        if matches.nth(1).is_some() {
            return Err(FieldViolation::new(
                "ambiguous_item_property",
                format!("Stat ID {stat_id} matches multiple properties on the item."),
                "Omit the ambiguous stat operation.",
            ));
        }
        Ok(())
    }

    pub(crate) fn keyed_stat_violation(message: &'static str) -> FieldViolation {
        FieldViolation::new(
            "item_property_key_unresolved",
            message,
            "Select an existing writable property key on an identified V3 item and use its saved value range.",
        )
    }

    /// Validates an inbound wire DTO against domain boundaries and current item state.
    pub fn validate(
        dto: &ItemWireDto,
        current_item: Option<&Item>,
    ) -> Result<ItemMutationContract, ItemContractError> {
        let mut errors: HashMap<String, Vec<FieldViolation>> = HashMap::new();
        if let Some(operation) = &dto.personalization
            && let Err(violation) = Self::validate_personalization(current_item, operation, dto.is_identified)
        {
            errors.entry("item.personalization".to_string()).or_default().push(violation);
        }
        let template = current_item
            .and_then(|item| crate::data::repository::legacy_item_template(item.code.trim()));
        let is_compact_item =
            current_item.is_some_and(|item| item.is_compact || item.header.is_compact);
        let ethereal_transition = current_item.is_some_and(|item| {
            crate::domain::item::ethereal::is_v3_transition(item, dto.is_ethereal)
        });

        // 1. Defense Validation
        let evaluated_defense = if let Some(ref op) = dto.defense {
            if let Some(item) = current_item
                && (is_compact_item
                    || (item.defense.is_none() && !template.is_some_and(|t| t.is_armor)))
            {
                Self::record_numeric_violation(
                    &mut errors,
                    "item.defense",
                    FieldViolation::new(
                        "invalid_attribute",
                        format!("Item '{}' does not support defense.", item.code.trim()),
                        "Defense can only be modified on extended armor items.",
                    ),
                )
            } else {
                let current = current_item.and_then(|i| i.defense).unwrap_or(0);
                match Self::evaluate_u32_op(
                    "item.defense",
                    *op,
                    current,
                    Self::MIN_DEFENSE,
                    Self::MAX_DEFENSE,
                ) {
                    Ok(val) => Some(val),
                    Err(violation) => {
                        Self::record_numeric_violation(&mut errors, "item.defense", violation)
                    }
                }
            }
        } else {
            None
        };

        let lacks_durability_field = current_item.is_some_and(|item| {
            is_compact_item
                || (item.max_durability.is_none() && !template.is_some_and(|t| t.has_durability))
        });

        // 2. Max Durability Validation
        let evaluated_max_durability = if let Some(ref op) = dto.max_durability {
            if lacks_durability_field {
                let code = current_item.map_or("item", |i| i.code.trim());
                Self::record_numeric_violation(
                    &mut errors,
                    "item.max_durability",
                    FieldViolation::new(
                        "invalid_attribute",
                        format!("Item '{}' does not have durability.", code),
                        "Durability can only be modified on extended equipment with durability.",
                    ),
                )
            } else {
                let current = current_item.and_then(|i| i.max_durability).unwrap_or(0);
                match Self::evaluate_u32_op(
                    "item.max_durability",
                    *op,
                    current,
                    Self::MIN_DURABILITY,
                    Self::MAX_DURABILITY,
                ) {
                    Ok(val) => Some(val),
                    Err(violation) => Self::record_numeric_violation(
                        &mut errors,
                        "item.max_durability",
                        violation,
                    ),
                }
            }
        } else {
            None
        };

        // 3. Durability Validation
        let base_max_durability = evaluated_max_durability
            .or_else(|| current_item.and_then(|i| i.max_durability));
        let effective_max_durability = match (current_item, base_max_durability) {
            (Some(item), Some(base)) if base > 0 && crate::engine::is_explicit_v105(item) => {
                crate::engine::durability::effective_maximum_at_base(item, base, 0)
                    .unwrap_or(base)
                    .min(Self::MAX_DURABILITY)
            }
            (_, Some(base)) => base.min(Self::MAX_DURABILITY),
            (_, None) => Self::MAX_DURABILITY,
        };

        let evaluated_durability = if let Some(ref op) = dto.durability {
            if lacks_durability_field {
                let code = current_item.map_or("item", |i| i.code.trim());
                Self::record_numeric_violation(
                    &mut errors,
                    "item.durability",
                    FieldViolation::new(
                        "invalid_attribute",
                        format!("Item '{}' does not have durability.", code),
                        "Durability can only be modified on extended equipment with durability.",
                    ),
                )
            } else if current_item.is_some_and(|item| {
                item.current_durability.is_none() && effective_max_durability == 0
            }) {
                let code = current_item.map_or("item", |i| i.code.trim());
                Self::record_numeric_violation(
                    &mut errors,
                    "item.durability",
                    FieldViolation::new(
                        "no_durability",
                        format!("Item '{}' has zero maximum durability.", code),
                        "Items with zero maximum durability do not store current durability.",
                    ),
                )
            } else {
                let current = current_item.and_then(|i| i.current_durability).unwrap_or(0);
                match Self::evaluate_u32_op(
                    "item.durability",
                    *op,
                    current,
                    Self::MIN_DURABILITY,
                    if ethereal_transition { Self::MAX_DURABILITY } else { effective_max_durability },
                ) {
                    Ok(val) => Some(val),
                    Err(violation) => {
                        Self::record_numeric_violation(&mut errors, "item.durability", violation)
                    }
                }
            }
        } else if evaluated_max_durability.is_some()
            && !ethereal_transition
            && let Some(cur) = current_item.and_then(|i| i.current_durability)
            && cur > effective_max_durability
        {
            Self::record_numeric_violation(
                &mut errors,
                "item.durability",
                FieldViolation::new(
                    "invalid_state",
                    format!(
                        "Current durability ({cur}) exceeds resulting max durability ({effective_max_durability})."
                    ),
                    "Lower current durability alongside max_durability so durability does not exceed max durability.",
                )
                .with_rejected_value(cur)
                .with_constraint(Self::MIN_DURABILITY as u64, effective_max_durability as u64),
            )
        } else {
            None
        };

        // 4. Quantity Validation
        let evaluated_quantity = if let Some(ref op) = dto.quantity {
            let current = current_item.and_then(|i| i.quantity).unwrap_or(0);
            match Self::evaluate_u32_op("item.quantity", *op, current, Self::MIN_QUANTITY, Self::MAX_QUANTITY) {
                Ok(val) => Some(val),
                Err(violation) => Self::record_numeric_violation(&mut errors, "item.quantity", violation),
            }
        } else {
            None
        };

        // 5. Dynamic socket validation for the current host.
        let evaluated_sockets = if let Some(sockets) = dto.sockets {
            let source_max_sockets = current_item.and_then(|item| {
                crate::domain::item::socket_policy::item_socket_limit(item, item.header.level.unwrap_or(99))
            });
            let effective_max_sockets = source_max_sockets.unwrap_or(Self::MAX_SOCKETS);
            let filled_sockets = current_item.map_or(0, |item| {
                item.num_socketed_items
                    .max(item.socketed_items.len() as u8)
                    .max(
                        item.body
                            .d2r_v3_auxiliary
                            .as_ref()
                            .map_or(0, |a| a.filled_sockets),
                    )
            });
            let is_runeword =
                current_item.is_some_and(|item| item.is_runeword || item.header.is_runeword);
            if is_compact_item
                || (sockets > 0
                    && source_max_sockets.is_none()
                    && template.is_some_and(|t| !t.is_weapon && !(t.is_armor && t.has_durability)))
            {
                let item_code = current_item.map(|i| i.code.trim()).unwrap_or("item");
                errors.entry("item.sockets".to_string()).or_default().push(
                    FieldViolation::new(
                        "invalid_attribute",
                        format!("Item '{}' cannot have sockets.", item_code),
                        "Sockets can only be configured on extended weapons and armor.",
                    )
                    .with_rejected_value(sockets),
                );
                None
            } else if is_runeword {
                let item_code = current_item.map(|i| i.code.trim()).unwrap_or("item");
                errors.entry("item.sockets".to_string()).or_default().push(
                    FieldViolation::new(
                        "runeword_sockets_immutable",
                        format!("Runeword '{}' socket count cannot be modified.", item_code),
                        "Runeword sockets are fixed by the completed runeword sequence.",
                    )
                    .with_rejected_value(sockets),
                );
                None
            } else if sockets < filled_sockets {
                let item_code = current_item.map(|i| i.code.trim()).unwrap_or("item");
                errors.entry("item.sockets".to_string()).or_default().push(
                    FieldViolation::new(
                        "invalid_state",
                        format!(
                            "Socket count {} cannot be less than filled sockets ({}) on '{}'.",
                            sockets, filled_sockets, item_code
                        ),
                        "Remove socketed items before reducing socket capacity.",
                    )
                    .with_rejected_value(sockets)
                    .with_constraint(filled_sockets as u64, effective_max_sockets as u64),
                );
                None
            } else if sockets > effective_max_sockets {
                let item_code = current_item.map(|i| i.code.trim()).unwrap_or("item");
                let hint = if effective_max_sockets == 0 {
                    format!("Item '{}' cannot have sockets.", item_code)
                } else {
                    format!("Item sockets must be an integer between {} and {}.", Self::MIN_SOCKETS, effective_max_sockets)
                };
                errors.entry("item.sockets".to_string()).or_default().push(
                    FieldViolation::new(
                        "invalid_range",
                        format!("Socket count {} exceeds maximum allowable of {} for item '{}'.", sockets, effective_max_sockets, item_code),
                        hint,
                    )
                    .with_rejected_value(sockets)
                    .with_constraint(Self::MIN_SOCKETS as u64, effective_max_sockets as u64),
                );
                None
            } else {
                Some(sockets)
            }
        } else {
            None
        };

        // 6. Ethereal Invariant Validation
        if let Some(ethereal) = dto.is_ethereal {
            if let Some(item) = current_item {
                let non_ethereal_types = ["ring", "amul", "char", "csch", "mcha", "scha", "rune", "scro", "poti"];
                let types = crate::domain::item::type_hierarchy::get_all_item_types(&item.code);
                let disallowed_by_template =
                    ethereal && template.is_some_and(|t| !t.is_weapon && !(t.is_armor && t.has_durability));
                if is_compact_item
                    || (ethereal
                        && (types.iter().any(|t| non_ethereal_types.contains(t))
                            || disallowed_by_template))
                {
                    errors.entry("item.is_ethereal".to_string()).or_default().push(
                        FieldViolation::new(
                            "invalid_attribute",
                            format!("Item '{}' cannot have ethereal property.", item.code.trim()),
                            "Compact items, jewelry, charms, runes, scrolls, and potions cannot possess ethereal status.",
                        )
                        .with_rejected_value(ethereal),
                    );
                }
            }
        }

        // 7. Stackable Quantity vs Durability Invariant
        if dto.quantity.is_some() {
            if let Some(item) = current_item {
                let base_spec = crate::data::item_specs::get_base_item_spec(&item.code);
                if item.quantity.is_none() && base_spec.map_or(false, |s| s.durability > 0) {
                    errors.entry("item.quantity".to_string()).or_default().push(
                        FieldViolation::new(
                            "not_stackable",
                            format!("Item '{}' is not a stackable or throwing item.", item.code.trim()),
                            "Quantity can only be modified on stackable items (throwing weapons, potions, keys, arrows/bolts).",
                        ),
                    );
                }
            }
        }

        if dto.durability.is_some() {
            if let Some(item) = current_item {
                if item.current_durability.is_none() && item.quantity.is_some() {
                    errors.entry("item.durability".to_string()).or_default().push(
                        FieldViolation::new(
                            "no_durability",
                            format!("Stackable item '{}' does not use durability.", item.code.trim()),
                            "Throwing weapons and consumables track stack quantity rather than durability.",
                        ),
                    );
                }
            }
        }

        // 8. Stats & High-Level Damage / Replenishment Evaluation
        let has_property_edit = dto.enhanced_damage.is_some()
            || dto.min_damage.is_some()
            || dto.max_damage.is_some()
            || dto.replenish_durability.is_some()
            || dto.replenish_quantity.is_some()
            || dto.is_indestructible.is_some()
            || !dto.stats.is_empty()
            || !dto.keyed_stats.is_empty();
        if has_property_edit
            && let Some(item) = current_item
        {
            if is_compact_item {
                errors.entry("item.stats".to_string()).or_default().push(
                    FieldViolation::new(
                        "invalid_attribute",
                        format!("Compact item '{}' does not support property stats.", item.code.trim()),
                        "Properties can only be modified on identified extended items.",
                    ),
                );
            } else if let Err(violation) = Self::validate_v3_property_edit(item, dto.is_identified) {
                errors.entry("item.stats".to_string()).or_default().push(violation);
            }
        }

        let mut evaluated_stats = Vec::new();

        let upsert_stat = |stats: &mut Vec<(u32, i32)>, stat_id: u32, value: i32| {
            if let Some((_, existing)) = stats.iter_mut().find(|(id, _)| *id == stat_id) {
                *existing = value;
            } else {
                stats.push((stat_id, value));
            }
        };

        let get_current_stat = |stat_id: u32| -> i32 {
            current_item
                .and_then(|i| {
                    i.properties
                        .iter()
                        .find(|p| p.stat_id == stat_id)
                        .map(|p| p.value)
                        .or_else(|| {
                            i.stats
                                .properties
                                .iter()
                                .find(|p| p.stat_id == stat_id)
                                .map(|p| p.value)
                        })
                })
                .unwrap_or(0)
        };

        // Enhanced damage (stat 17 paired with stat 18 per D2R_V3_PAIRED_STAT_IDS)
        let evaluated_ed = if let Some(ref op) = dto.enhanced_damage {
            let current = get_current_stat(17);
            match Self::evaluate_i32_op("item.enhanced_damage", *op, current, Self::MIN_ENHANCED_DAMAGE, Self::MAX_ENHANCED_DAMAGE) {
                Ok(val) => {
                    upsert_stat(&mut evaluated_stats, 17, val);
                    upsert_stat(&mut evaluated_stats, 18, val);
                    Some(val)
                }
                Err(v) => Self::record_numeric_violation(&mut errors, "item.enhanced_damage", v),
            }
        } else {
            None
        };

        // Flat minimum damage bonus (stat 21)
        let evaluated_min_dmg = if let Some(ref op) = dto.min_damage {
            let current = get_current_stat(21);
            match Self::evaluate_i32_op("item.min_damage", *op, current, Self::MIN_DAMAGE_BONUS, Self::MAX_DAMAGE_BONUS) {
                Ok(val) => {
                    upsert_stat(&mut evaluated_stats, 21, val);
                    Some(val)
                }
                Err(v) => Self::record_numeric_violation(&mut errors, "item.min_damage", v),
            }
        } else {
            None
        };

        // Flat maximum damage bonus (stat 22)
        let evaluated_max_dmg = if let Some(ref op) = dto.max_damage {
            let current = get_current_stat(22);
            match Self::evaluate_i32_op("item.max_damage", *op, current, Self::MIN_DAMAGE_BONUS, Self::MAX_DAMAGE_BONUS) {
                Ok(val) => {
                    upsert_stat(&mut evaluated_stats, 22, val);
                    Some(val)
                }
                Err(v) => Self::record_numeric_violation(&mut errors, "item.max_damage", v),
            }
        } else {
            None
        };

        // Replenish durability rate (stat 252)
        let evaluated_rep_dur = if let Some(ref op) = dto.replenish_durability {
            let current = get_current_stat(252);
            match Self::evaluate_i32_op("item.replenish_durability", *op, current, Self::MIN_REPLENISH_DURABILITY, Self::MAX_REPLENISH_DURABILITY) {
                Ok(val) => {
                    upsert_stat(&mut evaluated_stats, 252, val);
                    Some(val)
                }
                Err(v) => Self::record_numeric_violation(&mut errors, "item.replenish_durability", v),
            }
        } else {
            None
        };

        // Replenish quantity rate (stat 253)
        let evaluated_rep_quant = if let Some(ref op) = dto.replenish_quantity {
            let current = get_current_stat(253);
            match Self::evaluate_i32_op("item.replenish_quantity", *op, current, Self::MIN_REPLENISH_QUANTITY, Self::MAX_REPLENISH_QUANTITY) {
                Ok(val) => {
                    upsert_stat(&mut evaluated_stats, 253, val);
                    Some(val)
                }
                Err(v) => Self::record_numeric_violation(&mut errors, "item.replenish_quantity", v),
            }
        } else {
            None
        };

        // Indestructible flag (stat 152)
        if let Some(indestructible) = dto.is_indestructible {
            upsert_stat(&mut evaluated_stats, 152, if indestructible { 1 } else { 0 });
        }

        // Raw stat operations see the last accepted named or raw value for the same ID.
        let v3_wire_values = !is_compact_item && current_item.is_some_and(crate::engine::is_explicit_v105);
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
                .unwrap_or_else(|| get_current_stat(stat_id));
            let bounds = v3_wire_values
                .then_some(stat_id)
                .and_then(crate::domain::stats::stat_cost)
                .filter(|stat| (1..=32).contains(&stat.save_bits))
                .map_or((Self::MIN_STAT_VALUE, Self::MAX_STAT_VALUE), |stat| {
                    let encoded_max = (1_i64 << stat.save_bits) - 1;
                    let logical_max = i32::try_from(encoded_max - i64::from(stat.save_add))
                        .unwrap_or(i32::MAX);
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

        // Recompute effective max durability when stat 73 or 75 changes on V3 items,
        // and evaluate indestructible invariants uniformly against final evaluated stats.
        let edited_durability_bonus_stat = evaluated_stats
            .iter()
            .any(|&(id, _)| matches!(id, 73 | 75));
        let final_effective_max_durability = if edited_durability_bonus_stat
            && !ethereal_transition
            && let Some(item) = current_item
            && let Some(base) = base_max_durability.filter(|&base| base > 0)
            && crate::engine::is_explicit_v105(item)
        {
            let mut preview = item.clone();
            let mut editor = ItemEditor::new(&mut preview);
            for &(id, value) in &evaluated_stats {
                if !matches!(id, 73 | 75) {
                    continue;
                }
                let already_present = item
                    .properties
                    .iter()
                    .chain(item.stats.properties.iter())
                    .chain(item.set_attributes.iter().flatten())
                    .chain(item.runeword_attributes.iter())
                    .any(|property| property.stat_id == id);
                if already_present {
                    editor.set_stat(id, value);
                } else {
                    editor.add_property(id, value);
                }
            }
            editor.commit();
            crate::engine::durability::effective_maximum_at_base(&preview, base, 0)
                .unwrap_or(base)
                .min(Self::MAX_DURABILITY)
        } else {
            effective_max_durability
        };
        if edited_durability_bonus_stat
            && !ethereal_transition
            && let Some(item) = current_item
            && let Some(cur) = evaluated_durability.or(item.current_durability)
            && cur > final_effective_max_durability
            && !errors.contains_key("item.durability")
        {
            Self::record_numeric_violation::<()>(
                &mut errors,
                "item.durability",
                FieldViolation::new(
                    "invalid_state",
                    format!(
                        "Current durability ({cur}) exceeds resulting max durability ({final_effective_max_durability})."
                    ),
                    "Lower current durability alongside max_durability so durability does not exceed max durability.",
                )
                .with_rejected_value(cur)
                .with_constraint(Self::MIN_DURABILITY as u64, final_effective_max_durability as u64),
            );
        }

        let evaluated_indestructible_stat = evaluated_stats
            .iter()
            .find_map(|&(id, value)| (id == 152).then_some(value));
        let is_indestructible_active = match evaluated_indestructible_stat {
            Some(value) => value > 0,
            None => current_item.map_or(false, |it| {
                it.stats.properties.iter().any(|p| p.stat_id == 152 && p.raw_value > 0)
                    || it.properties.iter().any(|p| p.stat_id == 152 && p.value > 0)
            }),
        };
        let explicit_indestructible_enable = evaluated_indestructible_stat.is_some_and(|v| v > 0);
        if is_indestructible_active {
            let check_existing_durability = !ethereal_transition
                && (explicit_indestructible_enable
                    || evaluated_max_durability.is_some()
                    || edited_durability_bonus_stat);
            let resulting_durability = evaluated_durability.or_else(|| {
                if check_existing_durability && base_max_durability.is_some() {
                    current_item.and_then(|i| i.current_durability)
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
                if !ethereal_transition && cur < final_effective_max_durability {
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

        let mut evaluated_keyed_stats: Vec<KeyedItemStatValue> = Vec::new();
        for (index, request) in dto.keyed_stats.iter().enumerate() {
            let field = format!("item.keyed_stats[{index}].value");
            let Some(item) = current_item else {
                errors.entry(field).or_default().push(Self::keyed_stat_violation("A saved item is required"));
                continue;
            };
            let (position, bounds, _) = match ItemEditor::primary_parameterized_stat(item, request.stat_id, request.param) {
                Ok(target) => target,
                Err(message) => {
                    errors.entry(field).or_default().push(Self::keyed_stat_violation(message));
                    continue;
                }
            };
            let previous = evaluated_keyed_stats.iter_mut().find(|change| {
                change.stat_id == request.stat_id && change.param == request.param
            });
            let current = previous.as_ref().map(|change| change.value).or_else(|| {
                evaluated_stats.iter().find_map(|&(id, value)| (id == request.stat_id).then_some(value))
            }).unwrap_or(item.properties[position].value);
            match Self::evaluate_i32_op(&field, request.op, current, *bounds.start(), *bounds.end()) {
                Ok(value) => {
                    if let Some(change) = previous {
                        change.value = value;
                    } else {
                        evaluated_keyed_stats.push(KeyedItemStatValue { stat_id: request.stat_id, param: request.param, value });
                    }
                }
                Err(violation) => errors.entry(field).or_default().push(violation),
            }
        }

        if let Some(item) = current_item.filter(|item| uses_v3_stack_quantity(item)) {
            let extra = evaluated_stats.iter().find_map(|&(id, value)| {
                (id == EXTRA_STACK_STAT_ID).then_some(value)
            });
            let quantity = evaluated_quantity.or_else(|| extra.and(item.quantity));
            if let Some(quantity) = quantity {
                let preview = if extra.is_some() || dto.is_identified.is_some() || evaluated_sockets.is_some() {
                    let mut updated = item.clone();
                    let mut editor = ItemEditor::new(&mut updated);
                    if let Some(sockets) = evaluated_sockets {
                        editor.set_sockets(sockets);
                    }
                    if let Some(identified) = dto.is_identified {
                        editor.set_identified(identified);
                    }
                    if let Some(value) = extra {
                        let already_present = item.properties.iter()
                            .chain(item.stats.properties.iter())
                            .chain(item.set_attributes.iter().flatten())
                            .chain(item.runeword_attributes.iter())
                            .any(|property| property.stat_id == EXTRA_STACK_STAT_ID);
                        if already_present {
                            editor.set_stat(EXTRA_STACK_STAT_ID, value);
                        } else {
                            editor.add_property(EXTRA_STACK_STAT_ID, value);
                        }
                    }
                    editor.commit();
                    Some(updated)
                } else {
                    None
                };
                if let Err(violation) = Self::validate_stack_quantity(preview.as_ref().unwrap_or(item), quantity) {
                    errors.entry("item.quantity".to_string()).or_default().push(violation);
                }
            }
        }

        if !errors.is_empty() {
            return Err(ItemContractError::FieldViolations(errors));
        }

        Ok(ItemMutationContract {
            target: dto.target.clone(),
            defense: evaluated_defense,
            durability: evaluated_durability,
            max_durability: evaluated_max_durability,
            quantity: evaluated_quantity,
            sockets: evaluated_sockets,
            is_ethereal: dto.is_ethereal,
            is_identified: dto.is_identified,
            personalization: dto.personalization.clone(),
            is_indestructible: dto.is_indestructible,
            enhanced_damage: evaluated_ed,
            min_damage: evaluated_min_dmg,
            max_damage: evaluated_max_dmg,
            replenish_durability: evaluated_rep_dur,
            replenish_quantity: evaluated_rep_quant,
            stats: evaluated_stats,
            keyed_stats: evaluated_keyed_stats,
        })
    }

    pub(crate) fn validate_stack_quantity(item: &Item, quantity: u32) -> Result<(), FieldViolation> {
        if !uses_v3_stack_quantity(item) {
            return Ok(());
        }
        let max = capacity_for_v3_edit(item).ok_or_else(|| {
            FieldViolation::new(
                "unresolved_stack_capacity",
                format!("Item '{}' has no verified stack capacity for this edit.", item.code.trim()),
                "Check the quantity field and identify any stack-size effects before editing.",
            )
            .with_rejected_value(quantity)
        })?;
        Self::evaluate_u32_op("item.quantity", NumericOp::Set(quantity), 0, Self::MIN_QUANTITY, max)
            .map(|_| ())
    }

    /// Record one numeric violation and keep later field evaluation active.
    fn record_numeric_violation<T>(
        errors: &mut HashMap<String, Vec<FieldViolation>>,
        field: &str,
        violation: FieldViolation,
    ) -> Option<T> {
        errors.entry(field.to_string()).or_default().push(violation);
        None
    }

    pub fn evaluate_u32_op(
        field: &str,
        op: NumericOp<u32>,
        current: u32,
        min: u32,
        max: u32,
    ) -> Result<u32, FieldViolation> {
        match op {
            NumericOp::Set(target) => {
                if target < min || target > max {
                    Err(FieldViolation::new(
                        "invalid_range",
                        format!("Field '{}' target value {} is outside allowable range [{}, {}].", field, target, min, max),
                        format!("Enter an integer between {} and {}.", min, max),
                    )
                    .with_rejected_value(target)
                    .with_constraint(min as u64, max as u64))
                } else {
                    Ok(target)
                }
            }
            NumericOp::Add(delta) => {
                let resulting = current.saturating_add(delta);
                if resulting > max {
                    Err(FieldViolation::new(
                        "overflow",
                        format!("Field '{}' resulting value {} (current {} + delta {}) exceeds maximum of {}.", field, resulting, current, delta, max),
                        format!("Max allowable increment is {}.", max.saturating_sub(current)),
                    )
                    .with_rejected_value(delta)
                    .with_constraint(min as u64, max as u64))
                } else {
                    Ok(resulting)
                }
            }
            NumericOp::Sub(delta) => {
                if delta > current || current.saturating_sub(delta) < min {
                    let resulting = current.saturating_sub(delta);
                    Err(FieldViolation::new(
                        "underflow",
                        format!("Field '{}' resulting value {} (current {} - delta {}) falls below minimum of {}.", field, resulting, current, delta, min),
                        format!("Max allowable decrement is {}.", current.saturating_sub(min)),
                    )
                    .with_rejected_value(delta)
                    .with_constraint(min as u64, max as u64))
                } else {
                    Ok(current - delta)
                }
            }
        }
    }

    pub fn evaluate_i32_op(
        field: &str,
        op: NumericOp<i32>,
        current: i32,
        min: i32,
        max: i32,
    ) -> Result<i32, FieldViolation> {
        match op {
            NumericOp::Set(target) => {
                if target < min || target > max {
                    Err(FieldViolation::new(
                        "invalid_range",
                        format!("Field '{}' target value {} is outside allowable range [{}, {}].", field, target, min, max),
                        format!("Enter an integer between {} and {}.", min, max),
                    )
                    .with_rejected_value(target))
                } else {
                    Ok(target)
                }
            }
            NumericOp::Add(delta) | NumericOp::Sub(delta) => {
                let change = if matches!(op, NumericOp::Add(_)) {
                    i64::from(delta)
                } else {
                    -i64::from(delta)
                };
                let resulting = i64::from(current) + change;
                if resulting > i64::from(max) {
                    Err(FieldViolation::new(
                        "overflow",
                        format!("Field '{field}' resulting value {resulting} exceeds maximum of {max}."),
                        format!("Max allowable increment is {}.", (max as i64) - (current as i64)),
                    )
                    .with_rejected_value(delta))
                } else if resulting < i64::from(min) {
                    Err(FieldViolation::new(
                        "underflow",
                        format!("Field '{field}' resulting value {resulting} falls below minimum of {min}."),
                        format!("Max allowable decrement is {}.", (current as i64) - (min as i64)),
                    )
                    .with_rejected_value(delta))
                } else {
                    Ok(resulting as i32)
                }
            }
        }
    }
}
