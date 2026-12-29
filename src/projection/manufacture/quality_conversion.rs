//! Quality conversion targets, item reconstruction and preservation of saved state.

use super::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy, affix_err_to_rejection,
    compute_item_max_sockets, deterministic_affix_pair, manufacture_v3_item, spawn_rejection,
    sync_item_legacy_mirrors, v3_plain_base, with_plain_physical_fields,
};
use crate::data::DataRepository;
use crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES;
use crate::domain::item::affix_catalog::matching_crafted_recipes;
use crate::domain::item::builder::{PROPERTY_TERMINATOR_ID, property_terminator};
use crate::domain::item::stream::{ItemContainer, ItemStreamDialect};
use crate::domain::item::{Item, ItemEditorExt, ItemQuality, type_hierarchy};
use crate::domain::stats::{ItemProperty, fits_unsigned_save_field};
use crate::engine::durability::{effective_maximum_at_base, is_active_indestructible_property};
use crate::engine::is_explicit_v105;
use crate::item::HuffmanTree;
use crate::projection::{self, ActionRejection, ItemQualityKind, RejectionCode};

enum QualityTargets {
    Standard(Vec<ItemQualityKind>),
    Charm,
    Jewel,
}

impl QualityTargets {
    fn for_mode(&self, free: bool) -> &[ItemQualityKind] {
        use ItemQualityKind::*;

        match self {
            Self::Standard(targets) => targets,
            Self::Charm | Self::Jewel if free => &[
                QualityNormal,
                QualityMagic,
                QualityRare,
                QualityCrafted,
                QualityUnique,
            ],
            Self::Charm => &[QualityMagic, QualityUnique],
            Self::Jewel => &[QualityMagic, QualityRare, QualityUnique],
        }
    }

    fn into_vec(self, free: bool) -> Vec<ItemQualityKind> {
        match self {
            Self::Standard(targets) => targets,
            _ => self.for_mode(free).to_vec(),
        }
    }
}

fn quality_targets(item: &Item, policy: projection::ItemEditPolicy) -> QualityTargets {
    if policy != projection::ItemEditPolicy::Editable {
        return QualityTargets::Standard(Vec::new());
    }
    if item.header.is_compact || item.header.is_runeword {
        return QualityTargets::Standard(Vec::new());
    }
    let current = ItemQualityKind::from_item(item.header.quality, item.header.is_runeword);
    if !matches!(
        current,
        ItemQualityKind::QualityLow
            | ItemQualityKind::QualityNormal
            | ItemQualityKind::QualitySuperior
            | ItemQualityKind::QualityMagic
            | ItemQualityKind::QualityRare
            | ItemQualityKind::QualityCrafted
            | ItemQualityKind::QualityUnique
            | ItemQualityKind::QualitySet
    ) {
        return QualityTargets::Standard(Vec::new());
    }

    let base = item.code.trim();
    let types = type_hierarchy::get_all_item_types(base);
    if types
        .iter()
        .any(|t| matches!(*t, "char" | "scha" | "mcha" | "lcha"))
    {
        return QualityTargets::Charm;
    }
    if types.contains(&"jewl") {
        return QualityTargets::Jewel;
    }
    let is_gear = types.iter().any(|t| *t == "weap" || *t == "armo");

    let mut targets = Vec::new();
    if is_gear && !item.is_ethereal {
        targets.push(ItemQualityKind::QualityLow);
    }
    targets.push(ItemQualityKind::QualityNormal);
    if is_gear && !item.is_ethereal {
        targets.push(ItemQualityKind::QualitySuperior);
    }
    targets.push(ItemQualityKind::QualityMagic);
    targets.push(ItemQualityKind::QualityRare);

    if matching_crafted_recipes(base, &types).next().is_some() {
        targets.push(ItemQualityKind::QualityCrafted);
    }
    targets.push(ItemQualityKind::QualityUnique);
    QualityTargets::Standard(targets)
}

pub(in crate::projection) fn card_quality_targets(
    item: &Item,
    policy: projection::ItemEditPolicy,
) -> (Vec<ItemQualityKind>, Vec<ItemQualityKind>) {
    let targets = quality_targets(item, policy);
    (targets.for_mode(false).to_vec(), targets.into_vec(true))
}

