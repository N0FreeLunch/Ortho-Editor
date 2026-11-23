use super::{AffixGenerationError, ItemBuilder, ItemQuality, error, finish_properties};
use crate::data::DataRepository;
use crate::data::generated::layout_policy::{D2rV3ExtendedPayloadWidths, ItemPayloadFieldWidths};
use crate::data::item_specs::get_base_item_spec;
use crate::data::quality_items::LOW_QUALITY_SUBTYPES;
use crate::domain::stats::fits_unsigned_save_field;

/// The wear and reduced maximum stored for durable Low equipment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LowQualityDurability {
    pub current: u32,
    pub maximum: u32,
}

/// Logical physical field values for a Low item in the D2R V3 layout.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct LowQualityPhysicalFields {
    /// Required for armor. This is the stored defense after the quality adjustment.
    pub defense: Option<u32>,
    /// Required for durable bases. Supply the reduced maximum selected for this item.
    pub durability: Option<LowQualityDurability>,
    /// For stackable equipment, omission selects the source stack maximum.
    pub quantity: Option<u32>,
}

impl ItemBuilder {
    /// Authors a Low equipment subtype with explicit stored defense and wear.
    /// Apply this before automatic affixes. The public list initially has no effects.
    pub fn generated_low_quality(
        mut self,
        subtype: u8,
        physical: LowQualityPhysicalFields,
    ) -> Result<Self, AffixGenerationError> {
        self.plain_quality_context("unsupported_low_quality_base_context")?;
        let code = self.item.body.code.trim();
        if usize::from(subtype) >= LOW_QUALITY_SUBTYPES.len()
            || u32::from(subtype) >= (1 << ItemPayloadFieldWidths::QUALITY_SUBTYPE)
        {
            return Err(error("unknown_low_quality_subtype", subtype.to_string()));
        }
        let template = DataRepository::get_item_template(code)
            .ok_or_else(|| error("unknown_item_code", code))?;
        let base =
            get_base_item_spec(code).ok_or_else(|| error("missing_base_physical_source", code))?;
        if !(template.is_weapon || (template.is_armor && template.has_durability)) {
            return Err(error("ineligible_low_quality_base", code));
        }

        if template.is_armor != physical.defense.is_some()
            || physical
                .defense
                .is_some_and(|value| !fits_unsigned_save_field(31, value))
        {
            return Err(error("invalid_low_quality_defense", code));
        }
        let (current, maximum) = match (base.durability_without_modifiers(), physical.durability) {
            (0, None) => (None, 0),
            (base, Some(wear))
                if (1..=u32::from(base)).contains(&wear.maximum)
                    && wear.current <= wear.maximum
                    && fits_unsigned_save_field(72, wear.current)
                    && fits_unsigned_save_field(73, wear.maximum) =>
            {
                (Some(wear.current), wear.maximum)
            }
            _ => return Err(error("invalid_low_quality_durability", code)),
        };
        let quantity = if template.is_stackable {
            let maximum = template
                .max_stack
                .ok_or_else(|| error("missing_low_quality_stack_size", code))?;
            let selected = physical.quantity.unwrap_or(maximum);
            if selected > maximum || selected >= (1 << D2rV3ExtendedPayloadWidths::QUANTITY) {
                return Err(error("invalid_low_quality_quantity", code));
            }
            Some(selected)
        } else if physical.quantity.is_some() {
            return Err(error("unexpected_low_quality_quantity", code));
        } else {
            None
        };

        let properties = finish_properties(Default::default())?;
        self.item.set_defense(physical.defense);
        self.item.set_durability(current, Some(maximum));
        self.item.set_quantity(quantity);
        if let Some(auxiliary) = &mut self.item.body.d2r_v3_auxiliary {
            auxiliary.has_quantity = quantity.is_some();
            auxiliary.alignment_padding = None;
        }
        Ok(self
            .quality(ItemQuality::Low)
            .quality_subtype(Some(subtype))
            .properties(properties)
            .properties_complete(true))
    }
}
