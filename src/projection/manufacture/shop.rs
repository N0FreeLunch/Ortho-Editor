//! Static catalog construction and seeded shop offers.

use std::collections::HashSet;
use std::sync::OnceLock;

use super::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy, ManufactureStaffmodView,
    build_item_affix_slots, can_generate_shop_affix, deterministic_affix_pair,
    is_shop_affix_candidate, manufacture_v3_item, spawn_rejection, v3_plain_base,
};
use crate::data::affix_construction::AFFIX_CREATION_DEFINITIONS;
use crate::data::affix_creation_policy as policy;
use crate::data::automagic_construction::AUTOMAGIC_CREATION_EFFECTS;
use crate::data::crafted_construction::CRAFTED_CREATION_TEMPLATES;
use crate::data::intrinsics::{AUTO_MAGIC_SOURCES, ITEM_INTRINSIC_SOURCES};
use crate::data::runeword_construction::RUNEWORD_CREATION_TEMPLATES;
use crate::data::skills::SKILLS;
use crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES;
use crate::domain::item::affix_catalog::{is_affix_eligible_for, rare_names};
use crate::domain::item::{Item, ItemQuality, type_hierarchy};
use crate::engine::formatter::format_item;
use crate::inventory::get_item_size;
use crate::localization::get_loc;
use crate::projection::{
    ActionRejection, ItemQualityKind, ShopCatalogItemView, ShopRolledOfferView,
    compute_item_affix_level, projection_image_catalogs, resolve_item_image_url,
    shop_category_for_code, shop_is_compact_code,
};

fn crafted_default_code(recipe: &crate::data::crafted_construction::CraftedCreationTemplate) -> &'static str {
    if let Some(&first) = recipe.allowed_codes.first() {
        return first;
    }
    match recipe.allowed_type {
        Some("amul") => "amu",
        Some("ring") => "rin",
        Some("blun") => "mac",
        Some("axe") => "hax",
        Some("rod") => "wnd",
        Some("spea") => "spr",
        _ => "cap",
    }
}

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

