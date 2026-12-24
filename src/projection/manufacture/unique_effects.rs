//! Unique item property bounds, effect projection and restoration.

use super::{insert_property_by_key, is_trigger_modifier, uses_v3_affix_effects};
use crate::data::affix_construction::AffixCreationModifier;
use crate::data::affix_creation_policy as policy;
use crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES;
use crate::domain::item::builder::{AffixDamageGroup, AffixGenerationError, AffixRoll};
use crate::domain::item::{Item, ItemBuilder, ItemQuality};
use crate::item::HuffmanTree;
use crate::localization::get_loc;
use crate::projection::{
    ActionRejection, ItemUniqueEffectView, RejectionCode, UniqueCatalogEntryView,
    insert_property_before_terminator, shop_make_property, stat_label_ko,
};

/// Keeps unrelated roles on the existing path and withholds unmatched typed keys.
fn registered_unique_skill_range(
    sources: &[AffixCreationModifier],
    stat_id: u32,
    param: u32,
) -> Option<Option<(i32, i32)>> {
    let mut owns_stat = false;
    let mut bounds = None;
    for modifier in sources {
        if let Some(role) = policy::SELECTED_KEY_SKILL_PROPERTIES
            .iter()
            .find(|role| role.code == modifier.code)
        {
            if role.stat_id != stat_id {
                continue;
            }
            owns_stat = true;
            let Ok(key) = i32::try_from(param) else {
                return Some(None);
            };
            let selected = match ItemBuilder::selected_registered_skill_bonus_property(
                modifier,
                &AffixRoll::Values(vec![(modifier.slot, key)]),
            ) {
                Ok(Some(property)) if (property.stat_id, property.param) == (stat_id, param) => {
                    property
                }
                _ => return Some(None),
            };
            if bounds.is_some() {
                return Some(None);
            }
            bounds = Some((selected.value, selected.value));
            continue;
        }
        let select = |roll: &AffixRoll| {
            if is_trigger_modifier(modifier) {
                ItemBuilder::selected_trigger_property(modifier, roll)
            } else {
                ItemBuilder::selected_registered_skill_bonus_property(modifier, roll)
            }
        };
        let minimum = match select(&AffixRoll::Minimum) {
            Ok(Some(property)) if property.stat_id == stat_id => property,
            Ok(_) => continue,
            Err(_) => return Some(None),
        };
        owns_stat = true;
        if minimum.param != param {
            continue;
        }
        if bounds.is_some() {
            return Some(None);
        }
        let maximum = match select(&AffixRoll::Maximum) {
            Ok(Some(property))
                if (property.stat_id, property.param) == (stat_id, param)
                    && property.value >= minimum.value =>
            {
                property
            }
            _ => return Some(None),
        };
        bounds = Some((minimum.value, maximum.value));
    }
    owns_stat.then_some(bounds)
}

/// Distinguishes grouped source operands from the bounds of each emitted saved key.
fn grouped_damage_source_range(
    sources: &[AffixCreationModifier],
    stat_id: u32,
    param: u32,
) -> Option<Option<(i32, i32)>> {
    let mut owners = sources.iter().enumerate().filter(|(_, source)| {
        AffixDamageGroup::for_template_code(source.code)
            .is_some_and(|group| group.contains(stat_id))
    });
    let (index, source) = owners.next()?;
    if owners.next().is_some()
        || sources.iter().enumerate().any(|(other_index, other)| {
            other_index != index && other.stats.iter().any(|stat| stat.stat_id == stat_id)
        })
    {
        return Some(None);
    }
    let bounds = || {
        let endpoint = |roll| {
            ItemBuilder::template_damage_group_properties(source, roll)
                .ok()?
                .into_iter()
                .find(|property| (property.stat_id, property.param) == (stat_id, param))
                .map(|property| property.value)
        };
        let minimum = endpoint(&AffixRoll::Minimum)?;
        let maximum = endpoint(&AffixRoll::Maximum)?;
        (minimum <= maximum).then_some((minimum, maximum))
    };
    Some(bounds())
}

