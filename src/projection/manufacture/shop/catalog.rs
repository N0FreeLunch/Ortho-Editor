//! Static shop entries, catalog ID resolution and display order.

use std::collections::HashSet;

use super::super::{deterministic_affix_pair, spawn_rejection};
use super::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy, crafted_default_code,
    manufacture_v3_item, shop_item_display, shop_spec,
};
use crate::data::affix_creation_policy as policy;
use crate::data::crafted_construction::CRAFTED_CREATION_TEMPLATES;
use crate::data::runeword_construction::RUNEWORD_CREATION_TEMPLATES;
use crate::domain::item::{Item, type_hierarchy};
use crate::localization::get_loc;
use crate::projection::{
    ActionRejection, ItemQualityKind, ShopCatalogItemView, projection_image_catalogs,
    shop_is_compact_code,
};

fn runeword_default_code(
    rw: &crate::data::runeword_construction::RunewordCreationTemplate,
) -> &'static str {
    if rw.id == 170 {
        return "7cr";
    }
    if rw.allowed_types.contains(&"tors") {
        "xrs"
    } else if rw.allowed_types.contains(&"helm") {
        "msk"
    } else if rw.allowed_types.contains(&"shld") {
        "uit"
    } else {
        "7cr"
    }
}

fn catalog_spec(
    code: &str,
    kind: ManufactureKind,
    roll: ManufactureRollPolicy,
) -> ManufactureItemSpec {
    shop_spec(code, kind, roll, 85, Vec::new())
}