fn shop_spec(
    code: &str,
    kind: ManufactureKind,
    roll: ManufactureRollPolicy,
    ilvl: i32,
    staffmods: Vec<ManufactureStaffmodView>,
) -> ManufactureItemSpec {
    ManufactureItemSpec {
        code: code.to_string(),
        kind,
        roll,
        item_level: Some(ilvl),
        quantity: None,
        ethereal: false,
        sockets: None,
        staffmods,
        automagic_row_id: None,
        graphics: None,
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

struct ShopItemDisplay {
    code: String,
    name_en: String,
    name_ko: String,
    quality: ItemQualityKind,
    category: String,
    width: i32,
    height: i32,
    image_url: Option<String>,
    properties: Vec<String>,
    properties_ko: Vec<String>,
}

fn shop_item_display(item: &Item, display_level: u8) -> Option<ShopItemDisplay> {
    let code = item.code.trim().to_string();
    let en = format_item(item, "en", 0, display_level);
    let ko = format_item(item, "ko", 0, display_level);
    let (w, h) = get_item_size(&code);
    let width = i32::from(w.max(1));
    let height = i32::from(h.max(1));
    crate::projection::ShopGridSpecView::DEFAULT
        .validate_footprint(width, height)
        .ok()?;
    let quality = if item.is_compact && item.header.quality.is_none() && !item.header.is_runeword {
        ItemQualityKind::QualityNormal
    } else {
        ItemQualityKind::from_item(item.header.quality, item.header.is_runeword)
    };
    let base_category = shop_category_for_code(&code);
    let category = if quality == ItemQualityKind::QualityNormal && base_category == "jewelry_charms" {
        "other_bases"
    } else {
        base_category
    }
    .to_string();
    Some(ShopItemDisplay {
        code,
        name_en: en.name,
        name_ko: ko.name,
        quality,
        category,
        width,
        height,
        image_url: resolve_item_image_url(item),
        properties: en.properties,
        properties_ko: ko.properties,
    })
}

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

fn runes_gems_sort_key(code: &str) -> (u8, u8, u8, String) {
    let trimmed = code.trim();
    let template = crate::data::DataRepository::get_item_template(trimmed);
    let item_type = template.and_then(|t| t.item_type);
    if item_type == Some("rune") {
        let rune_num = trimmed
            .strip_prefix('r')
            .and_then(|n| n.parse::<u8>().ok())
            .unwrap_or(u8::MAX);
        return (0, rune_num, 0, trimmed.to_string());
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
    (1, family_rank, grade_rank, trimmed.to_string())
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
    let mut sorted: Vec<ShopCatalogItemView> = indices
        .iter()
        .map(|&idx| out[idx].clone())
        .collect();
    sorted.sort_by_key(|entry| runes_gems_sort_key(&entry.code));
    for (idx, entry) in indices.into_iter().zip(sorted) {
        out[idx] = entry;
    }
}

pub(crate) fn splitmix64(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

struct ShopRng(u64);

impl ShopRng {
    fn new(seed: u64) -> Self {
        // Mix caller seeds so linearly stepped seeds do not coalesce with the internal Weyl step.
        let mixed = splitmix64(seed);
        Self(if mixed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            mixed
        })
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        splitmix64(self.0)
    }

    fn gen_range(&mut self, lo: usize, hi_inclusive: usize) -> usize {
        if lo >= hi_inclusive {
            return lo;
        }
        let span = hi_inclusive - lo + 1;
        lo + (self.next_u64() as usize % span)
    }

    fn pick<'a, T>(&mut self, slice: &'a [T]) -> Option<&'a T> {
        if slice.is_empty() {
            None
        } else {
            Some(&slice[self.gen_range(0, slice.len() - 1)])
        }
    }
}

// Keep source order and relax only the level check when it excludes every candidate.
fn level_pool<T, U>(
    candidates: impl Iterator<Item = T> + Clone,
    in_range: impl Fn(&T) -> bool,
    project: impl Fn(T) -> U,
) -> Vec<U> {
    let preferred: Vec<_> = candidates.clone().filter(in_range).map(&project).collect();
    if preferred.is_empty() {
        candidates.map(project).collect()
    } else {
        preferred
    }
}

fn affix_level_matches(level: u32, minimum: u32, maximum: Option<u32>) -> bool {
    minimum <= level && maximum.is_none_or(|max| max == 0 || level <= max)
}

fn pick_eligible_affix_ids(
    rng: &mut ShopRng,
    code: &str,
    alvl: u8,
    kind: &str,
    rare_only: bool,
    count: usize,
    used_groups: &mut HashSet<u32>,
) -> Vec<i32> {
    let item_types = type_hierarchy::get_all_item_types(code);
    if item_types.is_empty() {
        return Vec::new();
    }
    let alvl_u32 = u32::from(alvl);
    let candidates = AFFIX_CREATION_DEFINITIONS
        .iter()
        .filter(|def| is_shop_affix_candidate(def, kind, rare_only, &item_types));
    let mut pool = level_pool(
        candidates,
        |def| affix_level_matches(alvl_u32, def.level, def.max_level),
        std::convert::identity,
    );
    let mut picked = Vec::new();
    let mut attempts = 0usize;
    while picked.len() < count && !pool.is_empty() && attempts < pool.len().saturating_mul(2).max(8) {
        attempts += 1;
        let idx = rng.gen_range(0, pool.len() - 1);
        let def = pool.swap_remove(idx);
        if def.group != 0 && used_groups.contains(&def.group) {
            continue;
        }
        let probe = v3_plain_base(code, 0x1055, alvl.clamp(1, 99));
        if can_generate_shop_affix(probe, def) {
            if def.group != 0 {
                used_groups.insert(def.group);
            }
            picked.push(def.id as i32);
        }
    }
    picked
}

fn staffmod_max_reqlevel_for_ilvl(ilvl: i32) -> u32 {
    match ilvl {
        ..=11 => 6,
        12..=18 => 12,
        19..=24 => 18,
        25..=36 => 24,
        _ => 30,
    }
}

fn roll_eligible_staffmods(rng: &mut ShopRng, code: &str, ilvl: i32) -> Vec<ManufactureStaffmodView> {
    let Some(class) = ITEM_INTRINSIC_SOURCES
        .iter()
        .find(|source| source.code == code)
        .and_then(|source| source.staffmods_class)
    else {
        return Vec::new();
    };
    let max_reqlevel = staffmod_max_reqlevel_for_ilvl(ilvl);
    let mut pool = level_pool(
        SKILLS.iter().filter(|skill| skill.charclass == class),
        |skill| skill.reqlevel <= max_reqlevel,
        |skill| skill.id,
    );
    if pool.is_empty() {
        return Vec::new();
    }
    let max_skills = policy::STAFFMOD_MAX_SKILLS.min(pool.len());
    let roll_count = match rng.gen_range(0, 99) {
        0..=49 => 1,
        50..=84 => 2,
        _ => 3,
    }
    .min(max_skills);

    let mut chosen = Vec::with_capacity(roll_count);
    for _ in 0..roll_count {
        let idx = rng.gen_range(0, pool.len() - 1);
        let skill_id = pool.swap_remove(idx);
        let bonus = match rng.gen_range(0, 99) {
            0..=54 => 1,
            55..=84 => 2,
            _ => 3,
        }
        .min(i32::from(policy::STAFFMOD_MAX_BONUS));
        chosen.push(ManufactureStaffmodView {
            skill_id: skill_id as i32,
            bonus,
        });
    }
    chosen
}

fn roll_eligible_automagic_row_candidates(
    rng: &mut ShopRng,
    code: &str,
    alvl: u8,
    rare_only: bool,
) -> Vec<i32> {
    let Some(group) = ITEM_INTRINSIC_SOURCES
        .iter()
        .find(|entry| entry.code == code)
        .and_then(|entry| entry.auto_group)
    else {
        return Vec::new();
    };
    let item_types = type_hierarchy::get_all_item_types(code);
    if item_types.is_empty() {
        return Vec::new();
    }
    let alvl_u32 = u32::from(alvl);
    let base_eligible = |source: &&crate::data::intrinsics::AutoMagicSource| -> bool {
        let affix = &source.affix;
        affix.group == group
            && affix.spawnable
            && source.class_code.is_none()
            && (!rare_only || affix.is_rare)
            && is_affix_eligible_for(affix, &item_types)
            && AUTOMAGIC_CREATION_EFFECTS
                .iter()
                .any(|(id, _)| *id == source.source_row_id)
    };
    let mut pool = level_pool(
        AUTO_MAGIC_SOURCES.iter().filter(base_eligible),
        |source| affix_level_matches(alvl_u32, source.affix.level, source.maximum_level),
        |source| source.source_row_id as i32,
    );
    for i in (1..pool.len()).rev() {
        let j = rng.gen_range(0, i);
        pool.swap(i, j);
    }
    pool
}

fn manufacture_rolled_shop_item(
    spec: &mut ManufactureItemSpec,
    item_seed: u32,
    automagic_candidates: &[i32],
) -> Result<Item, ActionRejection> {
    if automagic_candidates.is_empty() {
        return manufacture_v3_item(spec, item_seed);
    }
    for &row_id in automagic_candidates {
        spec.automagic_row_id = Some(row_id);
        if let Ok(item) = manufacture_v3_item(spec, item_seed) {
            return Ok(item);
        }
    }
    spec.automagic_row_id = None;
    manufacture_v3_item(spec, item_seed)
}

fn rolled_spec(
    rng: &mut ShopRng,
    code: &str,
    kind: ManufactureKind,
    ilvl: i32,
    staffmods: Vec<ManufactureStaffmodView>,
) -> ManufactureItemSpec {
    let roll = if rng.gen_range(0, 1) == 0 {
        ManufactureRollPolicy::RollMinimum
    } else {
        ManufactureRollPolicy::RollMaximum
    };
    shop_spec(code, kind, roll, ilvl, staffmods)
}

fn rare_name_id_pools() -> &'static (Vec<u8>, Vec<u8>) {
    static POOLS: OnceLock<(Vec<u8>, Vec<u8>)> = OnceLock::new();
    POOLS.get_or_init(|| {
        let mut prefixes = Vec::new();
        let mut suffixes = Vec::new();
        for row in rare_names() {
            let Ok(id) = u8::try_from(row.id) else {
                continue;
            };
            if row.is_prefix {
                prefixes.push(id);
            } else {
                suffixes.push(id);
            }
        }
        (prefixes, suffixes)
    })
}