pub(super) fn unique_property_affix_info(
    item: &Item,
    stat_id: u32,
    param: u32,
) -> Option<(String, i32, i32)> {
    let uid = u32::from(item.unique_id?);
    let entry = crate::data::unique_items::UNIQUE_ITEMS
        .iter()
        .find(|u| u.id == uid)?;
    let (minimum, maximum) = if uses_v3_affix_effects(item) {
        ItemBuilder::unique_effect_plan(item, None)
            .ok()?
            .property_edit_bounds(stat_id, param)?
    } else if let Some(bounds) = UNIQUE_CREATION_TEMPLATES
        .iter()
        .find(|template| template.id == uid)
        .and_then(|template| {
            grouped_damage_source_range(template.primary, stat_id, param)
                .or_else(|| registered_unique_skill_range(template.primary, stat_id, param))
        })
    {
        // A claimed stat with no exact bounds must not fall through to scalar ranges.
        bounds?
    } else {
        let mut minimum = 0i32;
        let mut maximum = 0i32;
        let mut matched = false;
        for row in entry.stats {
            if row.stat_id != stat_id {
                continue;
            }
            let Some((key, low, high)) = normalized_unique_stat_range(row) else {
                continue;
            };
            if key == 0 || key == param {
                matched = true;
                minimum = minimum.saturating_add(low);
                maximum = maximum.saturating_add(high);
            }
        }
        matched.then_some((minimum, maximum))?
    };
    let name = get_loc(entry.index, "en");
    Some((format!("Unique #{uid} {name}"), minimum, maximum))
}

#[cfg(test)]
#[d2r_macros::settled_contract_test]
fn legacy_unique_bounds_respect_claimed_keys_before_scalar_ranges() {
    let mut item = ItemBuilder::new().quality(ItemQuality::Unique).build();
    item.unique_id = Some(301);
    assert!(!uses_v3_affix_effects(&item));
    let bounds = |stat, key| super::resolve_property_affix_info(&item, stat, key).map(|(_, a, b)| (a, b));
    assert_eq!(bounds(52, 0), Some((250, 250)));
    assert_eq!(bounds(52, 1), None);
    assert_eq!(bounds(0, 0), Some((5, 10)));
    assert_eq!(bounds(151, 119), Some((10, 13)));
}

pub fn resolve_unique_template_version(item: &Item) -> String {
    if item.header.save_is_alpha {
        "alpha-v105".to_string()
    } else {
        "d2r-v105".to_string()
    }
}

fn build_v3_unique_effects(item: &Item) -> Vec<ItemUniqueEffectView> {
    let Ok(plan) = ItemBuilder::unique_effect_plan(item, None) else {
        return Vec::new();
    };
    let version = resolve_unique_template_version(item);
    plan.properties
        .into_iter()
        .map(|effect| {
            let property = effect.property;
            ItemUniqueEffectView {
                stat_id: property.stat_id as i32,
                param: property.param as i32,
                name: property.name.clone(),
                label_ko: stat_label_ko(property.stat_id),
                min_value: property.value,
                max_value: effect.maximum,
                active_value: effect.active_value,
                template_version: version.clone(),
            }
        })
        .collect()
}

fn restore_v3_unique_effect(
    item: &mut Item,
    target_stat_id: Option<i32>,
    target_param: Option<i32>,
) -> Result<(), ActionRejection> {
    let unknown = || {
        ActionRejection::new(
            RejectionCode::RejectionInvalidPlacement,
            "unknown_unique_effect",
            "The requested saved key has no factory effect.",
        )
        .with_target("unique_effects")
    };
    let stat_id = target_stat_id
        .map(u32::try_from)
        .transpose()
        .map_err(|_| unknown())?;
    let param = if stat_id.is_some() {
        target_param
            .map(u32::try_from)
            .transpose()
            .map_err(|_| unknown())?
    } else {
        None
    };
    let requested = stat_id.zip(param);
    let domain_rejection = |error: AffixGenerationError| {
        ActionRejection::new(
            RejectionCode::RejectionInvalidPlacement,
            error.code,
            error.detail,
        )
        .with_target("unique_effects")
    };
    let plan = ItemBuilder::unique_effect_plan(item, requested).map_err(domain_rejection)?;
    let effects = plan
        .properties_for_restore(stat_id, param)
        .map_err(domain_rejection)?;
    let mut candidate = item.clone();
    let mut changed = false;
    for effect in effects {
        if effect.active_value.is_some() {
            continue;
        }
        for properties in [&mut candidate.properties, &mut candidate.stats.properties] {
            insert_property_by_key(properties, effect.property.clone());
        }
        changed = true;
    }
    if !changed {
        return Ok(());
    }
    commit_restored_unique_effects(item, candidate)
}

fn normalized_unique_stat_range(
    sr: &crate::data::item_specs::ItemStatRange,
) -> Option<(u32, i32, i32)> {
    let sc = crate::data::stat_costs::STAT_COSTS
        .iter()
        .find(|s| s.id == sr.stat_id)?;
    let raw_min = sr.min.min(sr.max);
    let raw_max = sr.min.max(sr.max);
    if sc.save_param_bits == 0 && raw_min == 0 && raw_max == 0 && sr.param > 0 {
        let v = sr.param as i32;
        Some((0, v, v))
    } else {
        let eff_param = if sc.save_param_bits == 0 { 0 } else { sr.param };
        Some((eff_param, raw_min, raw_max))
    }
}