/// Parses a shop catalog ID and builds its source-free V3 `Item`.
pub fn build_v3_shop_item_by_id(catalog_id: &str) -> Result<Item, ActionRejection> {
    if let Some(code) = catalog_id.strip_prefix("base:") {
        return manufacture_v3_item(
            &catalog_spec(
                code,
                ManufactureKind::ManufactureNormal,
                ManufactureRollPolicy::RollMaximum,
            ),
            0x1234_5678,
        );
    }

    if let Some(code) = catalog_id.strip_prefix("eth:") {
        return manufacture_v3_item(
            &ManufactureItemSpec {
                ethereal: true,
                ..catalog_spec(
                    code,
                    ManufactureKind::ManufactureEthereal,
                    ManufactureRollPolicy::RollMaximum,
                )
            },
            0x1234_5679,
        );
    }

    if let Some(rest) = catalog_id.strip_prefix("sup:") {
        let mut parts = rest.splitn(2, ':');
        let code = parts.next().unwrap_or("");
        let subtype: i32 = parts.next().and_then(|s| s.parse().ok()).ok_or_else(|| {
            spawn_rejection(
                "shop_item_not_found",
                format!("Invalid Superior shop catalog ID '{catalog_id}'."),
                catalog_id,
            )
        })?;
        return manufacture_v3_item(
            &catalog_spec(
                code,
                ManufactureKind::ManufactureSuperior { subtype },
                ManufactureRollPolicy::RollMaximum,
            ),
            0x1234_567A,
        );
    }

    if let Some(rest) = catalog_id.strip_prefix("low:") {
        let mut parts = rest.splitn(2, ':');
        let code = parts.next().unwrap_or("");
        let subtype: i32 = parts.next().and_then(|s| s.parse().ok()).ok_or_else(|| {
            spawn_rejection(
                "shop_item_not_found",
                format!("Invalid Low Quality shop catalog ID '{catalog_id}'."),
                catalog_id,
            )
        })?;
        return manufacture_v3_item(
            &catalog_spec(
                code,
                ManufactureKind::ManufactureLowQuality { subtype },
                ManufactureRollPolicy::RollMinimum,
            ),
            0x1234_567B,
        );
    }

    if let Some(code) = catalog_id.strip_prefix("magic:") {
        let (prefixes, suffixes) = deterministic_affix_pair(code, false);
        let prefix_id = prefixes.first().copied();
        let suffix_id = suffixes.first().copied();
        if prefix_id.is_none() && suffix_id.is_none() {
            return Err(spawn_rejection(
                "no_eligible_magic_affix",
                format!("No source-free Magic affixes found for '{code}'."),
                catalog_id,
            ));
        }
        return manufacture_v3_item(
            &catalog_spec(
                code,
                ManufactureKind::ManufactureMagic {
                    prefix_id,
                    suffix_id,
                },
                ManufactureRollPolicy::RollMaximum,
            ),
            0x1234_567C,
        );
    }

    if let Some(code) = catalog_id.strip_prefix("rare:") {
        let (prefix_ids, suffix_ids) = deterministic_affix_pair(code, true);
        if prefix_ids.is_empty() && suffix_ids.is_empty() {
            return Err(spawn_rejection(
                "no_eligible_rare_affix",
                format!("No source-free Rare affixes found for '{code}'."),
                catalog_id,
            ));
        }
        return manufacture_v3_item(
            &catalog_spec(
                code,
                ManufactureKind::ManufactureRare {
                    prefix_ids,
                    suffix_ids,
                },
                ManufactureRollPolicy::RollMaximum,
            ),
            0x1234_567D,
        );
    }

    if let Some(rest) = catalog_id.strip_prefix("craft:") {
        let mut parts = rest.splitn(2, ':');
        let recipe_id: i32 = parts.next().and_then(|s| s.parse().ok()).ok_or_else(|| {
            spawn_rejection(
                "shop_item_not_found",
                format!("Invalid Crafted shop catalog ID '{catalog_id}'."),
                catalog_id,
            )
        })?;
        let recipe = CRAFTED_CREATION_TEMPLATES
            .iter()
            .find(|r| r.id == recipe_id as u32)
            .ok_or_else(|| {
                spawn_rejection(
                    "unknown_crafted_recipe",
                    format!("Crafted recipe {recipe_id} not found."),
                    catalog_id,
                )
            })?;
        let code = parts
            .next()
            .filter(|c| !c.is_empty())
            .unwrap_or_else(|| crafted_default_code(recipe));
        let (mut prefix_ids, mut suffix_ids) = deterministic_affix_pair(code, true);
        if prefix_ids.len() + suffix_ids.len() == 0 {
            return Err(spawn_rejection(
                "no_eligible_crafted_affix",
                format!("No rare-eligible affixes available for Crafted base '{code}'."),
                catalog_id,
            ));
        }
        if prefix_ids.len() + suffix_ids.len() > 4 {
            prefix_ids.truncate(2);
            suffix_ids.truncate(2);
        }
        return manufacture_v3_item(
            &catalog_spec(
                code,
                ManufactureKind::ManufactureCrafted {
                    recipe_id,
                    prefix_ids,
                    suffix_ids,
                },
                ManufactureRollPolicy::RollMaximum,
            ),
            0x1234_567E,
        );
    }

    if let Some(id_str) = catalog_id.strip_prefix("set:") {
        let set_item_id: i32 = id_str.parse().map_err(|_| {
            spawn_rejection(
                "shop_item_not_found",
                format!("Invalid Set catalog ID '{catalog_id}'."),
                catalog_id,
            )
        })?;
        return manufacture_v3_item(
            &ManufactureItemSpec {
                item_level: Some(45),
                ..catalog_spec(
                    "",
                    ManufactureKind::ManufactureSet { set_item_id },
                    ManufactureRollPolicy::RollMinimum,
                )
            },
            0x1234_567F,
        );
    }

    if let Some(id_str) = catalog_id.strip_prefix("uniq:") {
        let unique_id: i32 = id_str.parse().map_err(|_| {
            spawn_rejection(
                "shop_item_not_found",
                format!("Invalid Unique catalog ID '{catalog_id}'."),
                catalog_id,
            )
        })?;
        return manufacture_v3_item(
            &catalog_spec(
                "",
                ManufactureKind::ManufactureUnique { unique_id },
                ManufactureRollPolicy::RollMinimum,
            ),
            0x1234_5680,
        );
    }

    if let Some(rest) = catalog_id.strip_prefix("rw:") {
        let mut parts = rest.splitn(2, ':');
        let runeword_id: i32 = parts.next().and_then(|s| s.parse().ok()).ok_or_else(|| {
            spawn_rejection(
                "shop_item_not_found",
                format!("Invalid Runeword catalog ID '{catalog_id}'."),
                catalog_id,
            )
        })?;
        let rw = RUNEWORD_CREATION_TEMPLATES
            .iter()
            .find(|r| r.id == runeword_id as u32)
            .ok_or_else(|| {
                spawn_rejection(
                    "unknown_runeword_template",
                    format!("Runeword source ID {runeword_id} not found."),
                    catalog_id,
                )
            })?;
        let code = parts
            .next()
            .filter(|c| !c.is_empty())
            .unwrap_or_else(|| runeword_default_code(rw));
        return manufacture_v3_item(
            &catalog_spec(
                code,
                ManufactureKind::ManufactureRuneword { runeword_id },
                ManufactureRollPolicy::RollMaximum,
            ),
            0x1234_5681,
        );
    }

    Err(spawn_rejection(
        "shop_item_not_found",
        format!("Shop catalog item '{catalog_id}' was not found."),
        catalog_id,
    ))
}