fn roll_rare_name_pair(rng: &mut ShopRng) -> Option<[u8; 2]> {
    let (prefixes, suffixes) = rare_name_id_pools();
    let &prefix = rng.pick(prefixes)?;
    let &suffix = rng.pick(suffixes)?;
    Some([prefix, suffix])
}

fn push_rolled_offer(
    offers: &mut Vec<(ShopRolledOfferView, Item)>,
    rng: &mut ShopRng,
    seed: u64,
    mut spec: ManufactureItemSpec,
    automagic_candidates: &[i32],
    ilvl: i32,
) {
    let offer_idx = offers.len();
    let item_seed = (rng.next_u64() as u32) ^ (offer_idx as u32).wrapping_mul(0x9E37_79B9);
    let Ok(mut item) = manufacture_rolled_shop_item(&mut spec, item_seed, automagic_candidates)
    else {
        return;
    };
    if matches!(
        item.header.quality,
        Some(ItemQuality::Rare) | Some(ItemQuality::Crafted)
    ) {
        if let Some([prefix, suffix]) = roll_rare_name_pair(rng) {
            item.rare_name_1 = Some(prefix);
            item.rare_name_2 = Some(suffix);
        }
    }
    let Some(display) = shop_item_display(&item, ilvl as u8) else {
        return;
    };

    let affix_names: Vec<String> = build_item_affix_slots(&item)
        .into_iter()
        .filter_map(|slot| slot.affix_name)
        .collect();
    let summary = if affix_names.is_empty() {
        format!("iLvl {ilvl} · {}", display.code)
    } else {
        format!("iLvl {ilvl} · {}", affix_names.join(" + "))
    };

    let offer = ShopRolledOfferView {
        offer_id: format!("roll:{seed:x}:{offer_idx}"),
        code: display.code,
        name_en: display.name_en,
        name_ko: display.name_ko,
        quality: display.quality,
        category: display.category,
        item_level: ilvl,
        width: display.width,
        height: display.height,
        image_url: display.image_url,
        summary,
        properties: display.properties,
        properties_ko: display.properties_ko,
    };
    offers.push((offer, item));
}

