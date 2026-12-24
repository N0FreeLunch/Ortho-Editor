//! Look up affixes and crafted recipes and check their base requirements.

use crate::data::affixes::{PREFIXES, SUFFIXES};
use crate::data::crafted_construction::{CRAFTED_CREATION_TEMPLATES, CraftedCreationTemplate};
use crate::data::item_specs::Affix;

pub(crate) fn crafted_recipe_accepts(
    recipe: &CraftedCreationTemplate,
    code: &str,
    types: &[&str],
) -> bool {
    match recipe.allowed_type {
        Some(kind) => types.contains(&kind),
        None => recipe.allowed_codes.contains(&code),
    }
}

pub(crate) fn matching_crafted_recipes<'a>(
    code: &'a str,
    types: &'a [&str],
) -> impl Iterator<Item = &'static CraftedCreationTemplate> + 'a {
    CRAFTED_CREATION_TEMPLATES
        .iter()
        .filter(move |recipe| crafted_recipe_accepts(recipe, code, types))
}

pub fn lookup_prefix(id: u16) -> Option<&'static Affix> {
    PREFIXES.iter().find(|a| a.id == id as u32)
}

pub fn lookup_suffix(id: u16) -> Option<&'static Affix> {
    SUFFIXES.iter().find(|a| a.id == id as u32)
}

pub fn is_affix_eligible_for(affix: &Affix, item_types: &[&str]) -> bool {
    // If include_types is empty, it's generally allowed on all types unless excluded
    if !affix.include_types.is_empty() {
        let has_included = affix
            .include_types
            .iter()
            .any(|&inc| item_types.contains(&inc));
        if !has_included {
            return false;
        }
    }

    // If any excluded type is in item_types, it's not eligible
    let has_excluded = affix
        .exclude_types
        .iter()
        .any(|&exc| item_types.contains(&exc));
    if has_excluded {
        return false;
    }

    true
}
