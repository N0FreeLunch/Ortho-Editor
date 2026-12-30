//! Resolve physical fields when an existing V3 item changes Ethereal state.

use super::{Item, ItemQuality};
use crate::data::DataRepository;
use crate::data::item_specs::get_base_item_spec;
use crate::domain::stats::fits_unsigned_save_field;
use crate::engine::durability::{effective_maximum_at_base, is_active_indestructible_property};
use crate::engine::is_explicit_v105;

#[derive(Default, Clone, Copy)]
pub(crate) struct PhysicalFieldEdits {
    pub defense: Option<u32>,
    pub current_durability: Option<u32>,
    pub max_durability: Option<u32>,
}

pub(crate) struct EtherealEditError {
    pub field: &'static str,
    pub message: &'static str,
}

impl EtherealEditError {
    fn new(field: &'static str, message: &'static str) -> Self {
        Self { field, message }
    }
}

pub(crate) fn ethereal_defense(base: u32) -> u32 {
    base + base / 2
}

pub(crate) fn ethereal_maximum(base: u32) -> u32 {
    base / 2 + 1
}

pub(crate) fn v3_transition_target(item: &Item, requested: Option<bool>) -> Option<bool> {
    requested.filter(|&enabled| is_explicit_v105(item) && enabled != item.header.is_ethereal)
}

pub(crate) fn resolve_v3_transition(
    item: &Item,
    resulting_effects: &Item,
    enabled: bool,
    edits: PhysicalFieldEdits,
) -> Result<PhysicalFieldEdits, EtherealEditError> {
    let incompatible = || {
        EtherealEditError::new(
            "is_ethereal",
            "Ethereal conversion requires identified V3 equipment with stored durability and a resolved property list.",
        )
    };
    let code = item.code.trim();
    let template = DataRepository::get_item_template(code).ok_or_else(incompatible)?;
    let spec = get_base_item_spec(code).ok_or_else(incompatible)?;
    let normal_maximum = u32::from(spec.durability_without_modifiers());
    if item.header.is_compact
        || !item.header.is_identified
        || !item.is_completely_parsed()
        || !resulting_effects.is_completely_parsed()
        || !(template.is_armor || template.is_weapon)
        || !template.has_durability
        || template.has_quest_difficulty
        || normal_maximum == 0
        || (enabled && matches!(item.quality, Some(ItemQuality::Low | ItemQuality::Set)))
    {
        return Err(incompatible());
    }

    let stored_maximum = item.max_durability.ok_or_else(incompatible)?;
    let stored_current = item.current_durability.ok_or_else(incompatible)?;
    if stored_maximum == 0
        || item.body.max_durability != Some(stored_maximum)
        || item.body.current_durability != Some(stored_current)
        || item.body.defense != item.defense
    {
        return Err(incompatible());
    }
    let ethereal_maximum = ethereal_maximum(normal_maximum);
    let (expected_source, default_maximum) = if enabled {
        (normal_maximum, ethereal_maximum)
    } else {
        (ethereal_maximum, normal_maximum)
    };
    let maximum = edits.max_durability.or_else(|| {
        (stored_maximum == expected_source).then_some(default_maximum)
    }).ok_or_else(|| EtherealEditError::new(
        "max_durability", "Specify maximum durability when the stored base maximum differs from the source value.",
    ))?;
    if maximum == 0 || !fits_unsigned_save_field(73, maximum) {
        return Err(EtherealEditError::new(
            "max_durability",
            "The resulting maximum must be positive and fit its saved field.",
        ));
    }

    let effective = |model: &Item, base| {
        effective_maximum_at_base(model, base, 0)
            .map_err(|error| EtherealEditError::new("durability", error.message()))
    };
    let target_effective = effective(resulting_effects, maximum)?;
    let current = match edits.current_durability {
        Some(value) => value,
        None => {
            let wear = effective(item, stored_maximum)?.checked_sub(stored_current);
            wear.and_then(|missing| target_effective.checked_sub(missing))
                .ok_or_else(|| {
                    EtherealEditError::new(
                        "durability",
                        "Specify current durability when the existing wear cannot be preserved.",
                    )
                })?
        }
    };
    if current > target_effective || !fits_unsigned_save_field(72, current) {
        return Err(EtherealEditError::new(
            "durability",
            "The resulting current durability exceeds the effective maximum or its saved field.",
        ));
    }
    if resulting_effects
        .properties
        .iter()
        .chain(&resulting_effects.runeword_attributes)
        .any(is_active_indestructible_property)
        && (current == 0 || current != target_effective)
    {
        return Err(EtherealEditError::new(
            "durability",
            "Indestructible items must retain full durability.",
        ));
    }

    let defense = if template.is_armor {
        let old_defense = item
            .defense
            .filter(|&value| fits_unsigned_save_field(31, value))
            .ok_or_else(incompatible)?;
        let defense = match edits.defense {
            Some(value) => value,
            None if enabled => ethereal_defense(old_defense),
            None => {
                let inverse = (old_defense * 2).div_ceil(3);
                if ethereal_defense(inverse) != old_defense {
                    return Err(EtherealEditError::new(
                        "defense",
                        "Specify defense when the saved Ethereal value has no exact inverse.",
                    ));
                }
                inverse
            }
        };
        if !fits_unsigned_save_field(31, defense) {
            return Err(EtherealEditError::new(
                "defense",
                "The resulting defense exceeds its saved field.",
            ));
        }
        Some(defense)
    } else if edits.defense.is_some() || item.defense.is_some() {
        return Err(EtherealEditError::new(
            "defense",
            "Weapons cannot store defense.",
        ));
    } else {
        None
    };

    Ok(PhysicalFieldEdits {
        defense,
        current_durability: Some(current),
        max_durability: Some(maximum),
    })
}
