//! Static catalog construction and seeded shop offers.

use std::collections::HashSet;

use super::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy, ManufactureStaffmodView,
    build_item_affix_slots, deterministic_affix_pair, manufacture_v3_item, spawn_rejection,
    v3_plain_base,
};
use crate::data::affix_construction::{AFFIX_CREATION_DEFINITIONS, AFFIX_CREATION_REJECTIONS};
use crate::data::affix_creation_policy as policy;
use crate::data::automagic_construction::AUTOMAGIC_CREATION_EFFECTS;
use crate::data::crafted_construction::CRAFTED_CREATION_TEMPLATES;
use crate::data::intrinsics::{AUTO_MAGIC_SOURCES, ITEM_INTRINSIC_SOURCES};
use crate::data::runeword_construction::RUNEWORD_CREATION_TEMPLATES;
use crate::data::set_construction::SET_CREATION_TEMPLATES;
use crate::data::skills::SKILLS;
use crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES;
use crate::domain::item::builder::{AffixChoice, AffixRoll};
use crate::domain::item::{Item, type_hierarchy};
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

/// Parses a shop catalog ID and builds its source-free V3 `Item`.
pub fn build_v3_shop_item_by_id(catalog_id: &str) -> Result<Item, ActionRejection> {
    if let Some(code) = catalog_id.strip_prefix("base:") {
        return manufacture_v3_item(
            &ManufactureItemSpec {
                code: code.to_string(),
                kind: ManufactureKind::ManufactureNormal,
                roll: ManufactureRollPolicy::RollMaximum,
                item_level: Some(85),
                quantity: None,
                ethereal: false,
                sockets: None,
                staffmods: Vec::new(),
                automagic_row_id: None,
                graphics: None,
            },
            0x1234_5678,
        );
    }

    if let Some(code) = catalog_id.strip_prefix("eth:") {
        return manufacture_v3_item(
            &ManufactureItemSpec {
                code: code.to_string(),
                kind: ManufactureKind::ManufactureEthereal,
                roll: ManufactureRollPolicy::RollMaximum,
                item_level: Some(85),
                quantity: None,
                ethereal: true,
                sockets: None,
                staffmods: Vec::new(),
                automagic_row_id: None,
                graphics: None,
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
            &ManufactureItemSpec {
                code: code.to_string(),
                kind: ManufactureKind::ManufactureSuperior { subtype },
                roll: ManufactureRollPolicy::RollMaximum,
                item_level: Some(85),
                quantity: None,
                ethereal: false,
                sockets: None,
                staffmods: Vec::new(),
                automagic_row_id: None,
                graphics: None,
            },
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
            &ManufactureItemSpec {
                code: code.to_string(),
                kind: ManufactureKind::ManufactureLowQuality { subtype },
                roll: ManufactureRollPolicy::RollMinimum,
                item_level: Some(85),
                quantity: None,
                ethereal: false,
                sockets: None,
                staffmods: Vec::new(),
                automagic_row_id: None,
                graphics: None,
            },
            0x1234_567B,
        );
    }

    if let Some(code) = catalog_id.strip_prefix("magic:") {
        let (prefixes, suffixes) = deterministic_affix_pair(code, false);
        let prefix_id = prefixes.first().copied().map(i32::from);
        let suffix_id = suffixes.first().copied().map(i32::from);
        if prefix_id.is_none() && suffix_id.is_none() {
            return Err(spawn_rejection(
                "no_eligible_magic_affix",
                format!("No source-free Magic affixes found for '{code}'."),
                catalog_id,
            ));
        }
        return manufacture_v3_item(
            &ManufactureItemSpec {
                code: code.to_string(),
                kind: ManufactureKind::ManufactureMagic {
                    prefix_id,
                    suffix_id,
                },
                roll: ManufactureRollPolicy::RollMaximum,
                item_level: Some(85),
                quantity: None,
                ethereal: false,
                sockets: None,
                staffmods: Vec::new(),
                automagic_row_id: None,
                graphics: None,
            },
            0x1234_567C,
        );
    }

    if let Some(code) = catalog_id.strip_prefix("rare:") {
        let (prefixes, suffixes) = deterministic_affix_pair(code, true);
        let prefix_ids: Vec<i32> = prefixes.into_iter().map(i32::from).collect();
        let suffix_ids: Vec<i32> = suffixes.into_iter().map(i32::from).collect();
        if prefix_ids.is_empty() && suffix_ids.is_empty() {
            return Err(spawn_rejection(
                "no_eligible_rare_affix",
                format!("No source-free Rare affixes found for '{code}'."),
                catalog_id,
            ));
        }
        return manufacture_v3_item(
            &ManufactureItemSpec {
                code: code.to_string(),
                kind: ManufactureKind::ManufactureRare {
                    prefix_ids,
                    suffix_ids,
                },
                roll: ManufactureRollPolicy::RollMaximum,
                item_level: Some(85),
                quantity: None,
                ethereal: false,
                sockets: None,
                staffmods: Vec::new(),
                automagic_row_id: None,
                graphics: None,
            },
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
        let (prefixes, suffixes) = deterministic_affix_pair(code, true);
        let mut prefix_ids: Vec<i32> = prefixes.into_iter().map(i32::from).collect();
        let mut suffix_ids: Vec<i32> = suffixes.into_iter().map(i32::from).collect();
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
            &ManufactureItemSpec {
                code: code.to_string(),
                kind: ManufactureKind::ManufactureCrafted {
                    recipe_id,
                    prefix_ids,
                    suffix_ids,
                },
                roll: ManufactureRollPolicy::RollMaximum,
                item_level: Some(85),
                quantity: None,
                ethereal: false,
                sockets: None,
                staffmods: Vec::new(),
                automagic_row_id: None,
                graphics: None,
            },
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
                code: String::new(),
                kind: ManufactureKind::ManufactureSet { set_item_id },
                roll: ManufactureRollPolicy::RollMinimum,
                item_level: Some(45),
                quantity: None,
                ethereal: false,
                sockets: None,
                staffmods: Vec::new(),
                automagic_row_id: None,
                graphics: None,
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
            &ManufactureItemSpec {
                code: String::new(),
                kind: ManufactureKind::ManufactureUnique { unique_id },
                roll: ManufactureRollPolicy::RollMinimum,
                item_level: Some(85),
                quantity: None,
                ethereal: false,
                sockets: None,
                staffmods: Vec::new(),
                automagic_row_id: None,
                graphics: None,
            },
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
            &ManufactureItemSpec {
                code: code.to_string(),
                kind: ManufactureKind::ManufactureRuneword { runeword_id },
                roll: ManufactureRollPolicy::RollMaximum,
                item_level: Some(85),
                quantity: None,
                ethereal: false,
                sockets: None,
                staffmods: Vec::new(),
                automagic_row_id: None,
                graphics: None,
            },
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
) -> bool {
    if !seen_catalog_ids.insert(catalog_id.clone()) {
        return false;
    }
    let Ok(item) = build_v3_shop_item_by_id(&catalog_id) else {
        return false;
    };
    let trimmed_code = item.code.trim().to_string();
    let en = format_item(&item, "en", 0, 85);
    let ko = format_item(&item, "ko", 0, 85);
    let (name_en, name_ko) = match override_names {
        Some(pair) => pair,
        None => (en.name, ko.name),
    };
    let (w, h) = get_item_size(&trimmed_code);
    let width = i32::from(w.max(1));
    let height = i32::from(h.max(1));
    if crate::projection::ShopGridSpecView::DEFAULT
        .validate_footprint(width, height)
        .is_err()
    {
        return false;
    }
    let quality = if item.is_compact && item.header.quality.is_none() && !item.header.is_runeword {
        ItemQualityKind::QualityNormal
    } else {
        ItemQualityKind::from_item(item.header.quality, item.header.is_runeword)
    };
    let category = shop_category_for_code(&trimmed_code).to_string();
    let image_url = resolve_item_image_url(&item);
    out.push(ShopCatalogItemView {
        catalog_id,
        code: trimmed_code,
        name_en,
        name_ko,
        quality,
        category,
        width,
        height,
        image_url,
        summary,
        properties: en.properties,
        properties_ko: ko.properties,
    });
    true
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

    // Set items: Arctic Mitts (57) prioritized, then other verified V3 Set templates up to 24
    let mut set_count = 0usize;
    if let Some(s) = crate::data::set_items::SET_ITEMS.iter().find(|s| s.id == 57) {
        if try_push_shop_entry(
            &mut out,
            &mut seen_catalog_ids,
            format!("set:{}", s.id),
            None,
            format!("Set · {}", s.set_id),
        ) {
            set_count += 1;
        }
    }
    for s in crate::data::set_items::SET_ITEMS {
        let cid = format!("set:{}", s.id);
        let _ = try_push_shop_entry(
            &mut out,
            &mut seen_catalog_ids,
            cid,
            None,
            format!("Set · {}", s.set_id),
        );
    }

    // Unique items: witnessed V3 Uniques prioritized, then verified V3 Uniques up to 36
    let mut uniq_count = 0usize;
    for &uid in WITNESSED_UNIQUE_IDS {
        if let Some(u) = crate::data::unique_items::UNIQUE_ITEMS.iter().find(|u| u.id == uid) {
            if try_push_shop_entry(
                &mut out,
                &mut seen_catalog_ids,
                format!("uniq:{}", u.id),
                None,
                format!("Unique · qlvl {}", u.qlvl),
            ) {
                uniq_count += 1;
            }
        }
    }
    for u in crate::data::unique_items::UNIQUE_ITEMS {
        if uniq_count >= 36 {
            break;
        }
        let cid = format!("uniq:{}", u.id);
        if try_push_shop_entry(
            &mut out,
            &mut seen_catalog_ids,
            cid,
            None,
            format!("Unique · qlvl {}", u.qlvl),
        ) {
            uniq_count += 1;
        }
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

    out
}

struct ShopRng(u64);

impl ShopRng {
    fn new(seed: u64) -> Self {
        Self(if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed })
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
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
    let mut pool: Vec<_> = AFFIX_CREATION_DEFINITIONS
        .iter()
        .filter(|def| {
            def.kind == kind
                && def.spawnable
                && (!rare_only || def.rare)
                && !AFFIX_CREATION_REJECTIONS
                    .iter()
                    .any(|r| r.kind == kind && r.id == def.id)
                && (def.include_types.is_empty()
                    || def.include_types.iter().any(|t| item_types.contains(t)))
                && !def.exclude_types.iter().any(|t| item_types.contains(t))
                && def.level <= alvl_u32
                && def.max_level.is_none_or(|m| m == 0 || alvl_u32 <= m)
        })
        .collect();
    if pool.is_empty() {
        pool = AFFIX_CREATION_DEFINITIONS
            .iter()
            .filter(|def| {
                def.kind == kind
                    && def.spawnable
                    && (!rare_only || def.rare)
                    && !AFFIX_CREATION_REJECTIONS
                        .iter()
                        .any(|r| r.kind == kind && r.id == def.id)
                    && (def.include_types.is_empty()
                        || def.include_types.iter().any(|t| item_types.contains(t)))
                    && !def.exclude_types.iter().any(|t| item_types.contains(t))
            })
            .collect();
    }
    let mut picked = Vec::new();
    let mut attempts = 0usize;
    while picked.len() < count && !pool.is_empty() && attempts < pool.len().saturating_mul(2).max(8) {
        attempts += 1;
        let idx = rng.gen_range(0, pool.len() - 1);
        let def = pool.swap_remove(idx);
        if def.group != 0 && used_groups.contains(&def.group) {
            continue;
        }
        let mut probe = v3_plain_base(code, 0x1055, alvl.clamp(1, 99));
        let choice = AffixChoice::new(def.id as u16, AffixRoll::Minimum);
        let ok = if kind == "prefix" {
            probe.generated_magic_affixes(Some(choice), None).is_ok()
        } else {
            probe.generated_magic_affixes(None, Some(choice)).is_ok()
        };
        if ok {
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
    let mut pool: Vec<u32> = SKILLS
        .iter()
        .filter(|skill| skill.charclass == class && skill.reqlevel <= max_reqlevel)
        .map(|skill| skill.id)
        .collect();
    if pool.is_empty() {
        pool = SKILLS
            .iter()
            .filter(|skill| skill.charclass == class)
            .map(|skill| skill.id)
            .collect();
    }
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
            && (affix.include_types.is_empty()
                || affix.include_types.iter().any(|t| item_types.contains(t)))
            && !affix.exclude_types.iter().any(|t| item_types.contains(t))
            && AUTOMAGIC_CREATION_EFFECTS
                .iter()
                .any(|(id, _)| *id == source.source_row_id)
    };
    let mut pool: Vec<i32> = AUTO_MAGIC_SOURCES
        .iter()
        .filter(|source| {
            base_eligible(source)
                && source.affix.level <= alvl_u32
                && source
                    .maximum_level
                    .is_none_or(|m| m == 0 || alvl_u32 <= m)
        })
        .map(|source| source.source_row_id as i32)
        .collect();
    if pool.is_empty() {
        pool = AUTO_MAGIC_SOURCES
            .iter()
            .filter(base_eligible)
            .map(|source| source.source_row_id as i32)
            .collect();
    }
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

/// Generates a fresh, level-distributed batch of Shop offers for a single quality tier (without Runewords).
pub fn roll_shop_offers_for_quality(
    seed: u64,
    ilvl_min: i32,
    ilvl_max: i32,
    quality: ItemQualityKind,
) -> Vec<(ShopRolledOfferView, Item)> {
    if !matches!(
        quality,
        ItemQualityKind::QualityMagic
            | ItemQualityKind::QualityRare
            | ItemQualityKind::QualityCrafted
            | ItemQualityKind::QualityUnique
    ) {
        return Vec::new();
    }
    let _ = projection_image_catalogs();
    let min_lvl = ilvl_min.clamp(1, 99);
    let max_lvl = ilvl_max.clamp(min_lvl, 99);
    let mut rng = ShopRng::new(seed);
    let mut offers: Vec<(ShopRolledOfferView, Item)> = Vec::new();

    let needs_equip_bases = matches!(
        quality,
        ItemQualityKind::QualityMagic | ItemQualityKind::QualityRare
    );
    let equip_bases: Vec<&str> = if needs_equip_bases {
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
    } else {
        Vec::new()
    };

    let mut push_rolled = |rng: &mut ShopRng,
                           mut spec: ManufactureItemSpec,
                           automagic_candidates: &[i32],
                           ilvl: i32,
                           offer_idx: usize|
     -> bool {
        let item_seed = (rng.next_u64() as u32) ^ (offer_idx as u32).wrapping_mul(0x9E37_79B9);
        let Ok(item) = manufacture_rolled_shop_item(&mut spec, item_seed, automagic_candidates)
        else {
            return false;
        };
        let trimmed_code = item.code.trim().to_string();
        let en = format_item(&item, "en", 0, ilvl as u8);
        let ko = format_item(&item, "ko", 0, ilvl as u8);
        let (w, h) = get_item_size(&trimmed_code);
        let width = i32::from(w.max(1));
        let height = i32::from(h.max(1));
        if crate::projection::ShopGridSpecView::DEFAULT
            .validate_footprint(width, height)
            .is_err()
        {
            return false;
        }
        let quality = if item.is_compact && item.header.quality.is_none() && !item.header.is_runeword {
        ItemQualityKind::QualityNormal
    } else {
        ItemQualityKind::from_item(item.header.quality, item.header.is_runeword)
    };
        let category = shop_category_for_code(&trimmed_code).to_string();
        let image_url = resolve_item_image_url(&item);

        let affix_names: Vec<String> = build_item_affix_slots(&item)
            .into_iter()
            .filter_map(|slot| slot.affix_name)
            .collect();
        let summary = if affix_names.is_empty() {
            format!("iLvl {ilvl} · {trimmed_code}")
        } else {
            format!("iLvl {ilvl} · {}", affix_names.join(" + "))
        };

        let offer = ShopRolledOfferView {
            offer_id: format!("roll:{seed:x}:{offer_idx}"),
            code: trimmed_code,
            name_en: en.name,
            name_ko: ko.name,
            quality,
            category,
            item_level: ilvl,
            width,
            height,
            image_url,
            summary,
            properties: en.properties,
            properties_ko: ko.properties,
        };
        offers.push((offer, item));
        true
    };

    let mut offer_idx = 0usize;

    match quality {
        ItemQualityKind::QualityMagic => {
            // 1. Magic offers (10)
            let mut magic_count = 0usize;
            for _ in 0..40 {
                if magic_count >= 10 {
                    break;
                }
                let Some(&code) = rng.pick(&equip_bases) else { break };
                let ilvl = rng.gen_range(min_lvl as usize, max_lvl as usize) as i32;
                let alvl = compute_item_affix_level(code, ilvl).clamp(1, 99) as u8;
                let mut used_groups = HashSet::new();
                let want_prefix = rng.gen_range(0, 2) > 0;
                let want_suffix = !want_prefix || rng.gen_range(0, 2) > 0;
                let prefix_id = if want_prefix {
                    pick_eligible_affix_ids(&mut rng, code, alvl, "prefix", false, 1, &mut used_groups)
                        .into_iter()
                        .next()
                } else {
                    None
                };
                let suffix_id = if want_suffix {
                    pick_eligible_affix_ids(&mut rng, code, alvl, "suffix", false, 1, &mut used_groups)
                        .into_iter()
                        .next()
                } else {
                    None
                };
                if prefix_id.is_none() && suffix_id.is_none() {
                    continue;
                }
                let staffmods = roll_eligible_staffmods(&mut rng, code, ilvl);
                let automagic_candidates =
                    roll_eligible_automagic_row_candidates(&mut rng, code, alvl, false);
                let spec = ManufactureItemSpec {
                    code: code.to_string(),
                    kind: ManufactureKind::ManufactureMagic { prefix_id, suffix_id },
                    roll: if rng.gen_range(0, 1) == 0 {
                        ManufactureRollPolicy::RollMinimum
                    } else {
                        ManufactureRollPolicy::RollMaximum
                    },
                    item_level: Some(ilvl),
                    ethereal: false,
                    sockets: None,
                    quantity: None,
                    staffmods,
                    automagic_row_id: None,
                    graphics: None,
                };
                if push_rolled(&mut rng, spec, &automagic_candidates, ilvl, offer_idx) {
                    offer_idx += 1;
                    magic_count += 1;
                }
            }
        }
        ItemQualityKind::QualityRare => {
            // 2. Rare offers (10)
            let mut rare_count = 0usize;
            for _ in 0..40 {
                if rare_count >= 10 {
                    break;
                }
                let Some(&code) = rng.pick(&equip_bases) else { break };
                let ilvl = rng.gen_range(min_lvl as usize, max_lvl as usize) as i32;
                let alvl = compute_item_affix_level(code, ilvl).clamp(1, 99) as u8;
                let mut used_groups = HashSet::new();
                let p_cnt = rng.gen_range(1, 3);
                let s_cnt = rng.gen_range(1, 3);
                let prefix_ids = pick_eligible_affix_ids(&mut rng, code, alvl, "prefix", true, p_cnt, &mut used_groups);
                let suffix_ids = pick_eligible_affix_ids(&mut rng, code, alvl, "suffix", true, s_cnt, &mut used_groups);
                if prefix_ids.is_empty() && suffix_ids.is_empty() {
                    continue;
                }
                let staffmods = roll_eligible_staffmods(&mut rng, code, ilvl);
                let automagic_candidates =
                    roll_eligible_automagic_row_candidates(&mut rng, code, alvl, true);
                let spec = ManufactureItemSpec {
                    code: code.to_string(),
                    kind: ManufactureKind::ManufactureRare { prefix_ids, suffix_ids },
                    roll: if rng.gen_range(0, 1) == 0 {
                        ManufactureRollPolicy::RollMinimum
                    } else {
                        ManufactureRollPolicy::RollMaximum
                    },
                    item_level: Some(ilvl),
                    ethereal: false,
                    sockets: None,
                    quantity: None,
                    staffmods,
                    automagic_row_id: None,
                    graphics: None,
                };
                if push_rolled(&mut rng, spec, &automagic_candidates, ilvl, offer_idx) {
                    offer_idx += 1;
                    rare_count += 1;
                }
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
                let spec = ManufactureItemSpec {
                    code: code.to_string(),
                    kind: ManufactureKind::ManufactureCrafted {
                        recipe_id: recipe.id as i32,
                        prefix_ids,
                        suffix_ids,
                    },
                    roll: if rng.gen_range(0, 1) == 0 {
                        ManufactureRollPolicy::RollMinimum
                    } else {
                        ManufactureRollPolicy::RollMaximum
                    },
                    item_level: Some(ilvl),
                    ethereal: false,
                    sockets: None,
                    quantity: None,
                    staffmods: Vec::new(),
                    automagic_row_id: None,
                    graphics: None,
                };
                if push_rolled(&mut rng, spec, &automagic_candidates, ilvl, offer_idx) {
                    offer_idx += 1;
                }
            }
        }
        ItemQualityKind::QualitySet => {
            // 4a. Set offers (6)
            let set_pool: Vec<_> = SET_CREATION_TEMPLATES.iter().collect();
            let mut set_count = 0usize;
            for _ in 0..20 {
                if set_count >= 6 {
                    break;
                }
                let Some(s) = rng.pick(&set_pool) else { break };
                let ilvl = rng.gen_range(min_lvl as usize, max_lvl as usize) as i32;
                let spec = ManufactureItemSpec {
                    code: String::new(),
                    kind: ManufactureKind::ManufactureSet { set_item_id: s.id as i32 },
                    roll: if rng.gen_range(0, 1) == 0 {
                        ManufactureRollPolicy::RollMinimum
                    } else {
                        ManufactureRollPolicy::RollMaximum
                    },
                    item_level: Some(ilvl),
                    ethereal: false,
                    sockets: None,
                    quantity: None,
                    staffmods: Vec::new(),
                    automagic_row_id: None,
                    graphics: None,
                };
                if push_rolled(&mut rng, spec, &[], ilvl, offer_idx) {
                    offer_idx += 1;
                    set_count += 1;
                }
            }
        }
        ItemQualityKind::QualityUnique => {
            // 4b. Unique offers (10)
            let uniq_pool: Vec<_> = UNIQUE_CREATION_TEMPLATES.iter().collect();
            let mut uniq_count = 0usize;
            for _ in 0..30 {
                if uniq_count >= 10 {
                    break;
                }
                let Some(u) = rng.pick(&uniq_pool) else { break };
                let ilvl = rng.gen_range(min_lvl as usize, max_lvl as usize) as i32;
                let spec = ManufactureItemSpec {
                    code: String::new(),
                    kind: ManufactureKind::ManufactureUnique { unique_id: u.id as i32 },
                    roll: if rng.gen_range(0, 1) == 0 {
                        ManufactureRollPolicy::RollMinimum
                    } else {
                        ManufactureRollPolicy::RollMaximum
                    },
                    item_level: Some(ilvl),
                    ethereal: false,
                    sockets: None,
                    quantity: None,
                    staffmods: Vec::new(),
                    automagic_row_id: None,
                    graphics: None,
                };
                if push_rolled(&mut rng, spec, &[], ilvl, offer_idx) {
                    offer_idx += 1;
                    uniq_count += 1;
                }
            }
        }
        _ => {}
    }

    offers
}

/// Generates a fresh, level-distributed batch of Shop offers across all rollable qualities (without Runewords).
pub fn roll_shop_offers(seed: u64, ilvl_min: i32, ilvl_max: i32) -> Vec<(ShopRolledOfferView, Item)> {
    const ROLL_QUALITIES: [ItemQualityKind; 4] = [
        ItemQualityKind::QualityMagic,
        ItemQualityKind::QualityRare,
        ItemQualityKind::QualityCrafted,
        ItemQualityKind::QualityUnique,
    ];
    let mut all = Vec::new();
    for (idx, &q) in ROLL_QUALITIES.iter().enumerate() {
        let sub_seed = seed ^ ((idx as u64).wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        all.extend(roll_shop_offers_for_quality(sub_seed, ilvl_min, ilvl_max, q));
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