fn equipment_bases(max_lvl: i32) -> Vec<&'static str> {
    let mut bases: Vec<&str> = crate::data::item_specs::BASE_ITEM_SPECS
        .iter()
        .filter(|spec| {
            let code = spec.code.trim();
            if code.is_empty() || shop_is_compact_code(code) || i32::from(spec.qlvl) > max_lvl {
                return false;
            }
            let types = type_hierarchy::get_all_item_types(code);
            if types
                .iter()
                .any(|t| matches!(*t, "ques" | "tpot" | "bowq" | "xboq" | "book" | "key"))
            {
                return false;
            }
            types.iter().any(|t| {
                matches!(
                    *t,
                    "weap" | "armo" | "ring" | "amul" | "scha" | "mcha" | "lcha" | "jewl"
                )
            })
        })
        .map(|spec| spec.code.trim())
        .collect();
    if bases.is_empty() {
        bases = crate::data::item_specs::BASE_ITEM_SPECS
            .iter()
            .filter(|spec| {
                let code = spec.code.trim();
                if code.is_empty() || shop_is_compact_code(code) {
                    return false;
                }
                let types = type_hierarchy::get_all_item_types(code);
                !types.iter().any(|t| *t == "ques")
                    && types.iter().any(|t| matches!(*t, "weap" | "armo" | "ring" | "amul"))
            })
            .map(|spec| spec.code.trim())
            .collect();
    }
    bases
}

fn roll_equipment_kind(
    rng: &mut ShopRng,
    code: &str,
    alvl: u8,
    rare: bool,
) -> Option<ManufactureKind> {
    let mut used_groups = HashSet::new();
    if rare {
        let p_cnt = rng.gen_range(1, 3);
        let s_cnt = rng.gen_range(1, 3);
        let prefix_ids =
            pick_eligible_affix_ids(rng, code, alvl, "prefix", true, p_cnt, &mut used_groups);
        let suffix_ids =
            pick_eligible_affix_ids(rng, code, alvl, "suffix", true, s_cnt, &mut used_groups);
        if prefix_ids.is_empty() && suffix_ids.is_empty() {
            return None;
        }
        Some(ManufactureKind::ManufactureRare { prefix_ids, suffix_ids })
    } else {
        let want_prefix = rng.gen_range(0, 2) > 0;
        let want_suffix = !want_prefix || rng.gen_range(0, 2) > 0;
        let mut pick = |kind| {
            pick_eligible_affix_ids(rng, code, alvl, kind, false, 1, &mut used_groups)
                .into_iter()
                .next()
        };
        let prefix_id = if want_prefix { pick("prefix") } else { None };
        let suffix_id = if want_suffix { pick("suffix") } else { None };
        if prefix_id.is_none() && suffix_id.is_none() {
            return None;
        }
        Some(ManufactureKind::ManufactureMagic { prefix_id, suffix_id })
    }
}