/// Computes the allowed quality conversion targets for an editable white item.
pub fn allowed_white_quality_targets(
    item: &Item,
    policy: projection::ItemEditPolicy,
) -> Vec<ItemQualityKind> {
    quality_targets(item, policy).into_vec(false)
}

/// Returns quality conversion targets permitted when Free mode is enabled for the quality field.
/// For charms (`cm1`/`cm2`/`cm3`) and jewels (`jew`), expands targets to include out-of-game
/// `Normal`, `Rare`, and `Crafted` layouts supported by the V3 serializer.
pub fn allowed_free_quality_targets(
    item: &Item,
    policy: projection::ItemEditPolicy,
) -> Vec<ItemQualityKind> {
    quality_targets(item, policy).into_vec(true)
}

fn conversion_saved_id(item: &Item, item_level: u8, item_index: i32) -> u32 {
    item.header
        .id
        .unwrap_or_else(|| u32::from(item_level).wrapping_add(item_index.max(0) as u32))
}

fn preserve_conversion_placement_and_children(source: &Item, converted: &mut Item) {
    converted.header.x = source.header.x;
    converted.header.y = source.header.y;
    converted.header.page = source.header.page;
    converted.header.location = source.header.location;
    converted.header.mode = source.header.mode;
    converted.body.x = source.body.x;
    converted.body.y = source.body.y;
    converted.body.page = source.body.page;
    converted.body.location = source.body.location;
    converted.body.mode = source.body.mode;
    if let Some(aux) = converted.body.d2r_v3_auxiliary.as_mut() {
        aux.stored_in = source
            .body
            .d2r_v3_auxiliary
            .as_ref()
            .and_then(|a| a.stored_in);
        aux.alignment_padding = None;
    }
    converted.socketed_items = source.socketed_items.clone();
}

fn preserve_conversion_wear(source: &Item, converted: &mut Item) -> Result<(), ActionRejection> {
    let (Some(source_base @ 1..), Some(current), Some(target_base @ 1..)) = (
        source.body.max_durability,
        source.body.current_durability,
        converted.body.max_durability,
    ) else {
        return Ok(());
    };
    if !is_explicit_v105(source)
        || converted.properties.iter().any(is_active_indestructible_property)
    {
        return Ok(());
    }

    let unresolved = |message| {
        ActionRejection::new(
            RejectionCode::RejectionInvalidPlacement,
            "quality_conversion_durability_unresolved",
            message,
        )
        .with_target("durability")
    };
    if ItemStreamDialect::D2rV3.placement(source).container == ItemContainer::Equipment
        && source.set_attributes.iter().flatten().any(|row| matches!(row.stat_id, 73 | 75))
    {
        return Err(unresolved("Unequip the item to resolve its durability without active set bonuses."));
    }
    let source_maximum = effective_maximum_at_base(source, source_base, 0)
        .map_err(|err| unresolved(err.message()))?;
    let target_maximum = effective_maximum_at_base(converted, target_base, 0)
        .map_err(|err| unresolved(err.message()))?;
    let current = if current == 0 || source_maximum == target_maximum {
        Some(current)
    } else {
        source_maximum.checked_sub(current).and_then(|wear| target_maximum.checked_sub(wear))
    };
    let current = current.filter(|&value| fits_unsigned_save_field(72, value)).ok_or_else(|| {
        ActionRejection::new(
            RejectionCode::RejectionStatOutOfRange,
            "quality_conversion_wear_out_of_range",
            "The new quality cannot represent the item's existing wear.",
        )
        .with_target("durability")
    })?;
    converted.set_durability(Some(current), Some(target_base));
    Ok(())
}

