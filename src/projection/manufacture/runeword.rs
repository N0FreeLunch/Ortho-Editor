//! Runeword catalog, socket recipe matching and effects on existing hosts.

use super::v3_plain_base;
use crate::data::affix_creation_policy as policy;
use crate::data::generated::layout_policy::D2rV3ItemHeaderFlags;
use crate::data::runeword_construction::{RUNEWORD_CREATION_TEMPLATES, RunewordCreationTemplate};
use crate::domain::item::builder::{AffixRoll, property_terminator};
use crate::domain::item::runeword::creation_host_matches;
use crate::domain::item::{Item, ItemQuality, socket_policy, type_hierarchy};
use crate::domain::stats::ItemProperty;
use crate::projection::{ActionRejection, RejectionCode, RunewordCatalogEntryView, shop_make_property};

fn resolve_runeword_names(source_id: u32) -> (String, String) {
    if let Some(rw) = crate::data::runewords::RUNEWORDS
        .iter()
        .find(|r| r.id == source_id)
    {
        let name_en = crate::domain::item::runeword::runeword_display_name(rw).to_string();
        let name_ko = crate::data::localization::LOCALIZATIONS
            .iter()
            .find(|entry| entry.key == rw.name && entry.en == name_en)
            .map(|entry| entry.ko.to_string())
            .filter(|ko| !ko.is_empty())
            .unwrap_or_else(|| name_en.clone());
        return (name_en, name_ko);
    }
    let fallback = format!("Runeword{}", source_id.saturating_add(1));
    (fallback.clone(), fallback)
}

pub fn build_runeword_catalog() -> Vec<RunewordCatalogEntryView> {
    let mut entries = Vec::new();
    for tmpl in RUNEWORD_CREATION_TEMPLATES {
        if crate::data::runeword_construction::RUNEWORD_CREATION_REJECTIONS
            .iter()
            .any(|(id, _)| *id == tmpl.id)
        {
            continue;
        }
        let (name_en, name_ko) = resolve_runeword_names(tmpl.id);
        entries.push(RunewordCatalogEntryView {
            id: tmpl.id as i32,
            name_en,
            name_ko,
            runes: tmpl.runes.iter().map(|s| (*s).to_string()).collect(),
            allowed_types: tmpl.allowed_types.iter().map(|s| (*s).to_string()).collect(),
            excluded_types: tmpl.excluded_types.iter().map(|s| (*s).to_string()).collect(),
            available_versions: vec!["d2r-v105".to_string()],
        });
    }
    entries.sort_by(|a, b| a.name_en.cmp(&b.name_en).then_with(|| a.id.cmp(&b.id)));
    entries
}

pub(crate) fn match_runeword_recipe_for_item(item: &Item) -> Option<(u32, String, String)> {
    if item.is_compact
        || item.header.is_compact
        || !(item.is_identified || item.header.is_identified)
    {
        return None;
    }
    if !matches!(
        item.header.quality,
        Some(ItemQuality::Normal) | Some(ItemQuality::High)
    ) {
        return None;
    }
    let total = item.sockets.unwrap_or(0) as usize;
    if total == 0 || item.socketed_items.len() != total {
        return None;
    }
    let actual_codes: Vec<&str> = item
        .socketed_items
        .iter()
        .map(|child| child.code.trim())
        .collect();
    if !actual_codes
        .iter()
        .all(|code| type_hierarchy::get_all_item_types(code).contains(&policy::RUNE_ITEM_TYPE))
    {
        return None;
    }
    let host_types = type_hierarchy::get_all_item_types(item.code.trim());
    let matched = RUNEWORD_CREATION_TEMPLATES.iter().find(|tmpl| {
        !crate::data::runeword_construction::RUNEWORD_CREATION_REJECTIONS
            .iter()
            .any(|(id, _)| *id == tmpl.id)
            && tmpl.runes == actual_codes.as_slice()
            && creation_host_matches(tmpl, &host_types)
    })?;
    let (name_en, name_ko) = resolve_runeword_names(matched.id);
    Some((matched.id, name_en, name_ko))
}

fn find_synthetic_runeword_host_code(
    preferred_code: &str,
    tmpl: &RunewordCreationTemplate,
) -> Option<&'static str> {
    let needed = tmpl.runes.len();
    let is_eligible = |code: &str| {
        let types = type_hierarchy::get_all_item_types(code);
        creation_host_matches(tmpl, &types)
            && socket_policy::v3_socket_limit(code, types, 85)
                .is_some_and(|max| usize::from(max) >= needed)
    };
    if is_eligible(preferred_code) {
        if let Some(t) = crate::data::item_codes::ITEM_TEMPLATES
            .iter()
            .find(|t| t.code == preferred_code)
        {
            return Some(t.code);
        }
    }
    crate::data::item_codes::ITEM_TEMPLATES
        .iter()
        .find(|t| (t.is_weapon || (t.is_armor && t.has_durability)) && is_eligible(t.code))
        .map(|t| t.code)
}