/// Generates a fresh, level-distributed batch of Shop offers for a single quality tier (without Runewords).
pub fn roll_shop_offers_for_quality(
    seed: u64,
    ilvl_min: i32,
    ilvl_max: i32,
    quality: ItemQualityKind,
) -> Vec<(ShopRolledOfferView, Item)> {
    if !ItemQualityKind::SHOP_ROLL_QUALITIES.contains(&quality) {
        return Vec::new();
    }
    let _ = projection_image_catalogs();
    let min_lvl = ilvl_min.clamp(1, 99);
    let max_lvl = ilvl_max.clamp(min_lvl, 99);
    let mut rng = ShopRng::new(seed);
    let mut offers: Vec<(ShopRolledOfferView, Item)> = Vec::new();

    match quality {
        ItemQualityKind::QualityMagic | ItemQualityKind::QualityRare => {
            let rare = matches!(quality, ItemQualityKind::QualityRare);
            let equip_bases = equipment_bases(max_lvl);
            for _ in 0..40 {
                if offers.len() >= 10 {
                    break;
                }
                let Some(&code) = rng.pick(&equip_bases) else { break };
                let ilvl = rng.gen_range(min_lvl as usize, max_lvl as usize) as i32;
                let alvl = compute_item_affix_level(code, ilvl).clamp(1, 99) as u8;
                let Some(kind) = roll_equipment_kind(&mut rng, code, alvl, rare) else {
                    continue;
                };
                let staffmods = roll_eligible_staffmods(&mut rng, code, ilvl);
                let automagic_candidates =
                    roll_eligible_automagic_row_candidates(&mut rng, code, alvl, rare);
                let spec = rolled_spec(&mut rng, code, kind, ilvl, staffmods);
                push_rolled_offer(&mut offers, &mut rng, seed, spec, &automagic_candidates, ilvl);
            }
        }
        ItemQualityKind::QualityCrafted => {
            // 3. Crafted offers (6)
            for _ in 0..6 {
                let Some(recipe) = rng.pick(CRAFTED_CREATION_TEMPLATES) else { break };
                let code = crafted_default_code(recipe);
                let ilvl = rng.gen_range(min_lvl as usize, max_lvl as usize) as i32;
                let alvl = compute_item_affix_level(code, ilvl).clamp(1, 99) as u8;
                let mut used_groups = HashSet::new();
                let p_cnt = rng.gen_range(1, 2);
                let s_cnt = rng.gen_range(1, 2);
                let prefix_ids = pick_eligible_affix_ids(&mut rng, code, alvl, "prefix", true, p_cnt, &mut used_groups);
                let suffix_ids = pick_eligible_affix_ids(&mut rng, code, alvl, "suffix", true, s_cnt, &mut used_groups);
                let automagic_candidates =
                    roll_eligible_automagic_row_candidates(&mut rng, code, alvl, true);
                let spec = rolled_spec(
                    &mut rng,
                    code,
                    ManufactureKind::ManufactureCrafted {
                        recipe_id: recipe.id as i32,
                        prefix_ids,
                        suffix_ids,
                    },
                    ilvl,
                    Vec::new(),
                );
                push_rolled_offer(&mut offers, &mut rng, seed, spec, &automagic_candidates, ilvl);
            }
        }
        ItemQualityKind::QualityUnique => {
            // 4. Unique offers (10)
            for _ in 0..30 {
                if offers.len() >= 10 {
                    break;
                }
                let Some(u) = rng.pick(UNIQUE_CREATION_TEMPLATES) else { break };
                let ilvl = rng.gen_range(min_lvl as usize, max_lvl as usize) as i32;
                let spec = rolled_spec(
                    &mut rng,
                    "",
                    ManufactureKind::ManufactureUnique { unique_id: u.id as i32 },
                    ilvl,
                    Vec::new(),
                );
                push_rolled_offer(&mut offers, &mut rng, seed, spec, &[], ilvl);
            }
        }
        _ => {}
    }

    offers
}