/// Converts a white (`Low`, `Normal`, `Superior`) or existing `Unique` item into
/// a Unique item using the selected `unique_id`.
/// In Legit mode (`allow_any_base == false`), `unique_id`'s template base code
/// must match the item's current base code. In Free mode (`allow_any_base == true`),
/// any constructible unique template may be applied while keeping the item's base.
pub fn convert_item_to_unique(
    item: &Item,
    unique_id: i32,
    allow_any_base: bool,
    item_index: i32,
) -> Result<Item, ActionRejection> {
    let policy = projection::item_edit_policy(item);
    if policy != projection::ItemEditPolicy::Editable
        || item.is_compact
        || item.header.is_compact
        || item.header.is_runeword
    {
        return Err(ActionRejection::new(
            RejectionCode::RejectionInvalidPlacement,
            "unique_conversion_unsupported",
            format!("Item #{item_index} cannot be converted to Unique."),
        )
        .with_target("quality"));
    }

    let current = ItemQualityKind::from_item(item.header.quality, item.header.is_runeword);
    if !matches!(
        current,
        ItemQualityKind::QualityLow
            | ItemQualityKind::QualityNormal
            | ItemQualityKind::QualitySuperior
            | ItemQualityKind::QualityMagic
            | ItemQualityKind::QualityRare
            | ItemQualityKind::QualityCrafted
            | ItemQualityKind::QualityUnique
            | ItemQualityKind::QualitySet
    ) {
        return Err(ActionRejection::new(
            RejectionCode::RejectionInvalidPlacement,
            "unique_conversion_unsupported",
            format!(
                "Item #{item_index} with quality {:?} cannot be converted to Unique.",
                current
            ),
        )
        .with_target("quality"));
    }

    let uid_u32 = u32::try_from(unique_id).map_err(|_| {
        spawn_rejection(
            "unknown_unique_template",
            format!("Unique ID {unique_id} is invalid."),
            "quality",
        )
    })?;
    let uid = u16::try_from(uid_u32).map_err(|_| {
        spawn_rejection(
            "unknown_unique_template",
            format!("Unique ID {unique_id} is out of range."),
            "quality",
        )
    })?;

    let tmpl = UNIQUE_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == uid_u32)
        .ok_or_else(|| {
            spawn_rejection(
                "unknown_unique_template",
                format!("Unique ID {unique_id} not found in construction catalog."),
                "quality",
            )
        })?;
    let base = item.code.trim();
    if !allow_any_base && tmpl.code.trim() != base {
        return Err(ActionRejection::new(
            RejectionCode::RejectionInvalidPlacement,
            "unique_base_mismatch",
            format!(
                "Unique #{} requires base '{}', but item #{item_index} has base '{base}'. Enable Free mode to override.",
                unique_id,
                tmpl.code.trim()
            ),
        )
        .with_target("quality"));
    }

    let item_level = item.level.unwrap_or(85).clamp(1, 99);
    let saved_id = conversion_saved_id(item, item_level, item_index);
    let roll = ManufactureRollPolicy::RollMinimum.to_affix_roll();
    let template = DataRepository::get_item_template(base).ok_or_else(|| {
        spawn_rejection(
            "unknown_base_code",
            format!("Unknown base item code '{base}'."),
            "quality",
        )
    })?;
    let make_base_builder = || {
        with_plain_physical_fields(
            v3_plain_base(base, saved_id, item_level),
            template,
            item.is_ethereal,
            item.quantity,
            "quality",
        )
    };
    let mut converted = match make_base_builder()?
        .generated_unique_template_with_base_policy(uid, &roll, allow_any_base)
    {
        Ok(b) => b.build(),
        Err(affix_err) => {
            if let Some(u_entry) = crate::data::unique_items::UNIQUE_ITEMS
                .iter()
                .find(|u| u.id == uid_u32)
            {
                let mut props: Vec<ItemProperty> = u_entry
                    .stats
                    .iter()
                    .filter_map(|sr| {
                        let sc = crate::data::stat_costs::STAT_COSTS
                            .iter()
                            .find(|s| s.id == sr.stat_id)?;
                        let raw_val = if sr.max >= sr.min { sr.min } else { sr.max };
                        let effective_val =
                            if sc.save_param_bits == 0 && raw_val == 0 && sr.param > 0 {
                                sr.param as i32
                            } else {
                                raw_val
                            };
                        let effective_param = if sc.save_param_bits == 0 { 0 } else { sr.param };
                        projection::shop_make_property(sr.stat_id, effective_val, effective_param)
                    })
                    .collect();
                props.sort_by_key(|p| p.stat_id);
                props.push(property_terminator());
                make_base_builder()?
                    .quality(ItemQuality::Unique)
                    .unique_or_set_id(Some(uid))
                    .magic_affixes(None, None)
                    .rare_affixes(Default::default())
                    .quality_subtype(None)
                    .properties(props)
                    .properties_complete(true)
                    .build()
            } else {
                return Err(affix_err_to_rejection(affix_err, "quality"));
            }
        }
    };
    let template_sockets = converted.sockets.unwrap_or(0);
    let carried_sockets = item.sockets.unwrap_or(0);
    let max_sock = compute_item_max_sockets(&converted).max(0) as u8;
    let effective_sockets = template_sockets.max(carried_sockets).min(max_sock);
    if item.socketed_items.len() > effective_sockets as usize {
        return Err(ActionRejection::new(
            RejectionCode::RejectionInvalidPlacement,
            "unique_conversion_socket_capacity_exceeded",
            format!(
                "Item #{item_index} has {} socketed children, exceeding max capacity {effective_sockets}.",
                item.socketed_items.len()
            ),
        )
        .with_target("sockets"));
    }
    if effective_sockets > 0 {
        converted.edit().set_sockets(effective_sockets).commit();
    }

    converted.set_id(Some(saved_id));
    converted.has_multiple_graphics = item.multi_graphics_bits.is_some();
    converted.multi_graphics_bits = item.multi_graphics_bits;
    preserve_conversion_placement_and_children(item, &mut converted);
    converted.sync_socket_payload();
    sync_item_legacy_mirrors(&mut converted);
    preserve_conversion_wear(item, &mut converted)?;

    let huffman = HuffmanTree::new();
    converted.to_bits_d2r_v3(&huffman).map_err(|e| {
        ActionRejection::new(
            RejectionCode::RejectionOpaqueBitstreamViolation,
            "v3_unique_conversion_serialize_rejected",
            format!("Unique conversion rejected by V3 serializer: {e}"),
        )
        .with_target("quality")
    })?;

    Ok(converted)
}