pub fn build_item_unique_effects(item: &Item) -> Vec<ItemUniqueEffectView> {
    if item.is_compact
        || item.header.is_compact
        || item.header.quality != Some(ItemQuality::Unique)
    {
        return Vec::new();
    }
    if uses_v3_affix_effects(item) {
        return build_v3_unique_effects(item);
    }
    let Some(uid) = item.unique_id else {
        return Vec::new();
    };
    let Some(u_entry) = crate::data::unique_items::UNIQUE_ITEMS
        .iter()
        .find(|u| u.id == u32::from(uid))
    else {
        return Vec::new();
    };
    let version = resolve_unique_template_version(item);
    let mut out = Vec::new();
    for sr in u_entry.stats {
        let Some(sc) = crate::data::stat_costs::STAT_COSTS
            .iter()
            .find(|s| s.id == sr.stat_id)
        else {
            continue;
        };
        if sc.save_bits == 0 {
            continue;
        }
        let Some((eff_param, min_val, max_val)) = normalized_unique_stat_range(sr) else {
            continue;
        };
        let active_value = item
            .stats
            .properties
            .iter()
            .find(|p| p.stat_id == sr.stat_id && (eff_param == 0 || p.param == eff_param))
            .map(|p| p.value);
        out.push(ItemUniqueEffectView {
            stat_id: sr.stat_id as i32,
            param: eff_param as i32,
            name: sc.name.to_string(),
            label_ko: stat_label_ko(sr.stat_id),
            min_value: min_val,
            max_value: max_val,
            active_value,
            template_version: version.clone(),
        });
    }
    out
}

pub fn restore_unique_effect(
    item: &mut Item,
    target_stat_id: Option<i32>,
    target_param: Option<i32>,
    item_index: i32,
) -> Result<(), ActionRejection> {
    if item.is_compact
        || item.header.is_compact
        || item.header.quality != Some(ItemQuality::Unique)
    {
        return Err(ActionRejection::new(
            RejectionCode::RejectionInvalidPlacement,
            "unique_restore_unsupported",
            format!("Item #{item_index} is not an editable Unique item."),
        )
        .with_target("unique_effects"));
    }
    if uses_v3_affix_effects(item) {
        return restore_v3_unique_effect(item, target_stat_id, target_param);
    }
    let Some(uid) = item.unique_id else {
        return Err(ActionRejection::new(
            RejectionCode::RejectionInvalidPlacement,
            "unique_restore_missing_id",
            format!("Item #{item_index} has no unique_id."),
        )
        .with_target("unique_effects"));
    };
    let Some(u_entry) = crate::data::unique_items::UNIQUE_ITEMS
        .iter()
        .find(|u| u.id == u32::from(uid))
    else {
        return Err(ActionRejection::new(
            RejectionCode::RejectionInvalidPlacement,
            "unknown_unique_template",
            format!("Unique ID {uid} not found in UNIQUE_ITEMS."),
        )
        .with_target("unique_effects"));
    };

    let mut candidate = item.clone();
    let mut matched_target = false;
    let mut restored_any = false;
    for sr in u_entry.stats {
        let Some((eff_param, min_val, _)) = normalized_unique_stat_range(sr) else {
            continue;
        };
        if let Some(sid) = target_stat_id {
            if sr.stat_id as i32 != sid {
                continue;
            }
            if let Some(tp) = target_param
                && eff_param as i32 != tp
            {
                continue;
            }
            matched_target = true;
        }
        let exists = candidate
            .stats
            .properties
            .iter()
            .any(|p| p.stat_id == sr.stat_id && (eff_param == 0 || p.param == eff_param));
        if exists {
            continue;
        }
        if let Some(prop) = shop_make_property(sr.stat_id, min_val, eff_param) {
            insert_property_before_terminator(&mut candidate.properties, prop.clone());
            insert_property_before_terminator(&mut candidate.stats.properties, prop);
            restored_any = true;
        }
    }

    if let Some(sid) = target_stat_id
        && !matched_target
    {
        return Err(ActionRejection::new(
            RejectionCode::RejectionInvalidPlacement,
            "unknown_unique_effect",
            format!("Stat {sid} is not part of Unique #{uid}."),
        )
        .with_target("unique_effects"));
    }

    if !restored_any {
        return Ok(());
    }
    commit_restored_unique_effects(item, candidate)
}