fn v3_shop_base_entries() -> &'static [(&'static str, ItemQualityKind, &'static str)] {
    &[
        // Normal: Runes, Gems, Consumables, Gear & nodurability Phase Blade
        ("base:r33", ItemQualityKind::QualityNormal, "r33"),
        ("base:r31", ItemQualityKind::QualityNormal, "r31"),
        ("base:r30", ItemQualityKind::QualityNormal, "r30"),
        ("base:r29", ItemQualityKind::QualityNormal, "r29"),
        ("base:r28", ItemQualityKind::QualityNormal, "r28"),
        ("base:r27", ItemQualityKind::QualityNormal, "r27"),
        ("base:r26", ItemQualityKind::QualityNormal, "r26"),
        ("base:r24", ItemQualityKind::QualityNormal, "r24"),
        ("base:r15", ItemQualityKind::QualityNormal, "r15"),
        ("base:r13", ItemQualityKind::QualityNormal, "r13"),
        ("base:r08", ItemQualityKind::QualityNormal, "r08"),
        ("base:hp5", ItemQualityKind::QualityNormal, "hp5"),
        ("base:mp5", ItemQualityKind::QualityNormal, "mp5"),
        ("base:rvl", ItemQualityKind::QualityNormal, "rvl"),
        ("base:tsc", ItemQualityKind::QualityNormal, "tsc"),
        ("base:isc", ItemQualityKind::QualityNormal, "isc"),
        ("base:gpv", ItemQualityKind::QualityNormal, "gpv"),
        ("base:gpw", ItemQualityKind::QualityNormal, "gpw"),
        ("base:cap", ItemQualityKind::QualityNormal, "cap"),
        ("base:xrs", ItemQualityKind::QualityNormal, "xrs"),
        ("base:xtp", ItemQualityKind::QualityNormal, "xtp"),
        ("base:uap", ItemQualityKind::QualityNormal, "uap"),
        ("base:ci3", ItemQualityKind::QualityNormal, "ci3"),
        ("base:ktr", ItemQualityKind::QualityNormal, "ktr"),
        ("base:7cr", ItemQualityKind::QualityNormal, "7cr"),
        // Ethereal bases
        ("eth:xrs", ItemQualityKind::QualityNormal, "xrs"),
        ("eth:uap", ItemQualityKind::QualityNormal, "uap"),
        ("eth:ktr", ItemQualityKind::QualityNormal, "ktr"),
        ("eth:7sm", ItemQualityKind::QualityNormal, "7sm"),
        ("eth:jav", ItemQualityKind::QualityNormal, "jav"),
        // Low Quality
        ("low:cap:0", ItemQualityKind::QualityLow, "cap"),
        ("low:xrs:1", ItemQualityKind::QualityLow, "xrs"),
        ("low:ktr:2", ItemQualityKind::QualityLow, "ktr"),
        // Superior
        ("sup:xrs:2", ItemQualityKind::QualitySuperior, "xrs"),
        ("sup:uap:2", ItemQualityKind::QualitySuperior, "uap"),
        ("sup:ktr:1", ItemQualityKind::QualitySuperior, "ktr"),
        ("sup:7cr:1", ItemQualityKind::QualitySuperior, "7cr"),
        // Magic
        ("magic:cm1", ItemQualityKind::QualityMagic, "cm1"),
        ("magic:cm3", ItemQualityKind::QualityMagic, "cm3"),
        ("magic:rin", ItemQualityKind::QualityMagic, "rin"),
        ("magic:amu", ItemQualityKind::QualityMagic, "amu"),
        ("magic:ci3", ItemQualityKind::QualityMagic, "ci3"),
        ("magic:jew", ItemQualityKind::QualityMagic, "jew"),
        ("magic:cap", ItemQualityKind::QualityMagic, "cap"),
        // Rare
        ("rare:rin", ItemQualityKind::QualityRare, "rin"),
        ("rare:amu", ItemQualityKind::QualityRare, "amu"),
        ("rare:ci3", ItemQualityKind::QualityRare, "ci3"),
        ("rare:cap", ItemQualityKind::QualityRare, "cap"),
        ("rare:ulb", ItemQualityKind::QualityRare, "ulb"),
        ("rare:tbt", ItemQualityKind::QualityRare, "tbt"),
    ]
}