/// Converts a white (`Low`, `Normal`, `Superior`) item into another white,
/// `Magic`, `Rare`, or `Crafted` item while preserving base, ilvl, ethereal,
/// sockets, socketed children, and container coordinates.
pub fn convert_white_item_quality(
    item: &Item,
    target_quality: ItemQualityKind,
    allow_free_quality: bool,
    item_index: i32,
) -> Result<Item, ActionRejection> {
    convert_item_quality(item, target_quality, false, allow_free_quality, item_index)
}

/// Converts an editable item into `Low`, `Normal`, `Superior`, `Magic`, `Rare`, or `Crafted`,
/// retaining its saved ID.
/// When `preserve_options` is `true` (Lossless), retains existing properties (turning
/// dropped affix/unique stats into Custom stats) and carries over compatible affixes
/// between `Magic`, `Rare`, and `Crafted`.
/// When `allow_free_quality` is `true`, permits out-of-game accessory qualities (`Normal`,
/// `Rare`, `Crafted` on charms/jewels) without a crafted recipe.
pub fn convert_item_quality(
    item: &Item,
    target_quality: ItemQualityKind,
    preserve_options: bool,
    allow_free_quality: bool,
    item_index: i32,
) -> Result<Item, ActionRejection> {
    let policy = projection::item_edit_policy(item);
    let targets = quality_targets(item, policy);
    if !targets.for_mode(allow_free_quality).contains(&target_quality) {
        let free_hint = if !allow_free_quality && targets.for_mode(true).contains(&target_quality) {
            " Enable Free mode to override."
        } else {
            ""
        };
        return Err(ActionRejection::new(
            RejectionCode::RejectionInvalidPlacement,
            "quality_conversion_unsupported",
            format!(
                "Item #{item_index} cannot be converted to {:?}.{free_hint}",
                target_quality
            ),
        )
        .with_target("quality"));
    }

    let current = ItemQualityKind::from_item(item.header.quality, item.header.is_runeword);
    if current == target_quality {
        return Ok(item.clone());
    }

    let base = item.code.trim();
    let mut override_crafted_quality = false;

    let kind = match target_quality {
        ItemQualityKind::QualityLow => ManufactureKind::ManufactureLowQuality { subtype: 0 },
        ItemQualityKind::QualityNormal => ManufactureKind::ManufactureNormal,
        ItemQualityKind::QualitySuperior => ManufactureKind::ManufactureSuperior { subtype: 2 },
        ItemQualityKind::QualityMagic => {
            let (prefixes, suffixes) = deterministic_affix_pair(base, false);
            ManufactureKind::ManufactureMagic {
                prefix_id: prefixes.first().copied(),
                suffix_id: suffixes.first().copied(),
            }
        }
        ItemQualityKind::QualityRare => {
            let (prefix_ids, suffix_ids) = deterministic_affix_pair(base, true);
            ManufactureKind::ManufactureRare {
                prefix_ids,
                suffix_ids,
            }
        }
        ItemQualityKind::QualityCrafted => {
            let types = type_hierarchy::get_all_item_types(base);
            if let Some(recipe) = matching_crafted_recipes(base, &types).next() {
                let (prefix_ids, suffix_ids) = deterministic_affix_pair(base, true);
                ManufactureKind::ManufactureCrafted {
                    recipe_id: recipe.id as i32,
                    prefix_ids,
                    suffix_ids,
                }
            } else if allow_free_quality {
                let (prefix_ids, suffix_ids) = deterministic_affix_pair(base, true);
                override_crafted_quality = true;
                ManufactureKind::ManufactureRare {
                    prefix_ids,
                    suffix_ids,
                }
            } else {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "quality_conversion_unsupported",
                    format!("No crafted recipe supports item base '{base}'."),
                )
                .with_target("quality"));
            }
        }
        _ => {
            return Err(ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "quality_conversion_unsupported",
                format!(
                    "Item #{item_index} cannot be converted to {:?}.",
                    target_quality
                ),
            )
            .with_target("quality"));
        }
    };

    let item_level = item.level.unwrap_or(85);
    let spec = ManufactureItemSpec {
        code: base.to_string(),
        kind,
        item_level: Some(i32::from(item_level).clamp(1, 99)),
        ethereal: item.is_ethereal,
        sockets: item.sockets.filter(|&s| s > 0).map(i32::from),
        quantity: item.quantity.map(|q| q as i32),
        staffmods: Vec::new(),
        automagic_row_id: None,
        graphics: item.multi_graphics_bits.map(i32::from),
        roll: ManufactureRollPolicy::RollMinimum,
    };

    let saved_id = conversion_saved_id(item, item_level, item_index);
    let mut converted = manufacture_v3_item(&spec, saved_id)?;
    if override_crafted_quality {
        converted.header.quality = Some(ItemQuality::Crafted);
    }
    preserve_conversion_placement_and_children(item, &mut converted);
    if preserve_options {
        match target_quality {
            ItemQualityKind::QualityMagic => {
                converted.magic_prefix = Some(0);
                converted.magic_suffix = Some(0);
            }
            ItemQualityKind::QualityRare | ItemQualityKind::QualityCrafted => {
                converted.rare_affixes = [None; 6];
                if item.rare_name_1.is_some() && item.rare_name_2.is_some() {
                    converted.rare_name_1 = item.rare_name_1;
                    converted.rare_name_2 = item.rare_name_2;
                }
            }
            _ => {}
        }
        let mut kept: Vec<ItemProperty> = item
            .stats
            .properties
            .iter()
            .filter(|p| p.stat_id != PROPERTY_TERMINATOR_ID)
            .cloned()
            .collect();
        kept.push(property_terminator());
        converted.properties = kept.clone();
        converted.stats.properties = kept;
    }
    converted.sync_socket_payload();
    sync_item_legacy_mirrors(&mut converted);
    preserve_conversion_wear(item, &mut converted)?;

    let huffman = HuffmanTree::new();
    converted.to_bits_d2r_v3(&huffman).map_err(|e| {
        ActionRejection::new(
            RejectionCode::RejectionOpaqueBitstreamViolation,
            "v3_quality_conversion_serialize_rejected",
            format!("Quality conversion rejected by V3 serializer: {e}"),
        )
        .with_target("quality")
    })?;

    Ok(converted)
}
