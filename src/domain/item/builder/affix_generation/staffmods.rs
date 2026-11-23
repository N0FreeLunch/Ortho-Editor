use super::{
    AffixGenerationError, ItemBuilder, ItemQuality, encoded_property, error, finish_properties,
    policy,
};
use crate::data::generated::intrinsics::ITEM_INTRINSIC_SOURCES;
use crate::data::generated::layout_policy::LEGACY_PROPERTY_STREAM_POLICY;
use crate::data::generated::skills::SKILLS;
use std::collections::BTreeMap;

/// One selected class skill with an additive rank bonus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaffmodChoice {
    pub skill_id: u16,
    pub bonus: u8,
}

impl ItemBuilder {
    /// Adds selected staffmods to the authored primary list while retaining other affix effects.
    /// Apply this after generating the item's Magic or Rare affixes.
    pub fn generated_staffmods(
        self,
        choices: &[StaffmodChoice],
    ) -> Result<Self, AffixGenerationError> {
        self.affix_augmentation_context()?;
        if !matches!(
            self.item.header.quality,
            Some(ItemQuality::Normal | ItemQuality::High | ItemQuality::Magic | ItemQuality::Rare)
        ) {
            return Err(error(
                "unsupported_staffmod_quality",
                "Expected a Normal, Superior, Magic or Rare item",
            ));
        }
        if !(1..=policy::STAFFMOD_MAX_SKILLS).contains(&choices.len()) {
            return Err(error("staffmod_count", choices.len().to_string()));
        }
        let code = self.item.body.code.trim();
        let class = ITEM_INTRINSIC_SOURCES
            .iter()
            .find(|source| source.code == code)
            .and_then(|source| source.staffmods_class)
            .ok_or_else(|| error("ineligible_staffmod_base", code))?;

        let mut ranks = BTreeMap::new();
        for &StaffmodChoice { skill_id, bonus } in choices {
            let skill_id = u32::from(skill_id);
            if !(1..=policy::STAFFMOD_MAX_BONUS).contains(&bonus) {
                return Err(error("staffmod_bonus", bonus.to_string()));
            }
            if !SKILLS
                .iter()
                .any(|skill| skill.id == skill_id && skill.charclass == class)
            {
                return Err(error(
                    "ineligible_staffmod_skill",
                    format!("{class}:{skill_id}"),
                ));
            }
            if ranks
                .insert((policy::STAFFMOD_STAT_ID, skill_id), i32::from(bonus))
                .is_some()
            {
                return Err(error("duplicate_staffmod_skill", skill_id.to_string()));
            }
        }

        let current = &self.item.properties;
        if current.is_empty() && self.item.stats.properties.is_empty() {
            return Ok(self
                .properties(finish_properties(ranks)?)
                .properties_complete(true));
        }
        let terminal = (1 << LEGACY_PROPERTY_STREAM_POLICY.stat_id_bits) - 1;
        let Some((last, primary)) = current.split_last() else {
            return Err(error("invalid_staffmod_primary_list", code));
        };
        if !self.item.properties_complete
            || *current != self.item.stats.properties
            || last.stat_id != terminal
            || primary.iter().any(|property| property.stat_id >= terminal)
        {
            return Err(error("invalid_staffmod_primary_list", code));
        }
        if primary
            .iter()
            .any(|property| property.stat_id == policy::STAFFMOD_STAT_ID)
        {
            return Err(error("staffmod_stat_already_present", code));
        }
        let new_properties = ranks
            .into_iter()
            .map(|((id, param), value)| encoded_property(id, param, value))
            .collect::<Result<Vec<_>, _>>()?;
        let index = current
            .iter()
            .position(|property| property.stat_id > policy::STAFFMOD_STAT_ID)
            .expect("the validated primary list has a terminator");
        let mut combined = current.clone();
        combined.splice(index..index, new_properties);
        Ok(self.properties(combined))
    }
}