const WITNESSED_UNIQUE_IDS: &[u32] = &[
    16,  // Rusthandle
    58,  // The Iron Jang Bong
    66,  // Blastbark
    69,  // Hellcast
    87,  // Iceblink
    129, // Coldkill
    190, // Kuko Shakaku
    259, // Lightsabre
    290, // Djinn Slayer
    384, // Nord's Tenderizer
];

fn try_push_shop_entry(
    out: &mut Vec<ShopCatalogItemView>,
    seen_catalog_ids: &mut HashSet<String>,
    catalog_id: String,
    override_names: Option<(String, String)>,
    summary: String,
) {
    if !seen_catalog_ids.insert(catalog_id.clone()) {
        return;
    }
    let Ok(item) = build_v3_shop_item_by_id(&catalog_id) else {
        return;
    };
    let Some(display) = shop_item_display(&item, 85) else {
        return;
    };
    let (name_en, name_ko) = override_names.unwrap_or((display.name_en, display.name_ko));
    out.push(ShopCatalogItemView {
        catalog_id,
        code: display.code,
        name_en,
        name_ko,
        quality: display.quality,
        category: display.category,
        width: display.width,
        height: display.height,
        image_url: display.image_url,
        summary,
        properties: display.properties,
        properties_ko: display.properties_ko,
    });
}

/// Builds and caches the source-free Shop catalog filtered by real `ItemBuilder` + `to_bits_d2r_v3` verification.
pub fn build_verified_shop_catalog() -> Vec<ShopCatalogItemView> {
    let _ = projection_image_catalogs();
    let mut out = Vec::new();
    let mut seen_catalog_ids = HashSet::new();

    for &(cid, qk, code) in v3_shop_base_entries() {
        let base_en = get_loc(code, "en").to_string();
        let base_ko = get_loc(code, "ko").to_string();
        let names = if cid.starts_with("eth:") {
            Some((format!("Ethereal {base_en}"), format!("무형 {base_ko}")))
        } else {
            None
        };
        let summary = if cid.starts_with("eth:") {
            format!("Ethereal · {code}")
        } else {
            format!("{} · {code}", qk.as_label())
        };
        try_push_shop_entry(&mut out, &mut seen_catalog_ids, cid.to_string(), names, summary);
    }

    // Full canonical base item table (d2r-data BASE_ITEM_SPECS) aligned in identical order for Low / Normal / Superior
    for spec in crate::data::item_specs::BASE_ITEM_SPECS {
        let code = spec.code.trim();
        if code.is_empty() {
            continue;
        }
        let types = type_hierarchy::get_all_item_types(code);
        if types.iter().any(|t| *t == "ques") {
            continue;
        }
        let is_equip = types.iter().any(|t| *t == "weap" || *t == "armo");
        if !is_equip {
            if shop_is_compact_code(code) {
                try_push_shop_entry(
                    &mut out,
                    &mut seen_catalog_ids,
                    format!("base:{code}"),
                    None,
                    format!("Normal · {code}"),
                );
            } else if types
                .iter()
                .any(|t| matches!(*t, "ring" | "amul" | "char" | "jewl"))
            {
                try_push_shop_entry(
                    &mut out,
                    &mut seen_catalog_ids,
                    format!("base:{code}"),
                    None,
                    format!("Other Base · {code}"),
                );
            }
            continue;
        }
        try_push_shop_entry(
            &mut out,
            &mut seen_catalog_ids,
            format!("base:{code}"),
            None,
            format!("Normal · {code}"),
        );
        try_push_shop_entry(
            &mut out,
            &mut seen_catalog_ids,
            format!("sup:{code}:0"),
            None,
            format!("Superior · {code}"),
        );
        try_push_shop_entry(
            &mut out,
            &mut seen_catalog_ids,
            format!("low:{code}:0"),
            None,
            format!("Low Quality · {code}"),
        );
    }

    // Crafted recipes (all verified V3 CubeMain templates)
    for recipe in CRAFTED_CREATION_TEMPLATES {
        let code = crafted_default_code(recipe);
        let cid = format!("craft:{}:{code}", recipe.id);
        let base_en = get_loc(code, "en");
        let base_ko = get_loc(code, "ko");
        let names = Some((
            format!("Crafted #{} {base_en}", recipe.id),
            format!("크래프트 #{} {base_ko}", recipe.id),
        ));
        let summary = format!("Crafted Recipe #{} · {code}", recipe.id);
        try_push_shop_entry(&mut out, &mut seen_catalog_ids, cid, names, summary);
    }

    // Prioritize Arctic Mitts, then admit all verified sets in source order.
    let sets = crate::data::set_items::SET_ITEMS;
    let arctic_mitts = sets.iter().find(|s| s.id == 57);
    for s in arctic_mitts.into_iter().chain(sets) {
        try_push_shop_entry(
            &mut out,
            &mut seen_catalog_ids,
            format!("set:{}", s.id),
            None,
            format!("Set · {}", s.set_id),
        );
    }

    // Only admitted entries count toward the limit, including witnessed uniques.
    let uniques = crate::data::unique_items::UNIQUE_ITEMS;
    let witnessed = WITNESSED_UNIQUE_IDS
        .iter()
        .filter_map(|&uid| uniques.iter().find(|u| u.id == uid));
    let unique_start = out.len();
    for u in witnessed.chain(uniques) {
        if out.len() - unique_start >= 36 {
            break;
        }
        try_push_shop_entry(
            &mut out,
            &mut seen_catalog_ids,
            format!("uniq:{}", u.id),
            None,
            format!("Unique · qlvl {}", u.qlvl),
        );
    }

    // Witnessed V3 Runewords (Authority, Treachery, Hustle weapon, Cure)
    for &(source_id, _) in policy::RUNEWORD_SAVED_ID_WITNESSES {
        if let Some(rw) = RUNEWORD_CREATION_TEMPLATES.iter().find(|r| r.id == source_id) {
            let code = runeword_default_code(rw);
            let cid = format!("rw:{}:{code}", source_id);
            let runes_summary = rw.runes.join("-");
            try_push_shop_entry(
                &mut out,
                &mut seen_catalog_ids,
                cid,
                None,
                format!("Runeword · {runes_summary} · {code}"),
            );
        }
    }

    sort_runes_gems_catalog_entries(&mut out);

    out
}