/// Generates a fresh, level-distributed batch of Shop offers across all rollable qualities (without Runewords).
pub fn roll_shop_offers(seed: u64, ilvl_min: i32, ilvl_max: i32) -> Vec<(ShopRolledOfferView, Item)> {
    let mut all = Vec::new();
    for (idx, q) in ItemQualityKind::SHOP_ROLL_QUALITIES.into_iter().enumerate() {
        let sub_seed = seed ^ ((idx as u64).wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        all.extend(roll_shop_offers_for_quality(sub_seed, ilvl_min, ilvl_max, q));
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[d2r_macros::settled_contract_test]
    fn level_pool_preserves_order_and_relaxes_only_level_when_empty() {
        let eligible = [5, 2, 7, 3].into_iter().filter(|&level| level != 2);
        let pool = |limit| level_pool(eligible.clone(), |&level| level <= limit, |level| level * 10);
        assert_eq!(pool(5), [50, 30]);
        assert_eq!(pool(1), [50, 70, 30]);
        assert!(affix_level_matches(5, 5, Some(5)));
        assert!(affix_level_matches(5, 1, Some(0)));
        assert!(!affix_level_matches(6, 1, Some(5)));
        assert!(!affix_level_matches(4, 5, None));
    }

    #[d2r_macros::settled_contract_test]
    fn shop_roll_order_and_static_tiers() {
        use ItemQualityKind::*;

        assert_eq!(
            ItemQualityKind::SHOP_ROLL_QUALITIES,
            [QualityMagic, QualityRare, QualityCrafted, QualityUnique]
        );
        for quality in [
            QualityLow,
            QualityNormal,
            QualitySuperior,
            QualitySet,
            QualityRuneword,
            QualityUnknown,
        ] {
            assert!(roll_shop_offers_for_quality(17, 1, 99, quality).is_empty());
        }
    }

    #[test]
    fn roll_eligible_staffmods_respects_class_tier_and_ineligibility() {
        let mut rng = ShopRng::new(0x5A17_0001);
        for &(code, expected_class, ilvl, max_req) in &[
            ("wnd", "nec", 5, 6),
            ("ob1", "sor", 20, 18),
            ("dr1", "dru", 45, 30),
            ("wa1", "war", 15, 12),
        ] {
            let mods = roll_eligible_staffmods(&mut rng, code, ilvl);
            assert!(
                (1..=policy::STAFFMOD_MAX_SKILLS).contains(&mods.len()),
                "expected 1..=3 staffmods for {code}, got {}",
                mods.len()
            );
            let mut seen = HashSet::new();
            for m in &mods {
                assert!(
                    (1..=i32::from(policy::STAFFMOD_MAX_BONUS)).contains(&m.bonus),
                    "invalid bonus {} for {code}",
                    m.bonus
                );
                assert!(seen.insert(m.skill_id), "duplicate staffmod skill for {code}");
                let skill = SKILLS
                    .iter()
                    .find(|s| s.id == m.skill_id as u32)
                    .expect("valid skill id");
                assert_eq!(skill.charclass, expected_class);
                assert!(
                    skill.reqlevel <= max_req,
                    "skill {} reqlevel {} exceeded max {max_req} at ilvl {ilvl}",
                    skill.id,
                    skill.reqlevel
                );
            }
        }
        assert!(roll_eligible_staffmods(&mut rng, "cap", 50).is_empty());
        assert!(roll_eligible_staffmods(&mut rng, "rin", 50).is_empty());
    }

    #[test]
    fn roll_eligible_automagic_candidates_and_overlap_fallback() {
        let mut rng = ShopRng::new(0x5A17_0002);
        for code in ["ob1", "pa1", "am1", "ne1", "wa1"] {
            let magic_rows = roll_eligible_automagic_row_candidates(&mut rng, code, 60, false);
            assert!(!magic_rows.is_empty(), "expected magic automagic rows for {code}");
            let rare_rows = roll_eligible_automagic_row_candidates(&mut rng, code, 60, true);
            assert!(!rare_rows.is_empty(), "expected rare automagic rows for {code}");
            for &rid in &rare_rows {
                let src = AUTO_MAGIC_SOURCES
                    .iter()
                    .find(|s| s.source_row_id == rid as u32)
                    .expect("valid automagic source");
                assert!(src.affix.is_rare, "rare_only must filter non-rare automagic");
            }
        }
        assert!(roll_eligible_automagic_row_candidates(&mut rng, "cap", 60, false).is_empty());

        // Find a Magic suffix eligible on ob1 that adds maxhp (stat_id 7) to trigger overlap with +Life automagic rows.
        let ob1_types = type_hierarchy::get_all_item_types("ob1");
        let life_suffix = AFFIX_CREATION_DEFINITIONS
            .iter()
            .find(|def| {
                def.kind == "suffix"
                    && def.spawnable
                    && (def.include_types.is_empty()
                        || def.include_types.iter().any(|t| ob1_types.contains(t)))
                    && !def.exclude_types.iter().any(|t| ob1_types.contains(t))
                    && def.modifiers.iter().any(|m| m.stats.iter().any(|s| s.stat_id == 7))
            })
            .expect("life suffix eligible on ob1 exists");
        let life_row = AUTO_MAGIC_SOURCES
            .iter()
            .find(|s| s.affix.group == 303 && s.affix.stats.iter().any(|st| st.stat_id == 7))
            .expect("orb life automagic row");
        let mana_row = AUTO_MAGIC_SOURCES
            .iter()
            .find(|s| s.affix.group == 303 && s.affix.stats.iter().any(|st| st.stat_id == 9))
            .expect("orb mana automagic row");

        let mut spec = ManufactureItemSpec {
            code: "ob1".to_string(),
            kind: ManufactureKind::ManufactureMagic {
                prefix_id: None,
                suffix_id: Some(life_suffix.id as i32),
            },
            roll: ManufactureRollPolicy::RollMaximum,
            item_level: Some(50),
            ethereal: false,
            sockets: None,
            quantity: None,
            staffmods: roll_eligible_staffmods(&mut rng, "ob1", 50),
            automagic_row_id: None,
            graphics: None,
        };
        let item = manufacture_rolled_shop_item(
            &mut spec,
            0x1234,
            &[life_row.source_row_id as i32, mana_row.source_row_id as i32],
        )
        .expect("should skip overlapping life automagic row and apply mana row");
        assert!(item.has_class_specific_data);
        assert_eq!(item.class_specific_bits, Some(mana_row.saved_id));
        assert!(
            item.properties.iter().any(|p| p.stat_id == policy::STAFFMOD_STAT_ID),
            "orb should retain rolled staffmods alongside automagic"
        );
    }

    #[test]
    fn other_bases_catalog_contains_normal_jewelry_and_charms_with_d2s_roundtrip() {
        use crate::projection::{EditorSession, ShopSpawnTarget, UiIntent};
        use std::fs;
        use std::path::Path;

        let expected_codes = ["rin", "amu", "cm1", "cm2", "cm3", "jew"];
        for code in expected_codes {
            let cid = format!("base:{code}");
            if let Err(rej) = build_v3_shop_item_by_id(&cid) {
                panic!("build_v3_shop_item_by_id({cid}) failed: {rej:?}");
            }
        }

        let catalog = build_verified_shop_catalog();
        let other_bases: Vec<&ShopCatalogItemView> = catalog
            .iter()
            .filter(|c| c.category == "other_bases")
            .collect();
        for code in expected_codes {
            let cid = format!("base:{code}");
            let entry = other_bases
                .iter()
                .find(|c| c.catalog_id == cid)
                .unwrap_or_else(|| panic!("missing other_bases catalog entry {cid}"));
            assert_eq!(entry.quality, ItemQualityKind::QualityNormal);
            assert!(!entry.name_en.trim().is_empty(), "{cid} missing name_en");
            assert!(!entry.name_ko.trim().is_empty(), "{cid} missing name_ko");
        }
        assert_eq!(
            other_bases.len(),
            expected_codes.len(),
            "unexpected other_bases entries: {:?}",
            other_bases.iter().map(|c| &c.catalog_id).collect::<Vec<_>>()
        );

        for entry in &catalog {
            if matches!(
                entry.quality,
                ItemQualityKind::QualityLow
                    | ItemQualityKind::QualityNormal
                    | ItemQualityKind::QualitySuperior
            ) {
                assert_ne!(
                    entry.category, "jewelry_charms",
                    "white quality entry {} must not use jewelry_charms category",
                    entry.catalog_id
                );
            }
        }

        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s");
        let bytes = fs::read(&path).expect("read TESTDRUID fixture");
        let mut session = EditorSession::from_bytes(&bytes, "TESTDRUID_Quest3_AnyaRescued.d2s")
            .expect("parse fixture");
        let initial = session.project();
        let initial_counts: Vec<(&str, usize)> = expected_codes
            .iter()
            .map(|&code| {
                let count = initial
                    .items
                    .iter()
                    .filter(|it| it.code.trim() == code && it.quality == ItemQualityKind::QualityNormal)
                    .count();
                (code, count)
            })
            .collect();

        for code in expected_codes {
            let cid = format!("base:{code}");
            let res = session.apply_intent(UiIntent::SpawnShopItem {
                catalog_id: cid.clone(),
                target_container: ShopSpawnTarget::SpawnAuto,
            });
            assert!(
                res.ok,
                "failed to spawn {cid}: {}",
                res.rejection.map(|r| r.message).unwrap_or_default()
            );
        }

        let exported = session
            .to_save_bytes()
            .expect("export save with spawned other_bases items");
        let reloaded = EditorSession::from_bytes(&exported, "shop_other_bases.d2s")
            .expect("reload exported save");
        let reloaded_view = reloaded.project();
        assert_eq!(reloaded_view.items.len(), initial.items.len() + expected_codes.len());
        for (code, before_count) in initial_counts {
            let after_count = reloaded_view
                .items
                .iter()
                .filter(|it| it.code.trim() == code && it.quality == ItemQualityKind::QualityNormal)
                .count();
            assert_eq!(
                after_count,
                before_count + 1,
                "reloaded save missing Normal other_bases item {code}"
            );
        }
    }

    #[test]
    fn runes_gems_catalog_is_sorted_by_rune_number_then_gem_family_and_grade() {
        let catalog = build_verified_shop_catalog();
        let runes_gems: Vec<&str> = catalog
            .iter()
            .filter(|c| c.category == "runes_gems")
            .map(|c| c.code.as_str())
            .collect();

        let mut expected: Vec<String> = (1..=33).map(|n| format!("r{n:02}")).collect();
        for suffix in ['v', 'b', 'g', 'r', 'y', 'w'] {
            for grade in ['c', 'f', 's', 'l', 'p'] {
                let code = if suffix == 'v' && grade == 'l' {
                    "gzv".to_string()
                } else {
                    format!("g{grade}{suffix}")
                };
                expected.push(code);
            }
        }
        for code in ["skc", "skf", "sku", "skl", "skz"] {
            expected.push(code.to_string());
        }

        let expected_refs: Vec<&str> = expected.iter().map(String::as_str).collect();
        assert_eq!(runes_gems, expected_refs);
    }

    #[test]
    fn linear_reroll_seeds_do_not_coalesce_rare_offers() {
        let mut all_sigs = HashSet::new();
        let mut prev_sigs: Option<HashSet<(String, i32, [Option<u16>; 6])>> = None;
        let mut total_offers = 0usize;

        for counter in 2u64..=6 {
            let seed = 0x2026_1126_0000_u64
                .wrapping_add(counter.wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let offers =
                roll_shop_offers_for_quality(seed, 70, 90, ItemQualityKind::QualityRare);
            assert_eq!(offers.len(), 10, "expected 10 rare offers for counter {counter}");

            let round_sigs: HashSet<(String, i32, [Option<u16>; 6])> = offers
                .iter()
                .map(|(offer, item)| {
                    (offer.code.clone(), offer.item_level, item.rare_affixes)
                })
                .collect();

            if let Some(prev) = &prev_sigs {
                let overlap = round_sigs.intersection(prev).count();
                assert!(
                    overlap <= 1,
                    "linearly stepped seeds coalesced at counter {counter}: {overlap} identical offers"
                );
            }
            for sig in &round_sigs {
                all_sigs.insert(sig.clone());
            }
            total_offers += offers.len();
            prev_sigs = Some(round_sigs);
        }

        assert!(
            all_sigs.len() >= total_offers - 2,
            "expected high uniqueness across 5 rounds, got {} unique out of {}",
            all_sigs.len(),
            total_offers
        );
    }

    #[test]
    fn rolled_rare_and_crafted_shop_offers_have_diverse_valid_rare_names() {
        use crate::domain::item::HuffmanTree;
        use crate::domain::item::affix_catalog::lookup_rare_name;

        let huffman = HuffmanTree::new();
        for quality in [ItemQualityKind::QualityRare, ItemQualityKind::QualityCrafted] {
            let mut id_pairs = HashSet::new();
            let mut display_names = HashSet::new();
            let mut checked = 0usize;

            for seed in [101u64, 202, 303] {
                let offers = roll_shop_offers_for_quality(seed, 70, 90, quality);
                assert!(!offers.is_empty(), "expected offers for {quality:?}");
                for (offer, item) in offers {
                    let n1 = item.rare_name_1.expect("rolled item must have rare_name_1");
                    let n2 = item.rare_name_2.expect("rolled item must have rare_name_2");
                    assert!(
                        lookup_rare_name(usize::from(n1)).is_some_and(|row| row.is_prefix),
                        "rare_name_1 {n1} must be a valid prefix ID"
                    );
                    assert!(
                        lookup_rare_name(usize::from(n2)).is_some_and(|row| !row.is_prefix),
                        "rare_name_2 {n2} must be a valid suffix ID"
                    );
                    let bits = item
                        .to_bits_d2r_v3(&huffman)
                        .unwrap_or_else(|e| panic!("v3 serialize failed for {quality:?}: {e}"));
                    assert!(!bits.is_empty());

                    id_pairs.insert((n1, n2));
                    display_names.insert(offer.name_en.clone());
                    checked += 1;
                }
            }

            assert!(
                id_pairs.len() >= 10,
                "expected diverse rare name ID pairs for {quality:?}, got {} out of {checked}",
                id_pairs.len()
            );
            assert!(
                display_names.len() >= 10,
                "expected diverse display names for {quality:?}, got {} out of {checked}",
                display_names.len()
            );
            assert!(
                !(display_names.len() == 1 && display_names.contains("Shadow Crest")),
                "{quality:?} offers remained stuck on Shadow Crest"
            );
        }
    }
}
