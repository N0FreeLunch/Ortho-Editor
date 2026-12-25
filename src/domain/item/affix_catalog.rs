//! Look up affixes and crafted recipes and check their base requirements.

use crate::data::affix_construction::AffixCreationDefinition;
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

fn matches_affix_types(include: &[&str], exclude: &[&str], item_types: &[&str]) -> bool {
    (include.is_empty() || include.iter().any(|kind| item_types.contains(kind)))
        && !exclude.iter().any(|kind| item_types.contains(kind))
}

pub fn is_affix_eligible_for(affix: &Affix, item_types: &[&str]) -> bool {
    matches_affix_types(affix.include_types, affix.exclude_types, item_types)
}

pub(crate) fn creation_affix_matches_types(
    def: &AffixCreationDefinition,
    item_types: &[&str],
) -> bool {
    matches_affix_types(def.include_types, def.exclude_types, item_types)
}

#[cfg(test)]
#[d2r_macros::settled_contract_test]
fn affix_exclusions_override_matching_or_empty_includes() {
    let types = &["helm", "armo"];
    assert!(matches_affix_types(&[], &[], types));
    assert!(matches_affix_types(&["ring", "armo"], &["weap"], types));
    assert!(!matches_affix_types(&["ring"], &[], types));
    assert!(!matches_affix_types(&[], &["helm"], types));
    assert!(!matches_affix_types(&["armo"], &["weap", "helm"], types));
}