fn runes_gems_sort_key(code: &str) -> (u8, u8, u8, &str) {
    let trimmed = code.trim();
    let template = crate::data::DataRepository::get_item_template(trimmed);
    let item_type = template.and_then(|t| t.item_type);
    if item_type == Some("rune") {
        let rune_num = trimmed
            .strip_prefix('r')
            .and_then(|n| n.parse::<u8>().ok())
            .unwrap_or(u8::MAX);
        return (0, rune_num, 0, trimmed);
    }

    let family_rank = match item_type {
        Some("gema") => 0,
        Some("gems") => 1,
        Some("geme") => 2,
        Some("gemr") => 3,
        Some("gemt") => 4,
        Some("gemd") => 5,
        Some("gemz") => 6,
        _ => 7,
    };
    let grade_rank = match template.and_then(|t| t.item_type2) {
        Some("gem0") => 0,
        Some("gem1") => 1,
        Some("gem2") => 2,
        Some("gem3") => 3,
        Some("gem4") => 4,
        _ => 5,
    };
    (1, family_rank, grade_rank, trimmed)
}

fn sort_runes_gems_catalog_entries(out: &mut [ShopCatalogItemView]) {
    let indices: Vec<usize> = out
        .iter()
        .enumerate()
        .filter_map(|(idx, entry)| (entry.category == "runes_gems").then_some(idx))
        .collect();
    if indices.len() <= 1 {
        return;
    }
    let mut order: Vec<_> = (0..indices.len()).collect();
    order.sort_by_cached_key(|&i| runes_gems_sort_key(&out[indices[i]].code));

    // Each destination points to its source. Follow each cycle once, leaving other categories fixed.
    for start in 0..order.len() {
        let mut current = start;
        while order[current] != start {
            let next = order[current];
            out.swap(indices[current], indices[next]);
            order[current] = current;
            current = next;
        }
        order[current] = current;
    }
}