fn commit_restored_unique_effects(
    item: &mut Item,
    mut candidate: Item,
) -> Result<(), ActionRejection> {
    candidate.bits.clear();
    if let Some(aux) = candidate.body.d2r_v3_auxiliary.as_mut() {
        aux.alignment_padding = None;
    }
    if !candidate.header.save_is_alpha {
        let huffman = HuffmanTree::new();
        candidate.to_bits_d2r_v3(&huffman).map_err(|e| {
            ActionRejection::new(
                RejectionCode::RejectionOpaqueBitstreamViolation,
                "v3_unique_restore_serialize_rejected",
                format!("Restoring unique effect rejected by V3 serializer: {e}"),
            )
            .with_target("unique_effects")
        })?;
    }
    *item = candidate;
    Ok(())
}

pub fn build_unique_catalog() -> Vec<UniqueCatalogEntryView> {
    let mut entries = Vec::new();
    for tmpl in UNIQUE_CREATION_TEMPLATES {
        if !tmpl.spawnable
            || crate::data::unique_construction::UNIQUE_CREATION_REJECTIONS
                .iter()
                .any(|(id, _)| *id == tmpl.id)
        {
            continue;
        }
        let Some(u) = crate::data::unique_items::UNIQUE_ITEMS
            .iter()
            .find(|u| u.id == tmpl.id)
        else {
            continue;
        };
        entries.push(UniqueCatalogEntryView {
            id: tmpl.id as i32,
            base_code: tmpl.code.trim().to_string(),
            name_en: crate::localization::get_loc(u.index, "en").to_string(),
            name_ko: crate::localization::get_loc(u.index, "ko").to_string(),
            qlvl: u.qlvl as i32,
            level_req: u.level_req as i32,
            version: "d2r-v105".to_string(),
        });
    }
    entries.sort_by(|a, b| a.name_en.cmp(&b.name_en).then_with(|| a.id.cmp(&b.id)));
    entries
}

#[cfg(test)]
mod unique_damage_range_ownership_tests {
    use super::*;
    use d2r_macros::invariant_test;

    #[invariant_test]
    fn grouped_ranges_match_exact_saved_keys_and_ignore_unrelated_roles() {
        let template = UNIQUE_CREATION_TEMPLATES
            .iter()
            .find(|t| t.id == 301)
            .unwrap();
        for (id, value) in [(52, 250), (53, 500), (54, 250), (55, 500), (56, 250)] {
            assert_eq!(
                grouped_damage_source_range(template.primary, id, 0),
                Some(Some((value, value)))
            );
            assert_eq!(
                grouped_damage_source_range(template.primary, id, 1),
                Some(None)
            );
        }
        for id in [17, 18] {
            assert_eq!(
                grouped_damage_source_range(template.primary, id, 0),
                Some(Some((230, 270)))
            );
            assert_eq!(
                grouped_damage_source_range(template.primary, id, 1),
                Some(None)
            );
        }
        assert_eq!(
            grouped_damage_source_range(template.primary, 151, 119),
            None
        );
        let magic = template
            .primary
            .iter()
            .find(|s| s.code == policy::AUTOMAGIC_MAGIC_DAMAGE.0)
            .unwrap();
        let malformed = AffixCreationModifier {
            source_min: None,
            ..*magic
        };
        assert_eq!(grouped_damage_source_range(&[malformed], 151, 119), None);
    }

    #[invariant_test]
    fn ambiguous_or_malformed_damage_owners_withhold_bounds() {
        let template = UNIQUE_CREATION_TEMPLATES
            .iter()
            .find(|t| t.id == 301)
            .unwrap();
        let magic = template
            .primary
            .iter()
            .find(|s| s.code == policy::AUTOMAGIC_MAGIC_DAMAGE.0)
            .unwrap();
        let copy = || AffixCreationModifier { ..*magic };
        assert_eq!(
            grouped_damage_source_range(&[copy(), copy()], 52, 0),
            Some(None)
        );
        let scalar = AffixCreationModifier {
            code: "scalar-control",
            ..*magic
        };
        assert_eq!(
            grouped_damage_source_range(&[copy(), scalar], 52, 0),
            Some(None)
        );
        let malformed = AffixCreationModifier {
            source_min: Some(249),
            ..*magic
        };
        assert_eq!(grouped_damage_source_range(&[malformed], 52, 0), Some(None));
        let unknown = AffixCreationModifier {
            code: "unrelated-control",
            stats: &[],
            ..*magic
        };
        assert_eq!(
            grouped_damage_source_range(&[copy(), unknown], 52, 0),
            Some(Some((250, 250)))
        );
        let cold = template
            .primary
            .iter()
            .find(|s| s.code == policy::COLD_DAMAGE_PROPERTY_CODE)
            .unwrap();
        let missing = AffixCreationModifier {
            source_param: crate::data::affix_construction::AffixParameter::Missing,
            resolved_parameter: None,
            ..*cold
        };
        assert_eq!(grouped_damage_source_range(&[missing], 56, 0), Some(None));
    }
}
