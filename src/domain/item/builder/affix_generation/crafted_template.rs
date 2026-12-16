use super::{
    AffixChoice, AffixGenerationError, AffixRoll, BTreeMap, CreationFamily, ItemBuilder,
    ItemQuality, RareAffixSegment, add_effects, error, finish_properties, selected_named_affixes,
};
use crate::data::generated::crafted_construction::{
    CRAFTED_CREATION_REJECTIONS, CRAFTED_CREATION_TEMPLATES,
};

impl ItemBuilder {
    /// Builds a selected Craft recipe outcome on an explicitly configured base.
    /// The fixed recipe and each alternating prefix/suffix slot have independent rolls.
    pub fn generated_crafted_template(
        mut self,
        recipe_id: u32,
        fixed_roll: &AffixRoll,
        names: [u8; 2],
        choices: [Option<AffixChoice>; 6],
    ) -> Result<Self, AffixGenerationError> {
        let types = self.affix_creation_context()?;
        let selected = selected_named_affixes(&choices);
        if !(1..=4).contains(&selected.len()) {
            return Err(error("crafted_affix_count", selected.len().to_string()));
        }
        if self.item.header.is_socketed || !self.item.socketed_items.is_empty() {
            return Err(error("crafted_socketed_base", &self.item.body.code));
        }
        let recipe = CRAFTED_CREATION_TEMPLATES
            .iter()
            .find(|recipe| recipe.id == recipe_id)
            .ok_or_else(|| {
                if let Some((_, reason)) = CRAFTED_CREATION_REJECTIONS
                    .iter()
                    .find(|&&(id, _)| id == recipe_id)
                {
                    error("rejected_crafted_recipe", *reason)
                } else {
                    error("unknown_crafted_recipe", recipe_id.to_string())
                }
            })?;
        let code = self.item.body.code.trim();
        let eligible = match recipe.allowed_type {
            Some(item_type) => types.contains(&item_type),
            None => recipe.allowed_codes.contains(&code),
        };
        if !eligible {
            return Err(error(
                "ineligible_crafted_base",
                format!("{recipe_id}:{code}"),
            ));
        }

        let mut output = BTreeMap::new();
        let fixed = add_effects(
            &mut output,
            recipe.effects,
            &format!("Crafted:{recipe_id}"),
            fixed_roll,
            &types,
            CreationFamily::Crafted,
        )?;
        let selected_defense = self.add_selected_affixes(
            &mut output,
            &types,
            &selected,
            true,
            fixed.enhanced_damage_roll,
        )?;
        self.apply_generated_armor_defense(selected_defense, fixed.armor_defense_applications)?;
        let properties = finish_properties(output)?;
        let affixes = choices.map(|choice| choice.map(|a| a.id));
        Ok(self
            .quality(ItemQuality::Crafted)
            .magic_affixes(None, None)
            .unique_or_set_id(None)
            .quality_subtype(None)
            .rare_affixes(RareAffixSegment {
                names: names.map(Some),
                affixes,
            })
            .properties(properties)
            .properties_complete(true))
    }
}