fn existing_host_runeword_template(
    source_id: u32,
) -> Result<&'static RunewordCreationTemplate, ActionRejection> {
    if let Some((_, reason)) = crate::data::runeword_construction::RUNEWORD_CREATION_REJECTIONS
        .iter()
        .find(|(id, _)| *id == source_id)
    {
        return Err(ActionRejection::new(
            RejectionCode::RejectionInvalidPlacement,
            "rejected_runeword_template",
            format!("Runeword template {source_id} is rejected: {reason}"),
        )
        .with_target("runeword"));
    }
    RUNEWORD_CREATION_TEMPLATES
        .iter()
        .find(|row| row.id == source_id)
        .ok_or_else(|| {
            ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "unknown_runeword_template",
                format!("Runeword ID {source_id} was not found."),
            )
            .with_target("runeword")
        })
}

fn existing_host_runeword_saved_id(source_id: u32) -> Result<u16, ActionRejection> {
    // Witnessed V3 wire IDs take precedence; unwitnessed recipes use their canonical template ID.
    if let Some(&(_, wire)) = policy::RUNEWORD_SAVED_ID_WITNESSES
        .iter()
        .find(|&&(src, _)| src == source_id)
    {
        return Ok(wire);
    }

    let candidate = u16::try_from(source_id).map_err(|_| {
        ActionRejection::new(
            RejectionCode::RejectionInvalidPlacement,
            "runeword_id_out_of_range",
            format!("Runeword ID {source_id} exceeds 16-bit wire range."),
        )
        .with_target("runeword")
    })?;
    if policy::RUNEWORD_SAVED_ID_WITNESSES
        .iter()
        .any(|&(_, wire)| wire == candidate)
    {
        return Err(ActionRejection::new(
            RejectionCode::RejectionInvalidPlacement,
            "runeword_saved_id_collision",
            format!("Runeword ID {source_id} collides with a witnessed wire ID."),
        )
        .with_target("runeword"));
    }
    Ok(candidate)
}

fn existing_host_runeword_properties(
    preferred_code: &str,
    template: &RunewordCreationTemplate,
    saved_id: u16,
) -> Result<Vec<ItemProperty>, ActionRejection> {
    let source_id = template.id;
    if let Some(code) = find_synthetic_runeword_host_code(preferred_code, template) {
        if let Ok(built) = v3_plain_base(code, 1, 85).generated_runeword_template(
            source_id,
            saved_id,
            &AffixRoll::Minimum,
        ) {
            return Ok(built.build().runeword_attributes);
        }
    }

    // Keep the source stat fallback for recipes without a usable synthetic roll.
    let rw_spec = crate::data::runewords::RUNEWORDS
        .iter()
        .find(|r| r.id == source_id)
        .ok_or_else(|| {
            ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "unknown_runeword_template",
                format!("Runeword specification {source_id} could not be rolled."),
            )
            .with_target("runeword")
        })?;
    let mut list: Vec<ItemProperty> = rw_spec
        .stats
        .iter()
        .filter_map(|sr| {
            let sc = crate::data::stat_costs::STAT_COSTS
                .iter()
                .find(|s| s.id == sr.stat_id)?;
            let raw_val = sr.min.min(sr.max);
            let effective_val = if sc.save_param_bits == 0 && raw_val == 0 && sr.param > 0 {
                sr.param as i32
            } else {
                raw_val
            };
            let effective_param = if sc.save_param_bits == 0 { 0 } else { sr.param };
            shop_make_property(sr.stat_id, effective_val, effective_param)
        })
        .collect();
    list.sort_by_key(|p| p.stat_id);
    list.push(property_terminator());
    Ok(list)
}

pub(crate) fn apply_runeword_effects_to_existing_host(
    item: &mut Item,
    source_id: u32,
) -> Result<(), ActionRejection> {
    let template = existing_host_runeword_template(source_id)?;
    let saved_id = existing_host_runeword_saved_id(source_id)?;
    let props = existing_host_runeword_properties(item.code.trim(), template, saved_id)?;

    item.header.is_runeword = true;
    item.header.flags |= D2rV3ItemHeaderFlags::RUNEWORD;
    item.runeword_id = Some(saved_id);
    item.runeword_level = None;
    item.stats.runeword_attributes = props.clone();
    item.runeword_attributes = props;
    item.bits.clear();
    Ok(())
}

#[cfg(test)]
mod existing_host_runeword_tests {
    use super::*;

    #[d2r_macros::settled_contract_test]
    fn existing_host_wire_ids_preserve_witnesses_and_reject_collisions() {
        let (source, wire) = policy::RUNEWORD_SAVED_ID_WITNESSES[0];
        assert_eq!(existing_host_runeword_saved_id(source).unwrap(), wire);
        assert_eq!(existing_host_runeword_saved_id(7).unwrap(), 7);
        assert_eq!(
            existing_host_runeword_saved_id(u32::from(wire))
                .unwrap_err()
                .raw_code,
            "runeword_saved_id_collision"
        );
        assert_eq!(
            existing_host_runeword_saved_id(65536).unwrap_err().raw_code,
            "runeword_id_out_of_range"
        );
    }
}
