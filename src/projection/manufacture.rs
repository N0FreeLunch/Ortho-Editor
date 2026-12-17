//! Source-free D2R v3 item manufacturing and Shop catalog builders.
//!
//! All item construction routes exclusively through `ItemBuilder::generated_*`
//! and `ItemEditorExt`, validating serialized V3 bitstreams via
//! `Item::to_bits_d2r_v3` with zero bit-cache replay and propagating any backend
//! rejection verbatim as `ActionRejection`.

use std::collections::{BTreeMap, HashSet};

use elm_rs::{Elm, ElmDecode, ElmEncode};
use serde::{Deserialize, Serialize};

use crate::data::DataRepository;
use crate::data::affix_construction::{
    AFFIX_CREATION_DEFINITIONS, AFFIX_CREATION_REJECTIONS, AffixCreationModifier, AffixCreationStat,
};
use crate::data::affix_creation_policy as policy;
use crate::data::automagic_construction::AUTOMAGIC_CREATION_EFFECTS;
use crate::data::crafted_construction::CRAFTED_CREATION_TEMPLATES;
use crate::data::generated::layout_policy::D2rV3ItemHeaderFlags;
use crate::data::intrinsics::{AUTO_MAGIC_SOURCES, ITEM_INTRINSIC_SOURCES};
use crate::data::item_codes::ItemTemplate;
use crate::data::item_specs::get_base_item_spec;
use crate::data::rare_names::{RARE_PREFIXES, RARE_SUFFIXES};
use crate::data::runeword_construction::RUNEWORD_CREATION_TEMPLATES;
use crate::data::set_construction::SET_CREATION_TEMPLATES;
use crate::data::skills::SKILLS;
use crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES;
use crate::domain::item::builder::{
    AffixChoice, AffixDamageGroup, AffixGenerationError, AffixRoll, FlatDamageAffix,
    LowQualityDurability, LowQualityPhysicalFields, PROPERTY_TERMINATOR_ID, SetTemplateRoll,
    StaffmodChoice, SuperiorPhysicalRoll, property_terminator,
};
use crate::domain::item::entity::D2rV3AuxiliaryData;
use crate::domain::item::stream::{ItemContainer, ItemStreamDialect};
use crate::domain::item::{
    Item, ItemBuilder, ItemEditorExt, ItemHeader, ItemQuality, socket_policy, type_hierarchy,
};
use crate::domain::stats::{ItemProperty, fits_unsigned_save_field};
use crate::domain::stats::semantics::{
    CHARGED_SKILL_STAT_ID, decode_skill_charges_value, decode_skill_param,
};
use crate::engine::formatter::format_item;
use crate::engine::{durability::effective_maximum_at_base, is_explicit_v105};
use crate::inventory::get_item_size;
use crate::item::HuffmanTree;
use crate::localization::{get_loc, get_loc_optional, strip_d2_color_codes};

use super::{
    ActionRejection, AffixCatalogEntryView, ItemAffixSlotView, ItemQualityKind,
    RareNameCatalogEntryView, RejectionCode, RuneCatalogEntryView,
    ShopCatalogItemView, ShopRolledOfferView, SuggestedRecovery, compute_item_affix_level,
    insert_property_before_terminator,
    projection_image_catalogs, resolve_item_image_url, shop_category_for_code,
    shop_is_compact_code, stat_value_bounds,
};

/// Deterministic roll selection when generating item properties from source templates.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode,
)]
pub enum ManufactureRollPolicy {
    #[default]
    RollMinimum,
    RollMaximum,
    /// Complete source modifier slot/value pairs for the Unique template.
    RollUnique {
        values: Vec<(u32, i32)>,
    },
    /// Complete primary and five ordered item-owned Set bonus source lists.
    RollSet {
        primary: Vec<(u32, i32)>,
        bonuses: Vec<Vec<(u32, i32)>>,
    },
    /// Complete source modifier slot/value pairs for the Runeword template.
    RollRuneword {
        values: Vec<(u32, i32)>,
    },
    /// Complete Crafted recipe fixed-effect rolls plus optional per-affix rolls.
    RollCrafted {
        fixed: Vec<(u32, i32)>,
        maximum: bool,
        slots: Vec<ManufactureAffixRoll>,
    },
    /// Complete source modifier slot/value pairs for the Superior subtype (1 or 2 slots).
    RollSuperior {
        values: Vec<(u32, i32)>,
    },
    /// Affix slot followed by complete (source modifier slot, value) pairs.
    RollAffixes {
        maximum: bool,
        slots: Vec<ManufactureAffixRoll>,
    },
}

impl ManufactureRollPolicy {
    fn to_affix_roll(&self) -> AffixRoll {
        match self {
            Self::RollMinimum => AffixRoll::Minimum,
            Self::RollMaximum => AffixRoll::Maximum,
            Self::RollUnique { .. }
            | Self::RollSet { .. }
            | Self::RollRuneword { .. }
            | Self::RollSuperior { .. } => AffixRoll::Minimum,
            Self::RollCrafted { maximum: true, .. } | Self::RollAffixes { maximum: true, .. } => {
                AffixRoll::Maximum
            }
            Self::RollCrafted { maximum: false, .. } | Self::RollAffixes { maximum: false, .. } => {
                AffixRoll::Minimum
            }
        }
    }

    fn selected_roll(&self, slot: u32) -> AffixRoll {
        let slots = match self {
            Self::RollAffixes { slots, .. } | Self::RollCrafted { slots, .. } => slots,
            _ => return self.to_affix_roll(),
        };
        if let Some(selection) = slots.iter().find(|selection| selection.slot == slot) {
            return AffixRoll::Values(selection.values.clone());
        }
        self.to_affix_roll()
    }

    fn selected_crafted_fixed_roll(&self) -> AffixRoll {
        match self {
            Self::RollCrafted { fixed, .. } => AffixRoll::Values(fixed.clone()),
            _ => self.to_affix_roll(),
        }
    }

    fn selected_superior_roll(&self) -> AffixRoll {
        match self {
            Self::RollSuperior { values } => AffixRoll::Values(values.clone()),
            _ => self.to_affix_roll(),
        }
    }

    fn selected_set_roll(&self) -> Result<SetTemplateRoll, ActionRejection> {
        if let Self::RollSet { primary, bonuses } = self {
            let bonuses = bonuses
                .iter()
                .cloned()
                .map(AffixRoll::Values)
                .collect::<Vec<_>>()
                .try_into()
                .map_err(|_| {
                    spawn_rejection(
                        "set_roll_list_count",
                        "Explicit Set rolls require exactly five ordered bonus lists.",
                        "manufacture_set",
                    )
                })?;
            return Ok(SetTemplateRoll {
                primary: AffixRoll::Values(primary.clone()),
                bonuses,
            });
        }
        let roll = self.to_affix_roll();
        Ok(SetTemplateRoll {
            primary: roll.clone(),
            bonuses: std::array::from_fn(|_| roll.clone()),
        })
    }
    fn validate_selection(&self, kind: &ManufactureKind) -> Result<(), ActionRejection> {
        if matches!(self, Self::RollSet { .. })
            && !matches!(kind, ManufactureKind::ManufactureSet { .. })
        {
            return Err(spawn_rejection(
                "set_roll_quality",
                "Explicit Set rolls require a Set template.",
                "manufacture_set",
            ));
        }
        if matches!(self, Self::RollUnique { .. })
            && !matches!(kind, ManufactureKind::ManufactureUnique { .. })
        {
            return Err(spawn_rejection(
                "unique_roll_quality",
                "Explicit Unique rolls require a Unique template.",
                "manufacture_unique",
            ));
        }
        if matches!(self, Self::RollRuneword { .. })
            && !matches!(kind, ManufactureKind::ManufactureRuneword { .. })
        {
            return Err(spawn_rejection(
                "runeword_roll_quality",
                "Explicit Runeword rolls require a Runeword template.",
                "manufacture_runeword",
            ));
        }
        if matches!(self, Self::RollCrafted { .. })
            && !matches!(kind, ManufactureKind::ManufactureCrafted { .. })
        {
            return Err(spawn_rejection(
                "crafted_roll_quality",
                "Explicit Crafted rolls require Crafted quality.",
                "manufacture_crafted",
            ));
        }
        if matches!(self, Self::RollSuperior { .. })
            && !matches!(kind, ManufactureKind::ManufactureSuperior { .. })
        {
            return Err(spawn_rejection(
                "superior_roll_quality",
                "Explicit Superior rolls require Superior quality.",
                "manufacture_superior",
            ));
        }
        let slots = match self {
            Self::RollAffixes { slots, .. } | Self::RollCrafted { slots, .. } => slots,
            _ => return Ok(()),
        };
        let selected: Vec<u32> = match kind {
            ManufactureKind::ManufactureMagic { prefix_id, suffix_id } => {
                [prefix_id.is_some(), suffix_id.is_some()]
                    .into_iter().enumerate()
                    .filter_map(|(i, exists)| exists.then_some(i as u32)).collect()
            }
            ManufactureKind::ManufactureRare { prefix_ids, suffix_ids }
            | ManufactureKind::ManufactureCrafted { prefix_ids, suffix_ids, .. } => {
                (0..prefix_ids.len()).map(|i| (i * 2) as u32)
                    .chain((0..suffix_ids.len()).map(|i| (i * 2 + 1) as u32)).collect()
            }
            _ => return Err(spawn_rejection("affix_roll_quality",
                "Explicit affix rolls require Magic, Rare or Crafted quality.", "manufacture_affixes")),
        };
        let mut seen = HashSet::new();
        if slots.iter().any(|selection| !selected.contains(&selection.slot) || !seen.insert(selection.slot)) {
            return Err(spawn_rejection("invalid_affix_roll_slots",
                "Affix roll slots must be unique and select an authored affix.", "manufacture_affixes"));
        }
        Ok(())
    }
}

/// Explicit class-skill staffmod addition during source-free item creation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct ManufactureAffixRoll {
    pub slot: u32,
    pub values: Vec<(u32, i32)>,
}

/// Explicit class-skill staffmod addition during source-free item creation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct ManufactureStaffmodView {
    pub skill_id: i32,
    pub bonus: i32,
}

/// Quality recipe family for explicit source-free item manufacturing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub enum ManufactureKind {
    ManufactureNormal,
    ManufactureEthereal,
    ManufactureSuperior {
        subtype: i32,
    },
    ManufactureLowQuality {
        subtype: i32,
    },
    ManufactureMagic {
        prefix_id: Option<i32>,
        suffix_id: Option<i32>,
    },
    ManufactureRare {
        prefix_ids: Vec<i32>,
        suffix_ids: Vec<i32>,
    },
    ManufactureCrafted {
        recipe_id: i32,
        prefix_ids: Vec<i32>,
        suffix_ids: Vec<i32>,
    },
    ManufactureSet {
        set_item_id: i32,
    },
    ManufactureUnique {
        unique_id: i32,
    },
    ManufactureRuneword {
        runeword_id: i32,
    },
}

/// Source-free V3 item authoring specification emitted from Elm or integration tests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct ManufactureItemSpec {
    pub code: String,
    pub kind: ManufactureKind,
    pub roll: ManufactureRollPolicy,
    #[serde(default)]
    pub item_level: Option<i32>,
    #[serde(default)]
    pub quantity: Option<i32>,
    #[serde(default)]
    pub ethereal: bool,
    #[serde(default)]
    pub sockets: Option<i32>,
    #[serde(default)]
    pub staffmods: Vec<ManufactureStaffmodView>,
    #[serde(default)]
    pub automagic_row_id: Option<i32>,
    #[serde(default)]
    pub graphics: Option<i32>,
}

/// Synchronizes legacy top-level mirror fields with `item.header` and recurses into children.
pub(crate) fn sync_item_legacy_mirrors(item: &mut Item) {
    item.is_compact = item.header.is_compact;
    item.is_identified = item.header.is_identified;
    item.is_ethereal = item.header.is_ethereal;
    item.is_runeword = item.header.is_runeword;
    item.is_socketed = item.header.is_socketed;
    item.quality = item.header.quality;
    item.level = item.header.level;
    item.id = item.header.id;
    item.mode = item.header.mode;
    item.location = item.header.location;
    item.x = item.header.x;
    item.y = item.header.y;
    item.page = item.header.page;
    item.num_socketed_items = item.socketed_items.len() as u8;
    for child in &mut item.socketed_items {
        sync_item_legacy_mirrors(child);
    }
}

/// Returns the physical socket limit or zero for an unsupported host.
pub(crate) fn compute_item_max_sockets(item: &Item) -> i32 {
    if item.is_compact || item.header.is_compact {
        return 0;
    }
    let code = item.code.trim();
    if code.is_empty() {
        return 0;
    }
    let template = match DataRepository::get_item_template(code) {
        Some(t) => t,
        None => return 0,
    };
    if !(template.is_weapon || (template.is_armor && template.has_durability)) {
        return 0;
    }
    let ilvl = item.header.level.or(item.level).unwrap_or(85);
    let limit = socket_policy::item_socket_limit(item, ilvl).unwrap_or(0);
    if item.body.d2r_v3_auxiliary.is_some() {
        return i32::from(limit);
    }
    let (w, h) = get_item_size(code);
    let area = u16::from(w.max(1)).saturating_mul(u16::from(h.max(1)));
    i32::from(u16::from(limit).min(area))
}

/// Builds a compact D2R v3 rune socket child using source layout policy constants.
pub(crate) fn v3_rune_socket_child(
    rune_code: &str,
    slot_index: u8,
    host_version: u8,
) -> Result<Item, ActionRejection> {
    let trimmed = rune_code.trim();
    let mut child = ItemBuilder::v3_rune_socket_child(trimmed, slot_index, host_version)
        .ok_or_else(|| {
            ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "invalid_socket_rune",
                format!("Item code '{trimmed}' is not a valid socketable rune."),
            )
            .with_target("socket_rune")
            .with_recovery(SuggestedRecovery::SuggestAdjustValue)
        })?;
    sync_item_legacy_mirrors(&mut child);
    Ok(child)
}

fn spawn_rejection(raw_code: &str, message: impl Into<String>, target: &str) -> ActionRejection {
    ActionRejection::new(RejectionCode::RejectionShopSpawnFailed, raw_code, message)
        .with_target(target)
}

fn affix_err_to_rejection(err: AffixGenerationError, target: &str) -> ActionRejection {
    spawn_rejection(err.code, err.detail, target)
}

fn v3_plain_base(code: &str, seed: u32, level: u8) -> ItemBuilder {
    ItemBuilder::new()
        .header(ItemHeader {
            flags: D2rV3ItemHeaderFlags::IDENTIFIED | (1 << 23),
            version: 101,
            is_identified: true,
            is_compact: false,
            save_is_alpha: false,
            ..Default::default()
        })
        .code(format!("{code:<4}"))
        .identity(seed, level)
        .placement(0, 0, 0, 0, 0)
        .quality(ItemQuality::Normal)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: policy::AFFIX_CREATION_SAVE_VERSION,
            stored_in: Some(1),
            alignment_padding: None,
            ..Default::default()
        })
}

fn with_plain_physical_fields(
    builder: ItemBuilder,
    template: &ItemTemplate,
    ethereal: bool,
    quantity: Option<u32>,
    target: &str,
) -> Result<ItemBuilder, ActionRejection> {
    if !template.is_armor && !template.is_weapon && !ethereal && quantity.is_none() {
        return Ok(builder);
    }
    let result = if ethereal {
        builder.generated_ethereal_base_physical(None, None, quantity)
    } else {
        builder.generated_base_physical_with_quantity(None, None, quantity)
    };
    result.map_err(|msg| spawn_rejection("base_physical_rejected", msg, target))
}

fn v3_compact_base(code: &str) -> Item {
    let mut item = ItemBuilder::new()
        .header(ItemHeader {
            flags: D2rV3ItemHeaderFlags::COMPACT
                | D2rV3ItemHeaderFlags::IDENTIFIED
                | (1 << 23),
            version: 101,
            is_compact: true,
            is_identified: true,
            save_is_alpha: false,
            ..Default::default()
        })
        .code(format!("{code:<4}"))
        .placement(0, 0, 0, 0, 0)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: policy::AFFIX_CREATION_SAVE_VERSION,
            stored_in: Some(1),
            advanced_stash_quantity: None,
            alignment_padding: None,
            ..Default::default()
        })
        .build();
    sync_item_legacy_mirrors(&mut item);
    item
}

fn affix_slots_from_lists(
    prefix_ids: &[i32],
    suffix_ids: &[i32],
    roll: &ManufactureRollPolicy,
) -> Result<[Option<AffixChoice>; 6], ActionRejection> {
    if prefix_ids.len() > 3 || suffix_ids.len() > 3 {
        return Err(spawn_rejection(
            "too_many_affixes",
            "Rare/Crafted items support at most 3 prefixes and 3 suffixes.",
            "manufacture_affixes",
        ));
    }
    let mut slots: [Option<AffixChoice>; 6] = [None, None, None, None, None, None];
    for (i, &pid) in prefix_ids.iter().enumerate() {
        let id = u16::try_from(pid).map_err(|_| {
            spawn_rejection(
                "invalid_affix_id",
                format!("Prefix ID {pid} is out of range."),
                "manufacture_affixes",
            )
        })?;
        slots[i * 2] = Some(AffixChoice::new(id, roll.selected_roll((i * 2) as u32)));
    }
    for (i, &sid) in suffix_ids.iter().enumerate() {
        let id = u16::try_from(sid).map_err(|_| {
            spawn_rejection(
                "invalid_affix_id",
                format!("Suffix ID {sid} is out of range."),
                "manufacture_affixes",
            )
        })?;
        slots[i * 2 + 1] = Some(AffixChoice::new(id, roll.selected_roll((i * 2 + 1) as u32)));
    }
    Ok(slots)
}

fn deterministic_affix_pair(code: &str, rare: bool) -> (Vec<u16>, Vec<u16>) {
    let types = type_hierarchy::get_all_item_types(code);
    if types.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let pick = |kind: &str, limit: usize| -> Vec<u16> {
        let mut out = Vec::new();
        let mut groups = HashSet::new();
        for def in AFFIX_CREATION_DEFINITIONS {
            if def.kind != kind || !def.spawnable || (rare && !def.rare) {
                continue;
            }
            if AFFIX_CREATION_REJECTIONS
                .iter()
                .any(|r| r.kind == kind && r.id == def.id)
            {
                continue;
            }
            let type_ok = (def.include_types.is_empty()
                || def.include_types.iter().any(|t| types.contains(t)))
                && !def.exclude_types.iter().any(|t| types.contains(t));
            if !type_ok {
                continue;
            }
            if def.group != 0 && !groups.insert(def.group) {
                continue;
            }
            // Prefer simple single-modifier affixes for catalog shop defaults.
            let probe_builder = v3_plain_base(code, 0x1234_5678, 85);
            let probe = if kind == "prefix" {
                probe_builder.generated_magic_affixes(
                    Some(AffixChoice::new(def.id as u16, AffixRoll::Minimum)),
                    None,
                )
            } else {
                probe_builder.generated_magic_affixes(
                    None,
                    Some(AffixChoice::new(def.id as u16, AffixRoll::Minimum)),
                )
            };
            if probe.is_ok() {
                out.push(def.id as u16);
                if out.len() >= limit {
                    break;
                }
            }
        }
        out
    };
    let limit = if rare { 2 } else { 1 };
    (pick("prefix", limit), pick("suffix", limit))
}

fn resolve_target_code(spec: &ManufactureItemSpec) -> Result<String, ActionRejection> {
    let explicit = spec.code.trim();
    match &spec.kind {
        ManufactureKind::ManufactureUnique { unique_id } if explicit.is_empty() => {
            let id_u32 = u32::try_from(*unique_id).map_err(|_| {
                spawn_rejection(
                    "unknown_unique_template",
                    format!("Unique ID {unique_id} is invalid."),
                    "manufacture_unique",
                )
            })?;
            UNIQUE_CREATION_TEMPLATES
                .iter()
                .find(|t| t.id == id_u32)
                .map(|t| t.code.trim().to_string())
                .ok_or_else(|| {
                    spawn_rejection(
                        "unknown_unique_template",
                        format!("Unique ID {unique_id} not found in construction catalog."),
                        "manufacture_unique",
                    )
                })
        }
        ManufactureKind::ManufactureSet { set_item_id } if explicit.is_empty() => {
            let id_u32 = u32::try_from(*set_item_id).map_err(|_| {
                spawn_rejection(
                    "unknown_set_template",
                    format!("Set item ID {set_item_id} is invalid."),
                    "manufacture_set",
                )
            })?;
            SET_CREATION_TEMPLATES
                .iter()
                .find(|t| t.id == id_u32)
                .map(|t| t.code.trim().to_string())
                .ok_or_else(|| {
                    spawn_rejection(
                        "unknown_set_template",
                        format!("Set item ID {set_item_id} not found in construction catalog."),
                        "manufacture_set",
                    )
                })
        }
        _ => {
            if explicit.is_empty() {
                Err(spawn_rejection(
                    "missing_item_code",
                    "Item code must be non-empty.",
                    "manufacture_code",
                ))
            } else {
                Ok(explicit.to_string())
            }
        }
    }
}

/// Manufactures an identified, source-free D2R v3 `Item` through `ItemBuilder::generated_*` APIs
/// and verifies canonical V3 serialization (`to_bits_d2r_v3`) before returning.
pub fn manufacture_v3_item(
    spec: &ManufactureItemSpec,
    seed: u32,
) -> Result<Item, ActionRejection> {
    spec.roll.validate_selection(&spec.kind)?;
    let code = resolve_target_code(spec)?;
    let target = code.as_str();
    let template = DataRepository::get_item_template(&code).ok_or_else(|| {
        spawn_rejection(
            "unknown_item_code",
            format!("Unknown item base code '{code}'."),
            target,
        )
    })?;

    if matches!(spec.kind, ManufactureKind::ManufactureNormal)
        && !spec.ethereal
        && shop_is_compact_code(&code)
        && spec.staffmods.is_empty()
        && spec.automagic_row_id.is_none()
        && spec.sockets.is_none()
        && spec.quantity.is_none()
    {
        if spec.graphics.is_some() {
            return Err(spawn_rejection(
                "graphics_requires_extended",
                "Compact items cannot store an extended graphic index.",
                target,
            ));
        }
        let compact = v3_compact_base(&code);
        let huffman = HuffmanTree::new();
        compact.to_bits_d2r_v3(&huffman).map_err(|e| {
            spawn_rejection("v3_serialize_rejected", e.to_string(), target)
        })?;
        return Ok(compact);
    }

    let level = spec.item_level.unwrap_or(85).clamp(1, 99) as u8;
    let roll = spec.roll.to_affix_roll();
    let mut builder = v3_plain_base(&code, seed, level);

    let needs_plain_physical = !matches!(
        spec.kind,
        ManufactureKind::ManufactureSuperior { .. } | ManufactureKind::ManufactureLowQuality { .. }
    );
    if !needs_plain_physical && spec.ethereal {
        return Err(spawn_rejection(
            "ethereal_quality_unsupported",
            "Ethereal generation is not yet supported for Superior or Low Quality templates.",
            target,
        ));
    }
    let is_eth = spec.ethereal || matches!(spec.kind, ManufactureKind::ManufactureEthereal);
    let qty_opt = spec
        .quantity
        .map(|q| {
            u32::try_from(q).map_err(|_| {
                spawn_rejection(
                    "invalid_quantity",
                    format!("Quantity cannot be negative ({q})."),
                    target,
                )
            })
        })
        .transpose()?;

    if needs_plain_physical {
        builder = with_plain_physical_fields(builder, template, is_eth, qty_opt, target)?;
    }

    builder = match &spec.kind {
        ManufactureKind::ManufactureNormal | ManufactureKind::ManufactureEthereal => {
            let is_noncompact_accessory_normal =
                matches!(spec.kind, ManufactureKind::ManufactureNormal)
                    && !is_eth
                    && type_hierarchy::get_all_item_types(code.trim())
                        .iter()
                        .any(|t| {
                            matches!(
                                *t,
                                "char" | "scha" | "mcha" | "lcha" | "jewl" | "ring" | "amul"
                            )
                        });
            if !template.is_armor && !template.is_weapon && !is_noncompact_accessory_normal {
                return Err(spawn_rejection(
                    "unsupported_normal_base",
                    format!("Non-gear code '{code}' cannot be authored as Normal/Ethereal extended equipment."),
                    target,
                ));
            }
            builder
                .properties(vec![property_terminator()])
                .properties_complete(true)
        }
        ManufactureKind::ManufactureSuperior { subtype } => {
            let sub = u8::try_from(*subtype).map_err(|_| {
                spawn_rejection(
                    "unknown_superior_subtype",
                    format!("Superior subtype {subtype} is invalid."),
                    target,
                )
            })?;
            let phys = SuperiorPhysicalRoll {
                quantity: qty_opt,
                ..Default::default()
            };
            let superior_roll = spec.roll.selected_superior_roll();
            builder
                .generated_superior(sub, &superior_roll, phys)
                .map_err(|e| affix_err_to_rejection(e, target))?
        }
        ManufactureKind::ManufactureLowQuality { subtype } => {
            let sub = u8::try_from(*subtype).map_err(|_| {
                spawn_rejection(
                    "unknown_low_quality_subtype",
                    format!("Low quality subtype {subtype} is invalid."),
                    target,
                )
            })?;
            let base = get_base_item_spec(&code).ok_or_else(|| {
                spawn_rejection(
                    "missing_base_physical_source",
                    format!("Missing base physical spec for '{code}'."),
                    target,
                )
            })?;
            let defense = template.is_armor.then(|| u32::from(base.min_ac).max(1));
            let base_dur = u32::from(base.durability_without_modifiers());
            let durability = (base_dur > 0).then_some(LowQualityDurability {
                current: base_dur,
                maximum: base_dur,
            });
            builder
                .generated_low_quality(
                    sub,
                    LowQualityPhysicalFields {
                        defense,
                        durability,
                        quantity: qty_opt,
                    },
                )
                .map_err(|e| affix_err_to_rejection(e, target))?
        }
        ManufactureKind::ManufactureMagic {
            prefix_id,
            suffix_id,
        } => {
            let p_choice = prefix_id
                .map(|id| {
                    u16::try_from(id)
                        .map(|uid| AffixChoice::new(uid, spec.roll.selected_roll(0)))
                        .map_err(|_| {
                            spawn_rejection("invalid_affix_id", format!("Prefix ID {id} invalid"), target)
                        })
                })
                .transpose()?;
            let s_choice = suffix_id
                .map(|id| {
                    u16::try_from(id)
                        .map(|uid| AffixChoice::new(uid, spec.roll.selected_roll(1)))
                        .map_err(|_| {
                            spawn_rejection("invalid_affix_id", format!("Suffix ID {id} invalid"), target)
                        })
                })
                .transpose()?;
            builder
                .generated_magic_affixes(p_choice, s_choice)
                .map_err(|e| affix_err_to_rejection(e, target))?
        }
        ManufactureKind::ManufactureRare {
            prefix_ids,
            suffix_ids,
        } => {
            let choices = affix_slots_from_lists(prefix_ids, suffix_ids, &spec.roll)?;
            builder
                .generated_rare_affixes([168, 61], choices)
                .map_err(|e| affix_err_to_rejection(e, target))?
        }
        ManufactureKind::ManufactureCrafted {
            recipe_id,
            prefix_ids,
            suffix_ids,
        } => {
            let rid = u32::try_from(*recipe_id).map_err(|_| {
                spawn_rejection(
                    "unknown_crafted_recipe",
                    format!("Crafted recipe ID {recipe_id} is invalid."),
                    target,
                )
            })?;
            let choices = affix_slots_from_lists(prefix_ids, suffix_ids, &spec.roll)?;
            let fixed_roll = spec.roll.selected_crafted_fixed_roll();
            builder
                .generated_crafted_template(rid, &fixed_roll, [168, 61], choices)
                .map_err(|e| affix_err_to_rejection(e, target))?
        }
        ManufactureKind::ManufactureSet { set_item_id } => {
            let sid = u16::try_from(*set_item_id).map_err(|_| {
                spawn_rejection(
                    "unknown_set_template",
                    format!("Set item ID {set_item_id} is out of range."),
                    target,
                )
            })?;
            let set_roll = spec.roll.selected_set_roll()?;
            builder
                .generated_set_template(sid, &set_roll)
                .map_err(|e| affix_err_to_rejection(e, target))?
        }
        ManufactureKind::ManufactureUnique { unique_id } => {
            let uid = u16::try_from(*unique_id).map_err(|_| {
                spawn_rejection(
                    "unknown_unique_template",
                    format!("Unique item ID {unique_id} is out of range."),
                    target,
                )
            })?;
            let unique_roll = match &spec.roll {
                ManufactureRollPolicy::RollUnique { values } => AffixRoll::Values(values.clone()),
                _ => roll.clone(),
            };
            builder
                .generated_unique_template(uid, &unique_roll)
                .map_err(|e| affix_err_to_rejection(e, target))?
        }
        ManufactureKind::ManufactureRuneword { runeword_id } => {
            let rw_id = u32::try_from(*runeword_id).map_err(|_| {
                spawn_rejection(
                    "unknown_runeword_template",
                    format!("Runeword ID {runeword_id} is invalid."),
                    target,
                )
            })?;
            let rw_roll = match &spec.roll {
                ManufactureRollPolicy::RollRuneword { values } => {
                    AffixRoll::Values(values.clone())
                }
                _ => roll.clone(),
            };
            builder
                .generated_runeword(rw_id, &rw_roll)
                .map_err(|e| affix_err_to_rejection(e, target))?
        }
    };

    if !spec.staffmods.is_empty() {
        let mut choices = Vec::with_capacity(spec.staffmods.len());
        for sm in &spec.staffmods {
            let skill_id = u16::try_from(sm.skill_id).map_err(|_| {
                spawn_rejection(
                    "ineligible_staffmod_skill",
                    format!("Staffmod skill ID {} is out of range.", sm.skill_id),
                    target,
                )
            })?;
            let bonus = u8::try_from(sm.bonus).map_err(|_| {
                spawn_rejection(
                    "staffmod_bonus",
                    format!("Staffmod bonus {} is out of range.", sm.bonus),
                    target,
                )
            })?;
            choices.push(StaffmodChoice { skill_id, bonus });
        }
        builder = builder
            .generated_staffmods(&choices)
            .map_err(|e| affix_err_to_rejection(e, target))?;
    }

    if let Some(row_id) = spec.automagic_row_id {
        let rid = u32::try_from(row_id).map_err(|_| {
            spawn_rejection(
                "unknown_automagic_recipe",
                format!("AutoMagic row ID {row_id} is invalid."),
                target,
            )
        })?;
        builder = builder
            .generated_automagic(rid, &roll)
            .map_err(|e| affix_err_to_rejection(e, target))?;
    }

    if let Some(index) = spec.graphics {
        let graphic = u8::try_from(index).map_err(|_| {
            spawn_rejection(
                "graphics_out_of_range",
                format!("Graphic index {index} cannot be represented."),
                target,
            )
        })?;
        builder = builder.graphics(Some(graphic));
    }
    let mut item = builder.build();

    if let Some(sock) = spec.sockets {
        let count = u8::try_from(sock).map_err(|_| {
            spawn_rejection(
                "sockets_out_of_range",
                format!("Socket count {sock} is invalid."),
                target,
            )
        })?;
        let max_sock = compute_item_max_sockets(&item);
        if sock < 0 || sock > max_sock {
            return Err(spawn_rejection(
                "sockets_out_of_range",
                format!("Requested {sock} sockets exceeds limit ({max_sock}) for '{code}'."),
                target,
            ));
        }
        if item.sockets.is_some_and(|existing| existing != count)
            || !item.socketed_items.is_empty()
        {
            return Err(spawn_rejection(
                "sockets_conflict",
                "Cannot override template sockets or host with existing socketed children.",
                target,
            ));
        }
        item.edit().set_sockets(count).commit();
    }

    sync_item_legacy_mirrors(&mut item);
    let huffman = HuffmanTree::new();
    item.to_bits_d2r_v3(&huffman)
        .map_err(|e| spawn_rejection("v3_serialize_rejected", e.to_string(), target))?;

    Ok(item)
}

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

/// Builds the full spawnable affix catalog for Magic/Rare/Crafted prefix & suffix editing.
pub fn build_affix_catalog() -> Vec<AffixCatalogEntryView> {
    let mut entries = Vec::new();
    for def in AFFIX_CREATION_DEFINITIONS {
        if !def.spawnable {
            continue;
        }
        if AFFIX_CREATION_REJECTIONS
            .iter()
            .any(|r| r.kind == def.kind && r.id == def.id)
        {
            continue;
        }
        let summary = def
            .modifiers
            .iter()
            .take(2)
            .map(|m| match (m.source_min, m.source_max) {
                (Some(lo), Some(hi)) if lo == hi => format!("{} {}", m.code, lo),
                (Some(lo), Some(hi)) => format!("{} {}..{}", m.code, lo, hi),
                _ => m.code.to_string(),
            })
            .collect::<Vec<_>>()
            .join(", ");
        let mut stat_ids: Vec<i32> = def
            .modifiers
            .iter()
            .flat_map(|m| m.stats.iter().map(|s| s.stat_id as i32))
            .collect();
        stat_ids.sort_unstable();
        stat_ids.dedup();
        entries.push(AffixCatalogEntryView {
            id: def.id as i32,
            is_prefix: def.kind == "prefix",
            name: def.name.to_string(),
            name_ko: lookup_affix_name_ko(def.name),
            rare: def.rare,
            group: def.group as i32,
            source_version: def.source_version.map(|v| v as i32),
            level: def.level as i32,
            level_req: def.level_req as i32,
            include_types: def.include_types.iter().map(|s| (*s).to_string()).collect(),
            exclude_types: def.exclude_types.iter().map(|s| (*s).to_string()).collect(),
            summary,
            stat_ids,
        });
    }
    entries.sort_by(|a, b| a.is_prefix.cmp(&b.is_prefix).reverse().then(a.id.cmp(&b.id)));
    entries
}

fn lookup_affix_name(is_prefix: bool, id: u16) -> Option<String> {
    if id == 0 {
        return None;
    }
    let kind = if is_prefix { "prefix" } else { "suffix" };
    AFFIX_CREATION_DEFINITIONS
        .iter()
        .find(|d| d.kind == kind && d.id == u32::from(id))
        .map(|d| d.name.to_string())
}

fn lookup_affix_name_ko(name_en: &str) -> String {
    let Some(ko_raw) = get_loc_optional(name_en, "ko") else {
        return String::new();
    };
    let clean = strip_d2_color_codes(ko_raw).trim().to_string();
    if clean.is_empty()
        || clean.eq_ignore_ascii_case(name_en.trim())
        || !clean.chars().any(|c| !c.is_ascii())
    {
        String::new()
    } else {
        clean
    }
}

fn uses_v3_affix_effects(item: &Item) -> bool {
    !item.header.save_is_alpha
        && item
            .body
            .d2r_v3_auxiliary
            .as_ref()
            .is_some_and(|aux| aux.save_version == policy::AFFIX_CREATION_SAVE_VERSION)
}

fn is_trigger_modifier(modifier: &AffixCreationModifier) -> bool {
    policy::FIXED_TRIGGER_CHANNELS
        .iter()
        .any(|&(code, _)| modifier.code.eq_ignore_ascii_case(code))
}

fn affix_has_missing_options(
    item: &Item,
    slot: usize,
    modifiers: &[&[AffixCreationModifier]; 6],
    check_shared: bool,
) -> bool {
    let selected = modifiers[slot];
    let structural = uses_v3_affix_effects(item);
    for modifier in selected
        .iter()
        .filter(|m| structural && m.code == policy::INDESTRUCTIBLE_PROPERTY.0)
    {
        let Ok(Some(expected)) =
            ItemBuilder::selected_indestructible_property(modifier, &AffixRoll::Maximum)
        else {
            return true;
        };
        if recipe_property_witness(item, (expected.stat_id, expected.param), |saved| {
            (saved.value, saved.raw_value) == (expected.value, expected.raw_value)
        }) != Some(true)
        {
            return true;
        }
    }
    for modifier in selected
        .iter()
        .filter(|m| structural && m.code == policy::UNIQUE_SOCKET_PROPERTY.0)
    {
        let Some(capacity) = item
            .sockets
            .filter(|count| *count > 0 && item.header.is_socketed)
        else {
            return true;
        };
        let types = type_hierarchy::get_all_item_types(&item.body.code);
        if !ItemBuilder::socket_affix_capacity_range(item, &types, modifier)
            .is_ok_and(|allowed| allowed.contains(&capacity))
        {
            return true;
        }
    }
    for modifier in selected
        .iter()
        .filter(|m| structural && is_trigger_modifier(m))
    {
        let Ok(Some(expected)) =
            ItemBuilder::selected_trigger_property(modifier, &AffixRoll::Maximum)
        else {
            return true;
        };
        if !item
            .properties
            .iter()
            .any(|p| (p.stat_id, p.param) == (expected.stat_id, expected.param))
        {
            return true;
        }
    }
    if structural && item.is_completely_parsed()
        && missing_ordinary_affix_options(item, slot, modifiers, check_shared)
    {
        return true;
    }
    for modifier in selected.iter().filter(|m| structural && is_charged_modifier(m)) {
        let Ok(Some(expected)) = ItemBuilder::selected_charged_property(modifier, &AffixRoll::Maximum, item.header.level) else {
            return true;
        };
        if !item.properties.iter().any(|saved| matches_charged_affix(saved, &expected)) {
            return true;
        }
    }
    for modifier in selected.iter().filter(|m| structural && is_class_skill_modifier(m)) {
        let Ok(Some(expected)) =
            ItemBuilder::selected_class_skill_property(modifier, &AffixRoll::Maximum)
        else {
            return true;
        };
        if recipe_property_witness(item, (expected.stat_id, expected.param), |saved| {
            (saved.value, saved.raw_value) == (expected.value, expected.raw_value)
        }) != Some(true)
        {
            return true;
        }
    }
    for (kind, modifier) in selected
        .iter()
        .filter(|_| structural)
        .filter_map(|modifier| FlatDamageAffix::for_modifier(modifier).map(|kind| (kind, modifier)))
    {
        let Ok(channels) = kind.channels(modifier, item.code.trim()) else {
            return true;
        };
        if channels.iter().any(|&id| !item.properties.iter().any(|p| (p.stat_id, p.param) == (id, 0))) {
            return true;
        }
    }
    for modifier in selected.iter().filter(|m| structural && uses_damage_group_path(m)) {
        let Some(group) = AffixDamageGroup::for_code(modifier.code) else {
            return true;
        };
        if check_shared && group.code == AffixDamageGroup::ENHANCED.code {
            if !has_enhanced_damage_aggregate(item, slot, modifiers) {
                return true;
            }
            continue;
        }
        let roll = group.roll_for_saved_group(item, modifier);
        let Ok(expected) = ItemBuilder::selected_damage_group_properties(modifier, &roll) else {
            return true;
        };
        if !saved_damage_group_matches(item, group, &expected) {
            return true;
        }
    }
    let expected_stats: Vec<(u32, u32)> = selected
        .iter()
        .filter(|m| {
            !structural
                || (m.code != policy::UNIQUE_SOCKET_PROPERTY.0
                    && !is_trigger_modifier(m)
                    && !is_charged_modifier(m)
                    && !is_class_skill_modifier(m)
                    && FlatDamageAffix::for_modifier(m).is_none()
                    && !uses_damage_group_path(m))
        })
        .flat_map(|m| m.stats.iter().map(|s| (s.stat_id, s.param)))
        .collect();
    if expected_stats.is_empty() {
        return false;
    }
    !expected_stats.iter().any(|&(stat_id, param)| {
        item.properties
            .iter()
            .filter(|p| p.stat_id != PROPERTY_TERMINATOR_ID)
            .any(|p| p.stat_id == stat_id && (param == 0 || p.param == param))
    })
}

fn missing_ordinary_affix_options(
    item: &Item,
    slot: usize,
    modifiers: &[&[AffixCreationModifier]; 6],
    check_shared: bool,
) -> bool {
    let selected_bounds = ordinary_additive_bounds(modifiers[slot]);
    if selected_bounds.is_empty() {
        return false;
    }
    let recipe_bounds = if check_shared && item.header.quality == Some(ItemQuality::Crafted) {
        let affix_stat_ids = modifiers
            .iter()
            .flat_map(|group| group.iter().flat_map(|modifier| modifier.stats))
            .map(|stat| stat.stat_id)
            .collect();
        let edited_stat_ids = selected_bounds.keys().map(|key| key.0).collect();
        crafted_recipe_bounds(item, &affix_stat_ids, &edited_stat_ids).ok()
    } else {
        Some(AdditiveStatBounds::new())
    };
    'property: for (key, (min, max)) in selected_bounds {
        let mut saved = item
            .properties
            .iter()
            .filter(|property| (property.stat_id, property.param) == key);
        let Some(property) = saved.next() else {
            return true;
        };
        if !check_shared
            || saved.next().is_some()
            || !property.is_verified()
            || property.is_opaque
            || property.opaque_bits.is_some()
        {
            continue;
        }
        let Some(recipe) = recipe_bounds.as_ref() else {
            continue;
        };

        let mut kept_min = 0;
        let mut kept_max = 0;
        let mut has_other_source = false;
        for (_, group) in modifiers
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != slot)
        {
            for modifier in *group {
                let Some((stat, (minimum, maximum))) =
                    ItemBuilder::ordinary_additive_modifier(modifier)
                else {
                    if modifier.stats.iter().any(|stat| stat.stat_id == key.0) {
                        continue 'property;
                    }
                    continue;
                };
                if (stat.stat_id, stat.param) == key {
                    kept_min += i64::from(minimum);
                    kept_max += i64::from(maximum);
                    has_other_source = true;
                }
            }
        }
        if let Some(&(minimum, maximum)) = recipe.get(&key) {
            kept_min += minimum;
            kept_max += maximum;
            has_other_source = true;
        }

        // A value in both intervals does not identify the contribution of the selected slot.
        let value = i64::from(property.value);
        if has_other_source
            && (kept_min..=kept_max).contains(&value)
            && !(kept_min + min..=kept_max + max).contains(&value)
        {
            return true;
        }
    }
    false
}

type AdditiveStatBounds = BTreeMap<(u32, u32), (i64, i64)>;

fn ordinary_additive_stat(modifier: &AffixCreationModifier) -> Option<&AffixCreationStat> {
    ItemBuilder::ordinary_additive_modifier(modifier).map(|(stat, _)| stat)
}

fn ordinary_additive_bounds(modifiers: &[AffixCreationModifier]) -> AdditiveStatBounds {
    let mut bounds = AdditiveStatBounds::new();
    for (stat, (minimum, maximum)) in modifiers
        .iter()
        .filter_map(ItemBuilder::ordinary_additive_modifier)
    {
        let total = bounds.entry((stat.stat_id, stat.param)).or_default();
        total.0 += i64::from(minimum);
        total.1 += i64::from(maximum);
    }
    bounds
}

fn slot_stat_modifiers(slot: usize, id: Option<u16>) -> &'static [AffixCreationModifier] {
    let kind = if slot.is_multiple_of(2) {
        "prefix"
    } else {
        "suffix"
    };
    id.filter(|&id| id > 0)
        .and_then(|id| {
            AFFIX_CREATION_DEFINITIONS
                .iter()
                .find(|definition| definition.kind == kind && definition.id == u32::from(id))
        })
        .map_or(&[], |definition| definition.modifiers)
}

fn add_stat_bounds(target: &mut AdditiveStatBounds, source: AdditiveStatBounds) {
    for (key, (min, max)) in source {
        let range = target.entry(key).or_default();
        range.0 += min;
        range.1 += max;
    }
}

fn recipe_property_witness(
    item: &Item,
    key: (u32, u32),
    verify: impl FnOnce(&ItemProperty) -> bool,
) -> Option<bool> {
    let mut matches = item
        .properties
        .iter()
        .filter(|property| (property.stat_id, property.param) == key);
    match matches.next() {
        None if item.is_completely_parsed() => Some(false),
        Some(property)
            if matches.next().is_none()
                && property.is_verified()
                && !property.is_opaque
                && property.opaque_bits.is_none() =>
        {
            Some(verify(property))
        }
        _ => None,
    }
}

fn crafted_recipe_bounds(
    original: &Item,
    affix_stat_ids: &HashSet<u32>,
    edited_stat_ids: &HashSet<u32>,
) -> Result<AdditiveStatBounds, &'static str> {
    let base = original.code.trim();
    let types = type_hierarchy::get_all_item_types(base);
    let mut compatible = Vec::new();
    let mut relevant = false;
    let mut has_eligible_recipe = false;
    for recipe in CRAFTED_CREATION_TEMPLATES.iter().filter(|recipe| {
        recipe.allowed_type.map_or_else(
            || recipe.allowed_codes.contains(&base),
            |kind| types.contains(&kind),
        )
    }) {
        has_eligible_recipe = true;
        let touches_edited = recipe
            .effects
            .iter()
            .flat_map(|modifier| modifier.stats)
            .any(|stat| edited_stat_ids.contains(&stat.stat_id));
        relevant |= touches_edited;
        let mut bounds = ordinary_additive_bounds(recipe.effects);
        let enhancement = enhanced_damage_source(recipe.effects);
        let channels = policy::ENHANCED_DAMAGE_PROPERTY.2;
        if let Ok(Some((min, max))) = enhancement {
            for id in channels {
                bounds.insert((id, 0), (min, max));
            }
        }
        let independent = |id| !affix_stat_ids.contains(&id) && !edited_stat_ids.contains(&id);
        let mut witnessed = false;
        let mut contradicts = false;
        let mut complete = enhancement.is_ok();
        if let Ok(Some((min, max))) = enhancement
            && channels.into_iter().all(independent)
        {
            match saved_enhanced_damage(original) {
                Ok(Some(value)) if (min..=max).contains(&value) => witnessed = true,
                Ok(_) => contradicts = true,
                Err(_) => complete = false,
            }
        }
        for (&(id, param), &(min, max)) in &bounds {
            if !channels.contains(&id)
                && independent(id)
                && let Some(matching) = recipe_property_witness(original, (id, param), |property| {
                    (min..=max).contains(&i64::from(property.value))
                })
            {
                witnessed |= matching;
                contradicts |= !matching;
            }
        }

        for effect in recipe
            .effects
            .iter()
            .filter(|effect| ordinary_additive_stat(effect).is_none())
        {
            if AffixDamageGroup::ENHANCED.touches(effect) {
                complete &= enhancement.is_ok();
                continue;
            }
            // In trigger rows, source_max is the skill level. Zero permits a variable level.
            if effect.source_max.is_none_or(|level| level <= 0) {
                complete = false;
                continue;
            }
            let Ok(Some(expected)) =
                ItemBuilder::selected_trigger_property(effect, &AffixRoll::Maximum)
            else {
                complete = false;
                continue;
            };
            if !independent(expected.stat_id) {
                complete = false;
                continue;
            }
            match recipe_property_witness(original, (expected.stat_id, expected.param), |saved| {
                (saved.value, saved.raw_value) == (expected.value, expected.raw_value)
            }) {
                Some(true) => witnessed = true,
                Some(false) => contradicts = true,
                None => complete = false,
            }
        }
        if !contradicts {
            compatible.push((touches_edited, complete && witnessed, bounds));
        }
    }
    if !has_eligible_recipe {
        return Err("no supported Crafted recipe for the base item");
    }
    match compatible.as_slice() {
        [] if relevant => Err("no Crafted recipe matches the independent saved properties"),
        [(true, true, bounds)] if original.is_completely_parsed() => Ok(bounds.clone()),
        candidates if candidates.iter().any(|(touches, _, _)| *touches) => {
            Err("the Crafted recipe contribution cannot be identified uniquely")
        }
        _ => Ok(AdditiveStatBounds::new()),
    }
}

fn is_charged_modifier(modifier: &AffixCreationModifier) -> bool {
    modifier.code == policy::CHARGED_SKILL_PROPERTY.0
}

fn is_class_skill_modifier(modifier: &AffixCreationModifier) -> bool {
    modifier
        .property_functions
        .iter()
        .any(|source| source.function == Some(policy::CLASS_SKILL_PROPERTY.0))
}

fn finish_affix_property_edit(candidate: &mut Item) {
    if !candidate.stats.properties.is_empty() {
        candidate.stats.properties = candidate.properties.clone();
    }
    candidate.bits.clear();
}

#[cfg(test)]
#[d2r_macros::settled_contract_test]
fn affix_sync_preserves_mirror_presence_and_clears_bits() {
    let mut item = Item {
        properties: vec![property_terminator()],
        ..Default::default()
    };
    item.bits.push(Default::default());
    finish_affix_property_edit(&mut item);
    assert!(item.stats.properties.is_empty());
    assert!(item.bits.is_empty());

    item.stats.properties.push(property_terminator());
    item.properties.insert(
        0,
        ItemProperty::new(0, "strength".into(), 0, 35, 3, Default::default()),
    );
    item.bits.push(Default::default());
    let expected = item.properties.clone();
    finish_affix_property_edit(&mut item);
    assert_eq!(item.stats.properties, expected);
    assert_eq!(item.properties, expected);
    assert!(item.bits.is_empty());
}

fn reconcile_class_skill_affix(
    original: &Item,
    candidate: &mut Item,
    slot: usize,
    original_slots: [Option<u16>; 6],
    new_id: Option<u16>,
) -> Result<(), ActionRejection> {
    let reject = |detail| {
        ActionRejection::new(
            RejectionCode::RejectionStatOutOfRange,
            "affix_class_skill_unresolved",
            detail,
        )
        .with_target(format!("affix_slot_{slot}"))
    };
    let encode = |index, id| {
        let mut effects = slot_stat_modifiers(index, id)
            .iter()
            .filter(|m| is_class_skill_modifier(m));
        let Some(effect) = effects.next() else {
            return Ok(None);
        };
        if effects.next().is_some() || effect.source_min != effect.source_max {
            return Err(reject("The class skill affix must have one fixed effect."));
        }
        ItemBuilder::selected_class_skill_property(effect, &AffixRoll::Maximum)
            .map_err(|_| reject("Cannot encode the class skill affix."))
    };
    let previous = encode(slot, original_slots[slot])?;
    let next = encode(slot, new_id)?;
    if previous.is_none() && next.is_none() {
        return Ok(());
    }
    let key = |property: &ItemProperty| (property.stat_id, property.param);
    let previous_key = previous.as_ref().map(key);
    let next_key = next.as_ref().map(key);
    if !original.is_completely_parsed() {
        return Err(reject("The saved property list is incomplete."));
    }
    if original.header.quality == Some(ItemQuality::Crafted)
        && !crafted_recipe_bounds(
            original,
            &HashSet::new(),
            &HashSet::from([policy::CLASS_SKILL_PROPERTY.1]),
        )
        .is_ok_and(|bounds| bounds.is_empty())
    {
        return Err(reject("The Crafted recipe may own a class skill effect."));
    }
    for (other_slot, id) in original_slots.into_iter().enumerate().filter(|(i, _)| *i != slot) {
        if let Some(other_key) = encode(other_slot, id)?.as_ref().map(key)
            && (Some(other_key) == previous_key || Some(other_key) == next_key)
        {
            return Err(reject("Another affix owns this class skill key."));
        }
    }
    if let Some(expected) = &previous {
        let saved_key = key(expected);
        let witness = recipe_property_witness(original, saved_key, |saved| {
            (saved.value, saved.raw_value) == (expected.value, expected.raw_value)
        });
        if witness.is_none()
            || (witness == Some(false) && original.properties.iter().any(|p| key(p) == saved_key))
        {
            return Err(reject("The saved class skill effect does not match its affix."));
        }
        if witness == Some(true) && previous == next {
            return Ok(());
        }
    }
    if let Some(next_key) = next_key
        && previous_key != Some(next_key)
        && original.properties.iter().any(|p| key(p) == next_key)
    {
        return Err(reject("The new class skill key already has a saved effect."));
    }

    if let Some(index) = candidate.properties.iter().position(|p| Some(key(p)) == previous_key) {
        if previous_key == next_key && let Some(property) = next {
            candidate.properties[index] = property;
        } else {
            candidate.properties.remove(index);
            if let Some(property) = next {
                insert_property_by_key(&mut candidate.properties, property);
            }
        }
    } else if let Some(property) = next {
        insert_property_by_key(&mut candidate.properties, property);
    }
    finish_affix_property_edit(candidate);
    Ok(())
}

fn reconcile_indestructible_affix(
    original: &Item,
    candidate: &mut Item,
    slot: usize,
    original_slots: [Option<u16>; 6],
    new_id: Option<u16>,
) -> Result<(), ActionRejection> {
    let reject = |detail| {
        ActionRejection::new(
            RejectionCode::RejectionStatOutOfRange,
            "affix_indestructible_owner_unresolved",
            detail,
        )
        .with_target(format!("affix_slot_{slot}"))
    };
    let encode = |index, id| {
        let mut modifiers = slot_stat_modifiers(index, id)
            .iter()
            .filter(|modifier| modifier.code == policy::INDESTRUCTIBLE_PROPERTY.0);
        let Some(modifier) = modifiers.next() else {
            return Ok(None);
        };
        if modifiers.next().is_some() {
            return Err(reject("Multiple fixed flags on one affix."));
        }
        ItemBuilder::selected_indestructible_property(modifier, &AffixRoll::Maximum)
            .map_err(|_| reject("The source flag is not uniquely resolved."))
    };
    let previous = encode(slot, original_slots[slot])?;
    let next = encode(slot, new_id)?;
    if previous.is_none() && next.is_none() {
        return Ok(());
    }
    if original.header.quality != Some(ItemQuality::Magic)
        || !original.is_completely_parsed()
        || original.is_runeword
        || original.header.is_runeword
    {
        return Err(reject("The saved item has no provable Magic flag owner."));
    }
    let stat_id = policy::INDESTRUCTIBLE_PROPERTY.2;
    for (index, id) in original_slots.into_iter().enumerate() {
        if index == slot || id.is_none_or(|id| id == 0) {
            continue;
        }
        let modifiers = slot_stat_modifiers(index, id);
        if modifiers.is_empty()
            || modifiers
                .iter()
                .any(|modifier| modifier.stats.iter().any(|stat| stat.stat_id == stat_id))
        {
            return Err(reject("Another affix may own the saved flag."));
        }
    }
    let mut saved = original
        .properties
        .iter()
        .enumerate()
        .filter(|(_, property)| property.stat_id == stat_id);
    let existing = saved.next();
    if saved.next().is_some()
        || existing.is_some_and(|(_, property)| {
            property.param != 0
                || (property.value, property.raw_value) != (1, 1)
                || !property.is_verified()
                || property.is_opaque
                || property.opaque_bits.is_some()
        })
    {
        return Err(reject("The saved flag is not uniquely verified as true."));
    }
    if previous.is_none() && existing.is_some() {
        return Err(reject("The new affix would claim an unrelated saved flag."));
    }
    if previous == next && existing.is_some() {
        return Ok(());
    }
    candidate
        .properties
        .retain(|property| property.stat_id != stat_id);
    if let Some(property) = next {
        let successor = existing.and_then(|(index, _)| {
            original.properties[index + 1..].iter().find_map(|next| {
                candidate
                    .properties
                    .iter()
                    .position(|entry| (entry.stat_id, entry.param) == (next.stat_id, next.param))
            })
        });
        if let Some(position) = successor {
            candidate.properties.insert(position, property);
        } else {
            insert_property_by_key(&mut candidate.properties, property);
        }
    }
    finish_affix_property_edit(candidate);
    Ok(())
}

fn valid_saved_charged_property(property: &ItemProperty) -> bool {
    let (skill, level) = decode_skill_param(property.param);
    let (current, maximum) = decode_skill_charges_value(property.value);
    property.is_verified()
        && !property.is_opaque
        && property.opaque_bits.is_none()
        && property.raw_value == property.value
        && u16::try_from(property.value).is_ok()
        && skill > 0
        && level > 0
        && maximum > 0
        && current <= maximum
}

fn matches_charged_affix(saved: &ItemProperty, expected: &ItemProperty) -> bool {
    saved.stat_id == expected.stat_id
        && saved.param == expected.param
        && valid_saved_charged_property(saved)
        && decode_skill_charges_value(saved.value).1 == decode_skill_charges_value(expected.value).1
}

fn reconcile_charged_affix(
    original: &Item,
    candidate: &mut Item,
    slot: usize,
    original_slots: [Option<u16>; 6],
    new_id: Option<u16>,
) -> Result<(), ActionRejection> {
    let reject = |code, detail| {
        ActionRejection::new(RejectionCode::RejectionStatOutOfRange, code, detail)
            .with_target(format!("affix_slot_{slot}"))
    };
    let encode = |index, id| {
        let mut modifiers = slot_stat_modifiers(index, id)
            .iter()
            .filter(|m| is_charged_modifier(m));
        let Some(modifier) = modifiers.next() else {
            return Ok(None);
        };
        if modifiers.next().is_some() {
            return Err(reject(
                "unsupported_charged_affix",
                "Multiple charge channels on one affix.",
            ));
        }
        ItemBuilder::selected_charged_property(modifier, &AffixRoll::Maximum, original.header.level)
            .map_err(|failure| reject(failure.code, "Cannot derive the packed charged affix."))
    };
    let old_id = original_slots[slot];
    let previous = encode(slot, old_id)?;
    let next = encode(slot, new_id)?;
    if previous.is_none() && next.is_none() {
        return Ok(());
    }
    let previous_param = previous.as_ref().map(|effect| effect.param);
    let next_param = next.as_ref().map(|effect| effect.param);
    let saved_charges = original
        .properties
        .iter()
        .filter(|p| p.stat_id == CHARGED_SKILL_STAT_ID);
    let mut seen = HashSet::new();
    if !original.is_completely_parsed()
        || saved_charges
            .clone()
            .any(|p| !valid_saved_charged_property(p) || !seen.insert(p.param))
    {
        return Err(reject(
            "charged_affix_owner_unresolved",
            "The saved charge channels are not resolved.",
        ));
    }
    for (index, id) in original_slots
        .into_iter()
        .enumerate()
        .filter(|(index, _)| *index != slot)
    {
        if let Some(effect) = encode(index, id)?
            && (previous_param == Some(effect.param) || next_param == Some(effect.param))
        {
            return Err(reject(
                "overlapping_charged_skill",
                "Another affix owns the packed charge key.",
            ));
        }
    }
    let mut carried = None;
    for saved in saved_charges {
        if let Some(expected) = &previous
            && expected.param == saved.param
        {
            if !matches_charged_affix(saved, expected) {
                return Err(reject(
                    "charged_affix_owner_unresolved",
                    "The saved charge capacity does not match its affix.",
                ));
            }
            carried = Some(saved.clone());
        } else if next_param == Some(saved.param) {
            return Err(reject(
                "overlapping_charged_skill",
                "The packed charge key is already present without this affix.",
            ));
        } else if !candidate.properties.contains(saved) {
            return Err(reject(
                "charged_affix_owner_unresolved",
                "The edit did not retain another charged property.",
            ));
        }
    }
    if old_id != new_id {
        let keep = |p: &ItemProperty| {
            p.stat_id != CHARGED_SKILL_STAT_ID || previous_param != Some(p.param)
        };
        candidate.properties.retain(keep);
        candidate.stats.properties.retain(keep);
    }
    if let Some(property) = next {
        let effect = if old_id == new_id {
            carried.unwrap_or(property)
        } else {
            property
        };
        append_affix_property(candidate, effect);
    }
    candidate.bits.clear();
    Ok(())
}

fn retained_affix_result(
    value: i64,
    kept: (i64, i64),
    previous: Option<(i64, i64)>,
    next: Option<(i64, i64)>,
    reapplying: bool,
) -> Result<Option<i64>, &'static str> {
    let (kept_min, kept_max) = kept;
    let kept_only = (kept_min..=kept_max).contains(&value);
    let prior_kept = if let Some((old_min, old_max)) = previous {
        let possible_min = kept_min.max(value - old_max);
        let possible_max = kept_max.min(value - old_min);
        match (kept_only, possible_min <= possible_max) {
            (true, false) => value,
            (false, true) if reapplying => return Ok(None),
            (false, true) if possible_min == possible_max => possible_min,
            _ => return Err("the previous contribution cannot be isolated"),
        }
    } else if kept_only {
        value
    } else {
        return Err("the saved value is outside the retained roll range");
    };
    Ok(Some(prior_kept + next.map_or(0, |(_, max)| max)))
}

fn reconcile_flat_damage(
    original: &Item,
    candidate: &mut Item,
    slot: usize,
    original_slots: [Option<u16>; 6],
    new_id: Option<u16>,
    kind: FlatDamageAffix,
) -> Result<(), ActionRejection> {
    let old_id = original_slots[slot];
    let previous = slot_stat_modifiers(slot, old_id)
        .iter()
        .find(|m| kind.matches(m));
    let next = slot_stat_modifiers(slot, new_id)
        .iter()
        .find(|m| kind.matches(m));
    let Some(relevant) = previous.or(next) else {
        return Ok(());
    };
    let reject = |detail: &str| {
        ActionRejection::new(
            RejectionCode::RejectionStatOutOfRange,
            "affix_flat_damage_unresolved",
            detail,
        )
        .with_target(format!("affix_slot_{slot}"))
    };
    if !original.is_completely_parsed() {
        return Err(reject(
            "The saved flat damage group is not fully resolved.",
        ));
    }
    let item_code = original.code.trim();
    let channels = kind.channels(relevant, item_code).map_err(|error| reject(&error.to_string()))?;
    let roll = |modifier: &AffixCreationModifier| -> Result<_, ActionRejection> {
        kind.channels(modifier, item_code)
            .map_err(|error| reject(&error.to_string()))?;
        let (min, max) = modifier
            .source_min
            .zip(modifier.source_max)
            .ok_or_else(|| reject("Missing source roll range for flat damage."))?;
        Ok((i64::from(min), i64::from(max)))
    };
    let previous_roll = previous.map(roll).transpose()?;
    let next_roll = next.map(roll).transpose()?;
    let unrelated_minimum = |modifier: &AffixCreationModifier| {
        !kind.matches(modifier) && modifier.stats.iter().any(|s| channels.contains(&s.stat_id))
    };
    if kind == FlatDamageAffix::Minimum
        && (original.has_class_specific_data
            || original.class_specific_bits.is_some()
            || compatible_crafted_recipe_uses(original, |modifier| {
                modifier.stats.iter().any(|s| channels.contains(&s.stat_id))
            })
            || slot_stat_modifiers(slot, new_id).iter().any(unrelated_minimum))
    {
        return Err(reject("Another source can own a saved minimum damage channel."));
    }
    let mut kept = (0, 0);
    for (index, id) in original_slots.into_iter().enumerate() {
        let modifiers = slot_stat_modifiers(index, id);
        if id.is_some_and(|id| id > 0) && modifiers.is_empty() {
            return Err(reject("An attached affix has no source definition."));
        }
        if kind == FlatDamageAffix::Minimum && modifiers.iter().any(unrelated_minimum) {
            return Err(reject("Another source can own a saved minimum damage channel."));
        }
        if index != slot {
            for modifier in modifiers.iter().filter(|m| kind.matches(m)) {
                let (min, max) = roll(modifier)?;
                kept.0 += min;
                kept.1 += max;
            }
        }
    }
    let is_damage = |p: &ItemProperty| p.param == 0 && kind.all_channels().contains(&p.stat_id);
    let affected = |p: &ItemProperty| p.param == 0 && channels.contains(&p.stat_id);
    let mut properties = original.properties.iter().filter(|p| affected(p));
    let value = if let Some(first) = properties.next() {
        let matching = |p: &ItemProperty| {
            p.is_verified() && !p.is_opaque && p.opaque_bits.is_none() && p.value == first.value
        };
        let mut seen = HashSet::from([first.stat_id]);
        if !matching(first)
            || properties.any(|p| !matching(p) || !seen.insert(p.stat_id))
            || seen.len() != channels.len()
        {
            return Err(reject(
                "The saved flat damage channels do not share one complete roll.",
            ));
        }
        i64::from(first.value)
    } else {
        0
    };
    if original
        .properties
        .iter()
        .filter(|p| is_damage(p) && !affected(p))
        .any(|p| !candidate.properties.contains(p))
    {
        return Err(reject(
            "The edit did not retain an unrelated flat damage field.",
        ));
    }
    let Some(desired) =
        retained_affix_result(value, kept, previous_roll, next_roll, old_id == new_id)
            .map_err(reject)?
    else {
        return Ok(());
    };

    if desired == 0 {
        candidate.properties.retain(|p| !affected(p));
    } else {
        for id in channels {
            let (min, max, save_add) = stat_value_bounds(id)
                .ok_or_else(|| reject("Missing storage width for a flat damage channel."))?;
            if !(i64::from(min)..=i64::from(max)).contains(&desired) {
                return Err(reject(
                    "A flat damage channel exceeds its storage width.",
                ));
            }
            let raw = (desired + i64::from(save_add)) as i32;
            if let Some(property) = candidate
                .properties
                .iter_mut()
                .find(|p| (p.stat_id, p.param) == (id, 0))
            {
                property.value = desired as i32;
                property.raw_value = raw;
            } else {
                let name = crate::data::stat_costs::STAT_COSTS
                    .iter()
                    .find(|stat| stat.id == id)
                    .map_or_else(|| format!("stat_{id}"), |stat| stat.name.to_owned());
                insert_property_by_key(
                    &mut candidate.properties,
                    ItemProperty::new(id, name, 0, raw, desired as i32, Default::default()),
                );
            }
        }
    }
    finish_affix_property_edit(candidate);
    Ok(())
}

fn uses_damage_group_path(modifier: &AffixCreationModifier) -> bool {
    AffixDamageGroup::for_code(modifier.code).is_some() || AffixDamageGroup::POISON.touches(modifier)
}

fn saved_damage_group_matches(
    item: &Item,
    group: AffixDamageGroup,
    expected: &[ItemProperty],
) -> bool {
    let saved = item
        .properties
        .iter()
        .filter(|p| group.contains(p.stat_id));
    saved.clone().count() == expected.len()
        && expected.iter().all(|effect| {
            saved.clone().any(|property| {
                (
                    property.stat_id,
                    property.param,
                    property.value,
                    property.raw_value,
                ) == (effect.stat_id, effect.param, effect.value, effect.raw_value)
                    && property.is_verified()
                    && !property.is_opaque
                    && property.opaque_bits.is_none()
            })
        })
}

fn enhanced_damage_source(
    modifiers: &[AffixCreationModifier],
) -> Result<Option<(i64, i64)>, &'static str> {
    let group = AffixDamageGroup::ENHANCED;
    let mut relevant = modifiers.iter().filter(|m| group.touches(m));
    let Some(modifier) = relevant.next() else {
        return Ok(None);
    };
    if !group.matches(modifier.code) || relevant.next().is_some() {
        return Err("An attached affix has an unsupported enhancement contribution.");
    }
    ItemBuilder::selected_enhanced_damage_bounds(modifier)
        .map(|(min, max)| Some((i64::from(min), i64::from(max))))
        .map_err(|_| "The enhancement source roll is unsupported.")
}

fn retained_enhanced_damage(
    item: &Item,
    modifiers: &[&[AffixCreationModifier]; 6],
    slot: usize,
) -> Result<Option<(i64, i64)>, &'static str> {
    let mut total = None;
    for (index, source) in modifiers.iter().enumerate() {
        if index != slot
            && let Some((min, max)) = enhanced_damage_source(source)?
        {
            let (previous_min, previous_max) = total.unwrap_or((0, 0));
            total = Some((previous_min + min, previous_max + max));
        }
    }
    if item.header.quality == Some(ItemQuality::Crafted) {
        let channels = policy::ENHANCED_DAMAGE_PROPERTY.2;
        let affix_stat_ids = modifiers
            .iter()
            .flat_map(|group| group.iter().flat_map(|modifier| modifier.stats))
            .map(|stat| stat.stat_id)
            .collect();
        let recipe = crafted_recipe_bounds(item, &affix_stat_ids, &channels.into_iter().collect())?;
        match (recipe.get(&(channels[0], 0)), recipe.get(&(channels[1], 0))) {
            (Some(&first), Some(&second)) if first == second => {
                let (min, max) = total.unwrap_or((0, 0));
                total = Some((min + first.0, max + first.1));
            }
            (None, None) => {}
            _ => return Err("The recipe does not define one equal enhancement pair."),
        }
    }
    Ok(total)
}

fn saved_enhanced_damage(item: &Item) -> Result<Option<i64>, &'static str> {
    let group = AffixDamageGroup::ENHANCED;
    let Some(first) = item.properties.iter().find(|property| group.contains(property.stat_id))
    else {
        return Ok(None);
    };
    let expected = ItemBuilder::enhanced_damage_properties(first.value)
        .map_err(|_| "The saved damage roll does not fit both channels.")?;
    if !saved_damage_group_matches(item, group, &expected) {
        return Err("The saved damage fields do not form one verified equal pair.");
    }
    Ok(Some(i64::from(first.value)))
}

fn has_enhanced_damage_aggregate(
    item: &Item,
    slot: usize,
    modifiers: &[&[AffixCreationModifier]; 6],
) -> bool {
    let Ok(Some((min, max))) = enhanced_damage_source(modifiers[slot]) else {
        return false;
    };
    let Ok(retained) = retained_enhanced_damage(item, modifiers, slot) else {
        // Unresolved recipe evidence cannot certify a missing contribution.
        return item.header.quality == Some(ItemQuality::Crafted);
    };
    let (retained_min, retained_max) = retained.unwrap_or((0, 0));
    saved_enhanced_damage(item).is_ok_and(|saved| {
        saved.is_some_and(|value| (min + retained_min..=max + retained_max).contains(&value))
    })
}

fn reconcile_enhanced_damage(
    original: &Item,
    candidate: &mut Item,
    slot: usize,
    original_slots: [Option<u16>; 6],
    new_id: Option<u16>,
) -> Result<(), ActionRejection> {
    let group = AffixDamageGroup::ENHANCED;
    let reject = |code, reason| {
        ActionRejection::new(RejectionCode::RejectionStatOutOfRange, code, reason)
            .with_target(format!("affix_slot_{slot}"))
    };
    let unresolved = |reason| reject("affix_enhanced_damage_owner_unresolved", reason);
    let modifiers = std::array::from_fn(|index| slot_stat_modifiers(index, original_slots[index]));
    if !original.is_completely_parsed()
        || original_slots.iter().zip(&modifiers).any(|(id, rows)| {
            id.is_some_and(|id| id > 0) && rows.is_empty()
        })
    {
        return Err(unresolved("The saved damage sources are not fully resolved."));
    }
    let before = enhanced_damage_source(modifiers[slot]).map_err(unresolved)?;
    let after = enhanced_damage_source(slot_stat_modifiers(slot, new_id)).map_err(unresolved)?;
    let kept = retained_enhanced_damage(original, &modifiers, slot).map_err(unresolved)?;
    let saved = saved_enhanced_damage(original).map_err(unresolved)?;
    if saved.is_some()
        && (original.has_class_specific_data
            || original.class_specific_bits.is_some()
            || original.is_runeword
            || original.header.is_runeword)
    {
        return Err(unresolved("Another primary-list effect can own this damage pair."));
    }
    let reapplying = original_slots[slot] == new_id;
    let total = match (saved, kept) {
        (Some(value), Some(bounds)) => {
            let Some(total) = retained_affix_result(value, bounds, before, after, reapplying)
                .map_err(unresolved)?
            else {
                return Ok(());
            };
            Some(total)
        }
        (Some(value), None) => {
            let Some((min, max)) = before else {
                return Err(reject(group.overlap_error, "The saved damage pair already contains another effect."));
            };
            if !(min..=max).contains(&value) {
                return Err(unresolved("The saved pair is outside the previous affix range."));
            }
            if reapplying {
                return Ok(());
            }
            after.map(|(_, maximum)| maximum)
        }
        (None, Some(_)) => return Err(unresolved("A retained affix has no saved damage pair.")),
        (None, None) => after.map(|(_, maximum)| maximum),
    };
    if let Some(total) = total {
        let value = i32::try_from(total).map_err(|_| unresolved("The damage aggregate overflowed."))?;
        let properties = ItemBuilder::enhanced_damage_properties(value)
            .map_err(|_| unresolved("The damage aggregate exceeds the saved width."))?;
        for property in properties {
            if let Some(existing) = candidate.properties.iter_mut().find(|p| {
                (p.stat_id, p.param) == (property.stat_id, property.param)
            }) {
                *existing = property;
            } else {
                insert_property_by_key(&mut candidate.properties, property);
            }
        }
    } else {
        candidate.properties.retain(|p| !group.contains(p.stat_id));
    }
    finish_affix_property_edit(candidate);
    Ok(())
}

fn compatible_crafted_recipe_uses(
    item: &Item,
    uses_effect: impl Fn(&AffixCreationModifier) -> bool,
) -> bool {
    if item.header.quality != Some(ItemQuality::Crafted) {
        return false;
    }
    let code = item.code.trim();
    let types = type_hierarchy::get_all_item_types(code);
    CRAFTED_CREATION_TEMPLATES.iter().any(|recipe| {
        recipe
            .allowed_type
            .map_or_else(|| recipe.allowed_codes.contains(&code), |kind| types.contains(&kind))
            && recipe.effects.iter().any(&uses_effect)
    })
}

fn reconcile_affix_damage_group(
    original: &Item,
    candidate: &mut Item,
    slot: usize,
    original_slots: [Option<u16>; 6],
    new_id: Option<u16>,
    group: AffixDamageGroup,
) -> Result<(), ActionRejection> {
    let old_id = original_slots[slot];
    let poison = group.code == AffixDamageGroup::POISON.code;
    let group_selected = [old_id, new_id].into_iter().any(|id| {
        slot_stat_modifiers(slot, id).iter().any(|modifier| {
            group.matches(modifier.code) || (poison && group.touches(modifier))
        })
    });
    if !group_selected {
        return Ok(());
    }
    if group.code == AffixDamageGroup::ENHANCED.code {
        return reconcile_enhanced_damage(original, candidate, slot, original_slots, new_id);
    }
    let owner_error = if poison {
        "affix_poison_owner_unresolved"
    } else {
        "affix_elemental_owner_unresolved"
    };
    let reject = |code, detail| {
        ActionRejection::new(RejectionCode::RejectionStatOutOfRange, code, detail)
            .with_target(format!("affix_slot_{slot}"))
    };
    let effect = |id, from_saved| {
        let mut modifiers = slot_stat_modifiers(slot, id)
            .iter()
            .filter(|m| group.touches(m));
        let Some(modifier) = modifiers.next() else {
            return Ok(None);
        };
        if !group.matches(modifier.code) {
            return Err(reject(
                if poison { "unsupported_poison_channel" } else { owner_error },
                "The selected modifier does not define an exclusive damage group.",
            ));
        }
        if modifiers.next().is_some() {
            return Err(reject(
                group.overlap_error,
                "The affix declares more than one contribution to the same damage group.",
            ));
        }
        let roll = if from_saved {
            group.roll_for_saved_group(original, modifier)
        } else {
            AffixRoll::Maximum
        };
        ItemBuilder::selected_damage_group_properties(modifier, &roll)
            .map(Some)
            .map_err(|error| {
                let code = if from_saved && error.code == "roll_out_of_range" {
                    owner_error
                } else {
                    error.code
                };
                reject(code, "Cannot derive the source damage properties.")
            })
    };
    let before = effect(old_id, true)?;
    let after = effect(new_id, false)?;
    if before.is_none() && after.is_none() {
        return Ok(());
    }
    for (index, id) in original_slots
        .into_iter()
        .enumerate()
        .filter(|(index, _)| *index != slot)
    {
        let modifiers = slot_stat_modifiers(index, id);
        if id.is_some_and(|id| id > 0) && modifiers.is_empty() {
            return Err(reject(
                owner_error,
                "An attached affix has no source definition.",
            ));
        }
        if modifiers.iter().any(|modifier| group.touches(modifier)) {
            return Err(reject(
                group.overlap_error,
                "Another affix uses this saved damage group.",
            ));
        }
    }
    if !original.is_completely_parsed() {
        return Err(reject(
            owner_error,
            "The saved primary list is not fully resolved.",
        ));
    }
    let has_saved = original
        .properties
        .iter()
        .any(|p| group.contains(p.stat_id));
    if has_saved {
        let Some(previous) = before else {
            return Err(reject(
                group.overlap_error,
                "The saved damage channels already contain another effect.",
            ));
        };
        if !poison && (original.has_class_specific_data || original.class_specific_bits.is_some()) {
            return Err(reject(owner_error, "The item can have another class-specific effect owner."));
        }
        if !poison && compatible_crafted_recipe_uses(original, |modifier| group.touches(modifier)) {
            return Err(reject(owner_error, "A compatible Crafted recipe can own this damage group."));
        }
        if !saved_damage_group_matches(original, group, &previous) {
            return Err(reject(
                owner_error,
                "The saved damage tuple differs from the current affix.",
            ));
        }
        if old_id == new_id {
            return Ok(());
        }
    }

    candidate
        .properties
        .retain(|p| !group.contains(p.stat_id));
    if let Some(properties) = after {
        for property in properties {
            insert_property_by_key(&mut candidate.properties, property);
        }
    }
    finish_affix_property_edit(candidate);
    Ok(())
}

/// Reconcile additive properties affected by an affix slot edit.
pub(super) fn reconcile_affix_overlaps(
    original: &Item,
    candidate: &mut Item,
    slot_index: i32,
) -> Result<(), ActionRejection> {
    if !uses_v3_affix_effects(original) {
        return Ok(());
    }
    let slot = slot_index as usize;
    let original_slots = selected_affix_ids(original);
    let old_id = original_slots[slot];
    let new_id = selected_affix_ids(candidate)[slot];
    reconcile_indestructible_affix(original, candidate, slot, original_slots, new_id)?;
    reconcile_class_skill_affix(original, candidate, slot, original_slots, new_id)?;
    reconcile_charged_affix(original, candidate, slot, original_slots, new_id)?;
    for kind in FlatDamageAffix::KINDS {
        reconcile_flat_damage(original, candidate, slot, original_slots, new_id, kind)?;
    }
    for group in AffixDamageGroup::GROUPS {
        reconcile_affix_damage_group(original, candidate, slot, original_slots, new_id, group)?;
    }
    let old_modifiers = slot_stat_modifiers(slot, old_id);
    let new_modifiers = slot_stat_modifiers(slot, new_id);
    let removed = ordinary_additive_bounds(old_modifiers);
    let added = ordinary_additive_bounds(new_modifiers);
    if removed.is_empty() && added.is_empty() {
        return Ok(());
    }
    let mut kept = AdditiveStatBounds::new();
    let mut affix_stat_ids = HashSet::new();
    for (index, id) in original_slots.into_iter().enumerate() {
        let modifiers = slot_stat_modifiers(index, id);
        if index != slot {
            add_stat_bounds(&mut kept, ordinary_additive_bounds(modifiers));
        }
        affix_stat_ids.extend(
            modifiers
                .iter()
                .flat_map(|modifier| modifier.stats)
                .map(|stat| stat.stat_id),
        );
    }
    if original.header.quality == Some(ItemQuality::Crafted) {
        let edited_stat_ids = removed
            .keys()
            .chain(added.keys())
            .map(|key| key.0)
            .collect();
        let recipe = crafted_recipe_bounds(original, &affix_stat_ids, &edited_stat_ids).map_err(
            |reason| {
                ActionRejection::new(
                    RejectionCode::RejectionStatOutOfRange,
                    "affix_recipe_owner_unresolved",
                    reason,
                )
                .with_target(format!("affix_slot_{slot_index}"))
            },
        )?;
        add_stat_bounds(&mut kept, recipe);
    }
    let scalar_keys = removed
        .keys()
        .chain(added.keys().filter(|key| !removed.contains_key(*key)))
        .copied()
        .filter(|&key| {
            matches!(
                original.header.quality,
                Some(ItemQuality::Magic | ItemQuality::Rare | ItemQuality::Crafted)
            ) && key.1 == 0
                && !kept.contains_key(&key)
                && (old_id != new_id
                    || !original
                        .properties
                        .iter()
                        .any(|p| (p.stat_id, p.param) == key))
        });
    let shared = kept.iter().map(|(&key, &bounds)| (key, Some(bounds)));
    let single = scalar_keys.map(|key| (key, None));
    let mut removals = Vec::new();
    let mut updates = Vec::new();
    for (key, retained) in shared.chain(single) {
        let previous = removed.get(&key);
        let next = added.get(&key);
        if previous.is_none() && next.is_none() {
            continue;
        }
        let reject = |detail: &str| {
            let (code, label) = if retained.is_some() {
                ("affix_shared_stat_unresolved", "Shared")
            } else {
                ("affix_scalar_owner_unresolved", "Affix")
            };
            ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                code,
                format!("{label} stat {}:{}: {detail}", key.0, key.1),
            )
            .with_target(format!("affix_slot_{slot_index}"))
        };
        if retained.is_none() {
            let uses_stat = |modifier: &AffixCreationModifier| {
                modifier.stats.iter().any(|stat| stat.stat_id == key.0)
            };
            let unknown_peer = original_slots.iter().enumerate().any(|(index, &id)| {
                if index == slot || id.is_none_or(|id| id == 0) {
                    return false;
                }
                let modifiers = slot_stat_modifiers(index, id);
                modifiers.is_empty() || modifiers.iter().any(uses_stat)
            });
            let unknown_previous = old_id.is_some_and(|id| id > 0) && old_modifiers.is_empty();
            let complex_selected = old_modifiers
                .iter()
                .chain(new_modifiers)
                .any(|modifier| uses_stat(modifier) && ordinary_additive_stat(modifier).is_none());
            if !original.is_completely_parsed()
                || original.has_class_specific_data
                || original.class_specific_bits.is_some()
                || original.is_runeword
                || original.header.is_runeword
                || unknown_peer
                || unknown_previous
                || complex_selected
            {
                return Err(reject("the selected slot has no provable sole ownership"));
            }
        }
        let matches = |property: &ItemProperty| (property.stat_id, property.param) == key;
        let mut existing = original
            .properties
            .iter()
            .enumerate()
            .filter(|(_, property)| matches(property));
        let (original_index, property) = if let Some((index, property)) = existing.next() {
            if existing.next().is_some() {
                return Err(reject("the primary property is not uniquely resolved"));
            }
            if retained.is_none() && previous.is_none() {
                return Err(reject("the new affix key already has an unrelated saved value"));
            }
            (Some(index), property)
        } else if retained.is_none() {
            if next.is_none() {
                continue;
            }
            let mut emitted = candidate.properties.iter().filter(|property| matches(property));
            let property = emitted.next().ok_or_else(|| reject("the new effect was not emitted"))?;
            if emitted.next().is_some() {
                return Err(reject("the new effect is not uniquely resolved"));
            }
            (None, property)
        } else {
            return Err(reject("no saved aggregate"));
        };
        if !property.is_verified()
            || property.is_opaque
            || property.opaque_bits.is_some()
        {
            return Err(reject("the primary property is not uniquely resolved"));
        }
        let value = i64::from(property.value);
        let desired = if let Some(bounds) = retained {
            let Some(desired) = retained_affix_result(
                value,
                bounds,
                previous.copied(),
                next.copied(),
                old_id == new_id,
            )
            .map_err(reject)? else {
                continue;
            };
            desired
        } else {
            if original_index.is_some()
                && !previous.is_some_and(|&(min, max)| (min..=max).contains(&value))
            {
                return Err(reject("the saved value is outside the previous affix range"));
            }
            let Some(&(_, maximum)) = next else {
                removals.push(key);
                continue;
            };
            maximum
        };
        let (min, max, save_add) =
            stat_value_bounds(key.0).ok_or_else(|| reject("missing storage width"))?;
        if !(i64::from(min)..=i64::from(max)).contains(&desired) {
            return Err(reject("the resulting aggregate exceeds the storage width"));
        }
        let mut updated = property.clone();
        updated.value = desired as i32;
        updated.raw_value = (desired + i64::from(save_add)) as i32;
        updates.push((original_index, updated));
    }

    let mut changed = !removals.is_empty();
    if changed {
        candidate.properties.retain(|p| !removals.contains(&(p.stat_id, p.param)));
    }
    // Restore from the end so each retained successor is already at its source position.
    updates.sort_unstable_by_key(|(index, _)| std::cmp::Reverse(*index));
    for (original_index, updated) in updates {
        let successor = original_index.and_then(|index| {
            original.properties[index + 1..].iter().find_map(|next| {
                candidate
                    .properties
                    .iter()
                    .position(|entry| (entry.stat_id, entry.param) == (next.stat_id, next.param))
            })
        });
        let current = candidate.properties.iter().position(|property| {
            (property.stat_id, property.param) == (updated.stat_id, updated.param)
        });
        if let Some(index) = current {
            if original_index.is_some() && successor.is_none_or(|successor| index < successor) {
                let property = &mut candidate.properties[index];
                if property.value != updated.value || property.raw_value != updated.raw_value {
                    *property = updated;
                    changed = true;
                }
                continue;
            }
            candidate.properties.remove(index);
        }
        if original_index.is_none() {
            insert_property_by_key(&mut candidate.properties, updated);
        } else if let Some(position) = successor {
            candidate.properties.insert(position, updated);
        } else {
            insert_property_before_terminator(&mut candidate.properties, updated);
        }
        changed = true;
    }
    if changed {
        finish_affix_property_edit(candidate);
    }
    Ok(())
}

/// Keeps unrelated roles on the existing path and withholds unmatched typed keys.
fn registered_unique_skill_range(
    unique_id: u32,
    stat_id: u32,
    param: u32,
) -> Option<Option<(i32, i32)>> {
    let template = UNIQUE_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == unique_id)?;
    let mut owns_stat = false;
    let mut bounds = None;
    for source in template.primary {
        let modifier = AffixCreationModifier {
            slot: source.slot,
            code: source.code,
            source_min: source.source_min,
            source_max: source.source_max,
            source_param: source.source_param,
            resolved_parameter: source.resolved_parameter,
            stats: source.stats,
            property_functions: source.property_functions,
        };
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
                &modifier,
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
            if is_trigger_modifier(&modifier) {
                ItemBuilder::selected_trigger_property(&modifier, roll)
            } else {
                ItemBuilder::selected_registered_skill_bonus_property(&modifier, roll)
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

fn grouped_unique_damage_range(
    unique_id: u32,
    stat_id: u32,
    param: u32,
) -> Option<Option<(i32, i32)>> {
    let template = UNIQUE_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == unique_id)?;
    grouped_damage_source_range(template.primary, stat_id, param)
}

/// Resolves which attached Magic/Rare/Crafted affix explains a projected property and its `(min, max)` bounds.
pub(crate) fn resolve_property_affix_info(
    item: &Item,
    stat_id: u32,
    param: u32,
) -> Option<(String, i32, i32)> {
    if item.is_compact || item.header.is_compact {
        return None;
    }
    let slots: Vec<(bool, Option<u16>)> = match item.header.quality {
        Some(ItemQuality::Magic) => {
            vec![(true, item.magic_prefix), (false, item.magic_suffix)]
        }
        Some(ItemQuality::Rare) | Some(ItemQuality::Crafted) => {
            (0..6).map(|i| (i % 2 == 0, item.rare_affixes[i])).collect()
        }
        Some(ItemQuality::Unique) => {
            let Some(uid) = item.unique_id else {
                return None;
            };
            let Some(u_entry) = crate::data::unique_items::UNIQUE_ITEMS
                .iter()
                .find(|u| u.id == u32::from(uid))
            else {
                return None;
            };
            if uses_v3_affix_effects(item) {
                let plan = ItemBuilder::unique_effect_plan(item, None).ok()?;
                let (minimum, maximum) = plan.property_edit_bounds(stat_id, param)?;
                let name_en = crate::localization::get_loc(u_entry.index, "en");
                return Some((
                    format!("Unique #{} {}", u_entry.id, name_en),
                    minimum,
                    maximum,
                ));
            }
            if let Some(bounds) = grouped_unique_damage_range(u32::from(uid), stat_id, param)
                .or_else(|| registered_unique_skill_range(u32::from(uid), stat_id, param))
            {
                return bounds.map(|(min, max)| {
                    let name_en = crate::localization::get_loc(u_entry.index, "en");
                    (format!("Unique #{} {}", u_entry.id, name_en), min, max)
                });
            }
            let mut sum_min: i32 = 0;
            let mut sum_max: i32 = 0;
            let mut matched = false;
            for sr in u_entry.stats {
                if sr.stat_id != stat_id {
                    continue;
                }
                let Some((eff_param, a_min, a_max)) = normalized_unique_stat_range(sr) else {
                    continue;
                };
                if eff_param == 0 || eff_param == param {
                    matched = true;
                    sum_min = sum_min.saturating_add(a_min);
                    sum_max = sum_max.saturating_add(a_max);
                }
            }
            if matched {
                let name_en = crate::localization::get_loc(u_entry.index, "en");
                return Some((format!("Unique #{} {}", u_entry.id, name_en), sum_min, sum_max));
            }
            return None;
        }
        _ => return None,
    };
    let structural = uses_v3_affix_effects(item);
    let mut matched_label: Option<String> = None;
    let mut sum_min: i32 = 0;
    let mut sum_max: i32 = 0;
    for (is_prefix, id_opt) in slots {
        let Some(uid) = id_opt.filter(|&v| v > 0) else {
            continue;
        };
        let kind = if is_prefix { "prefix" } else { "suffix" };
        let Some(def) = AFFIX_CREATION_DEFINITIONS
            .iter()
            .find(|d| d.kind == kind && d.id == u32::from(uid))
        else {
            continue;
        };
        let mut add_bounds = |minimum, maximum| {
            matched_label.get_or_insert_with(|| {
                let kind_label = if is_prefix { "Prefix" } else { "Suffix" };
                format!("{kind_label} #{uid} {}", def.name)
            });
            sum_min = sum_min.saturating_add(minimum);
            sum_max = sum_max.saturating_add(maximum);
        };
        for modifier in def.modifiers {
            if structural && is_class_skill_modifier(modifier) {
                if let Ok(Some(property)) =
                    ItemBuilder::selected_class_skill_property(modifier, &AffixRoll::Maximum)
                    && (property.stat_id, property.param) == (stat_id, param)
                {
                    add_bounds(property.value, property.value);
                }
                continue;
            }
            if structural && is_trigger_modifier(modifier) {
                if modifier.stats.iter().any(|s| s.stat_id == stat_id)
                    && let Ok(Some(trigger)) =
                        ItemBuilder::selected_trigger_property(modifier, &AffixRoll::Maximum)
                    && (trigger.stat_id, trigger.param) == (stat_id, param)
                {
                    add_bounds(trigger.value, trigger.value);
                }
                continue;
            }
            if structural && modifier.code == policy::UNIQUE_SOCKET_PROPERTY.0 {
                continue;
            }
            for stat in modifier.stats {
                if stat.stat_id == stat_id && (stat.param == 0 || stat.param == param) {
                    add_bounds(stat.min.min(stat.max), stat.min.max(stat.max));
                }
            }
        }
    }
    matched_label.map(|label| (label, sum_min, sum_max))
}

fn selected_affix_ids(item: &Item) -> [Option<u16>; 6] {
    if item.header.quality == Some(ItemQuality::Magic) {
        [item.magic_prefix, item.magic_suffix, None, None, None, None]
    } else {
        item.rare_affixes
    }
}

/// Projects current Magic/Rare/Crafted prefix and suffix slots for an item card.
pub(crate) fn build_item_affix_slots(item: &Item) -> Vec<ItemAffixSlotView> {
    if item.is_compact || item.header.is_compact {
        return Vec::new();
    }
    let count: usize = match item.header.quality {
        Some(ItemQuality::Magic) => 2,
        Some(ItemQuality::Rare | ItemQuality::Crafted) => 6,
        _ => return Vec::new(),
    };
    let selected = selected_affix_ids(item).map(|id| id.filter(|&id| id > 0));
    let modifiers = std::array::from_fn(|slot| slot_stat_modifiers(slot, selected[slot]));
    // Every selected source must resolve before inferring retained peers or a recipe.
    let check_shared = selected
        .iter()
        .zip(&modifiers)
        .all(|(id, rows)| id.is_none() || !rows.is_empty());
    (0..count)
        .map(|slot| {
            let is_prefix = slot.is_multiple_of(2);
            let id = selected[slot];
            let affix_name = id.and_then(|id| lookup_affix_name(is_prefix, id));
            let affix_name_ko = affix_name
                .as_deref()
                .map(lookup_affix_name_ko)
                .filter(|ko| !ko.is_empty());
            ItemAffixSlotView {
                slot_index: slot as i32,
                is_prefix,
                affix_id: id.map(i32::from),
                affix_name,
                affix_name_ko,
                missing_options: affix_has_missing_options(item, slot, &modifiers, check_shared),
            }
        })
        .collect()
}

fn affix_def_stat_keys(
    modifiers: &[AffixCreationModifier],
    structural: bool,
) -> Vec<(u32, u32)> {
    let mut keys = Vec::new();
    for modifier in modifiers
        .iter()
        .filter(|m| !structural || (m.code != policy::UNIQUE_SOCKET_PROPERTY.0 && !is_class_skill_modifier(m)))
    {
        if structural
            && let Ok(Some(trigger)) =
                ItemBuilder::selected_trigger_property(modifier, &AffixRoll::Maximum)
        {
            keys.push((trigger.stat_id, trigger.param));
            continue;
        }
        for stat in modifier.stats {
            keys.push((stat.stat_id, stat.param));
        }
    }
    keys
}

fn remove_replaced_affix_effects(
    candidate: &mut Item,
    is_magic: bool,
    slot_index: i32,
    old_id: u16,
) {
    let structural = uses_v3_affix_effects(candidate);
    let old_kind = if is_magic {
        if slot_index == 0 { "prefix" } else { "suffix" }
    } else if slot_index % 2 == 0 {
        "prefix"
    } else {
        "suffix"
    };
    let Some(old_def) = AFFIX_CREATION_DEFINITIONS
        .iter()
        .find(|d| d.kind == old_kind && d.id == u32::from(old_id))
    else {
        return;
    };
    let old_keys = affix_def_stat_keys(old_def.modifiers, structural);
    if old_keys.is_empty() {
        return;
    }

    let mut other_owned_keys = Vec::new();
    if is_magic {
        let (other_kind, other_id) = if slot_index == 0 {
            ("suffix", candidate.magic_suffix)
        } else {
            ("prefix", candidate.magic_prefix)
        };
        if let Some(oid) = other_id.filter(|&v| v > 0)
            && let Some(odef) = AFFIX_CREATION_DEFINITIONS
                .iter()
                .find(|d| d.kind == other_kind && d.id == u32::from(oid))
        {
            other_owned_keys.extend(affix_def_stat_keys(odef.modifiers, structural));
        }
    } else {
        for (idx, maybe_id) in candidate.rare_affixes.iter().enumerate() {
            if idx == slot_index as usize {
                continue;
            }
            if let Some(oid) = maybe_id.filter(|&v| v > 0) {
                let kind = if idx % 2 == 0 { "prefix" } else { "suffix" };
                if let Some(odef) = AFFIX_CREATION_DEFINITIONS
                    .iter()
                    .find(|d| d.kind == kind && d.id == u32::from(oid))
                {
                    other_owned_keys.extend(affix_def_stat_keys(odef.modifiers, structural));
                }
            }
        }
    }

    let keys_to_remove: Vec<(u32, u32)> = old_keys
        .into_iter()
        .filter(|k| !other_owned_keys.contains(k))
        .collect();
    if keys_to_remove.is_empty() {
        return;
    }
    candidate
        .properties
        .retain(|p| !keys_to_remove.contains(&(p.stat_id, p.param)));
    candidate
        .stats
        .properties
        .retain(|p| !keys_to_remove.contains(&(p.stat_id, p.param)));
}

fn insert_property_by_key(properties: &mut Vec<ItemProperty>, property: ItemProperty) {
    let key = (property.stat_id, property.param);
    let position = properties
        .iter()
        .position(|p| (p.stat_id, p.param) > key)
        .unwrap_or(properties.len());
    properties.insert(position, property);
}

fn append_affix_property(item: &mut Item, property: ItemProperty) {
    if item
        .properties
        .iter()
        .any(|p| (p.stat_id, p.param) == (property.stat_id, property.param))
    {
        return;
    }
    insert_property_before_terminator(&mut item.properties, property.clone());
    insert_property_before_terminator(&mut item.stats.properties, property);
}

/// Mutates one Magic or Rare/Crafted affix slot and optionally applies its source effects.
pub(crate) fn apply_affix_slot_to_item(
    candidate: &mut Item,
    slot_index: i32,
    affix_id: Option<i32>,
    apply_effects: bool,
    item_index: i32,
) -> Result<(), ActionRejection> {
    if candidate.is_compact || candidate.header.is_compact {
        return Err(ActionRejection::new(
            RejectionCode::RejectionInvalidPlacement,
            "compact_item_immutable",
            "Compact items do not have prefix or suffix affixes.",
        )
        .with_target(format!("item_{item_index}")));
    }

    let quality = candidate.header.quality;
    let (is_magic, is_prefix) = match quality {
        Some(ItemQuality::Magic) => {
            if slot_index != 0 && slot_index != 1 {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionStatOutOfRange,
                    "invalid_affix_slot",
                    format!("Magic items only support affix slot 0 (Prefix) or 1 (Suffix), got {slot_index}."),
                )
                .with_target(format!("affix_slot_{slot_index}")));
            }
            (true, slot_index == 0)
        }
        Some(ItemQuality::Rare) | Some(ItemQuality::Crafted) => {
            if !(0..=5).contains(&slot_index) {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionStatOutOfRange,
                    "invalid_affix_slot",
                    format!("Rare/Crafted items support affix slots 0..=5, got {slot_index}."),
                )
                .with_target(format!("affix_slot_{slot_index}")));
            }
            (false, slot_index % 2 == 0)
        }
        _ => {
            return Err(ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "affix_slots_not_applicable",
                "Only Magic, Rare, and Crafted items support prefix/suffix affix slots.",
            )
            .with_target(format!("item_{item_index}")));
        }
    };

    let target_id = match affix_id {
        Some(v) if v > 0 => {
            let uid = u16::try_from(v).map_err(|_| {
                ActionRejection::new(
                    RejectionCode::RejectionStatOutOfRange,
                    "invalid_affix_id",
                    format!("Affix ID {v} is out of range."),
                )
                .with_target(format!("affix_slot_{slot_index}"))
            })?;
            Some(uid)
        }
        Some(0) | None => None,
        Some(neg) => {
            return Err(ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "invalid_affix_id",
                format!("Affix ID {neg} cannot be negative."),
            )
            .with_target(format!("affix_slot_{slot_index}")));
        }
    };

    if let Some(uid) = target_id {
        let kind_str = if is_prefix { "prefix" } else { "suffix" };
        if AFFIX_CREATION_REJECTIONS
            .iter()
            .any(|r| r.kind == kind_str && r.id == u32::from(uid))
        {
            return Err(ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "rejected_affix_definition",
                format!("Affix {kind_str}:{uid} is marked unsupported by source rules."),
            )
            .with_target(format!("affix_slot_{slot_index}")));
        }
        let def = AFFIX_CREATION_DEFINITIONS
            .iter()
            .find(|d| d.kind == kind_str && d.id == u32::from(uid) && d.spawnable)
            .ok_or_else(|| {
                ActionRejection::new(
                    RejectionCode::RejectionStatOutOfRange,
                    "unknown_affix_id",
                    format!("Unknown {kind_str} affix ID {uid}."),
                )
                .with_target(format!("affix_slot_{slot_index}"))
            })?;
        if !is_magic && !def.rare {
            return Err(ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "affix_not_rare_eligible",
                format!(
                    "Affix '{}' (#{uid}) cannot spawn on Rare/Crafted items.",
                    def.name
                ),
            )
            .with_target(format!("affix_slot_{slot_index}")));
        }
        let item_types = type_hierarchy::get_all_item_types(candidate.code.trim());
        let type_ok = (def.include_types.is_empty()
            || def.include_types.iter().any(|t| item_types.contains(t)))
            && !def.exclude_types.iter().any(|t| item_types.contains(t));
        if !type_ok {
            return Err(ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "affix_ineligible_for_item_type",
                format!(
                    "Affix '{}' (#{uid}) is not eligible for item '{}'.",
                    def.name,
                    candidate.code.trim()
                ),
            )
            .with_target(format!("affix_slot_{slot_index}")));
        }

        let structural = uses_v3_affix_effects(candidate);
        if apply_effects
            && structural
            && let Some(modifier) = def
                .modifiers
                .iter()
                .find(|m| m.code == policy::UNIQUE_SOCKET_PROPERTY.0)
        {
            let reapplying = if is_magic {
                let previous = if is_prefix {
                    candidate.magic_prefix
                } else {
                    candidate.magic_suffix
                };
                previous == Some(uid)
            } else {
                let duplicate = candidate
                    .rare_affixes
                    .iter()
                    .enumerate()
                    .any(|(index, id)| {
                        index != slot_index as usize
                            && id.is_some_and(|id| {
                                let kind = if index % 2 == 0 { "prefix" } else { "suffix" };
                                AFFIX_CREATION_DEFINITIONS.iter().any(|def| {
                                    def.kind == kind
                                        && def.id == u32::from(id)
                                        && def
                                            .modifiers
                                            .iter()
                                            .any(|m| m.code == policy::UNIQUE_SOCKET_PROPERTY.0)
                                })
                            })
                    });
                if duplicate {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionStatOutOfRange,
                        "overlapping_socket_effects",
                        "Another prefix slot already owns a socket effect.",
                    )
                    .with_target(format!("affix_slot_{slot_index}")));
                }
                candidate.rare_affixes[slot_index as usize] == Some(uid)
            };
            ItemBuilder::apply_socket_affix_effect(candidate, &item_types, modifier, reapplying)
                .map_err(|failure| {
                    ActionRejection::new(
                        RejectionCode::RejectionStatOutOfRange,
                        failure.code,
                        format!(
                            "Cannot apply socket effect for '{}' (#{uid}): {}",
                            def.name, failure.detail
                        ),
                    )
                    .with_target(format!("affix_slot_{slot_index}"))
                })?;
        }

        if structural && !is_magic && def.group != 0 {
            let duplicate = candidate.rare_affixes.iter().enumerate().any(|(index, id)| {
                index != slot_index as usize
                    && index.is_multiple_of(2) == is_prefix
                    && id.is_some_and(|id| {
                        AFFIX_CREATION_DEFINITIONS.iter().any(|peer| {
                            peer.kind == kind_str
                                && peer.id == u32::from(id)
                                && peer.group == def.group
                        })
                    })
            });
            if duplicate {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionStatOutOfRange,
                    "duplicate_affix_group",
                    format!(
                        "Another {kind_str} slot already uses affix group {}.",
                        def.group
                    ),
                )
                .with_target(format!("affix_slot_{slot_index}")));
            }
        }

        let prev_affix_id = if is_magic {
            if is_prefix {
                candidate.magic_prefix
            } else {
                candidate.magic_suffix
            }
        } else {
            candidate.rare_affixes[slot_index as usize]
        };
        if apply_effects && let Some(old_id) = prev_affix_id.filter(|&id| id > 0 && id != uid) {
            remove_replaced_affix_effects(candidate, is_magic, slot_index, old_id);
        }

        if is_magic {
            if is_prefix {
                candidate.magic_prefix = Some(uid);
                if candidate.magic_suffix.is_none() {
                    candidate.magic_suffix = Some(0);
                }
            } else {
                candidate.magic_suffix = Some(uid);
                if candidate.magic_prefix.is_none() {
                    candidate.magic_prefix = Some(0);
                }
            }
        } else {
            candidate.rare_affixes[slot_index as usize] = Some(uid);
        }

        if apply_effects {
            for modifier in def
                .modifiers
                .iter()
                .filter(|m| {
                    !structural
                        || (m.code != policy::UNIQUE_SOCKET_PROPERTY.0
                            && !is_charged_modifier(m)
                            && !is_class_skill_modifier(m)
                            && FlatDamageAffix::for_modifier(m).is_none()
                            && !uses_damage_group_path(m))
                })
            {
                if structural
                    && let Some(trigger) =
                        ItemBuilder::selected_trigger_property(modifier, &AffixRoll::Maximum)
                            .map_err(|failure| {
                                ActionRejection::new(
                                    RejectionCode::RejectionStatOutOfRange,
                                    failure.code,
                                    format!(
                                        "Cannot apply trigger for '{}' (#{uid}): {}",
                                        def.name, failure.detail
                                    ),
                                )
                                .with_target(format!("affix_slot_{slot_index}"))
                            })?
                {
                    append_affix_property(candidate, trigger);
                    continue;
                }
                for stat in modifier.stats {
                    let Some((min_v, max_v, save_add)) = stat_value_bounds(stat.stat_id) else {
                        continue;
                    };
                    let val = stat.max.clamp(min_v, max_v);
                    let stat_name = crate::data::stat_costs::STAT_COSTS
                        .iter()
                        .find(|s| s.id == stat.stat_id)
                        .map(|s| s.name.to_string())
                        .unwrap_or_else(|| format!("stat_{}", stat.stat_id));
                    append_affix_property(
                        candidate,
                        ItemProperty::new(
                            stat.stat_id,
                            stat_name,
                            stat.param,
                            val + save_add,
                            val,
                            Default::default(),
                        ),
                    );
                }
            }
        }
    } else if is_magic {
        let prev_id = if is_prefix {
            candidate.magic_prefix
        } else {
            candidate.magic_suffix
        };
        if apply_effects && let Some(old_id) = prev_id.filter(|&id| id > 0) {
            remove_replaced_affix_effects(candidate, true, slot_index, old_id);
        }
        if is_prefix {
            candidate.magic_prefix = Some(0);
            if candidate.magic_suffix.is_none() {
                candidate.magic_suffix = Some(0);
            }
        } else {
            candidate.magic_suffix = Some(0);
            if candidate.magic_prefix.is_none() {
                candidate.magic_prefix = Some(0);
            }
        }
    } else {
        let prev_id = candidate.rare_affixes[slot_index as usize];
        if apply_effects && let Some(old_id) = prev_id.filter(|&id| id > 0) {
            remove_replaced_affix_effects(candidate, false, slot_index, old_id);
        }
        candidate.rare_affixes[slot_index as usize] = None;
    }

    Ok(())
}

/// Builds the Rare/Crafted prefix/suffix name catalog (`rare_name_1` and `rare_name_2`).
pub fn build_rare_name_catalog() -> Vec<RareNameCatalogEntryView> {
    let mut entries = Vec::new();
    let suffix_len = RARE_SUFFIXES.len();
    for (idx, key) in RARE_SUFFIXES.iter().enumerate() {
        if key.is_empty() {
            continue;
        }
        let id = (idx + 1) as i32;
        entries.push(RareNameCatalogEntryView {
            id,
            is_prefix: false,
            name_en: crate::localization::get_loc(key, "en").to_string(),
            name_ko: crate::localization::get_loc(key, "ko").to_string(),
        });
    }
    for (idx, key) in RARE_PREFIXES.iter().enumerate() {
        if key.is_empty() {
            continue;
        }
        let id = (suffix_len + idx + 1) as i32;
        entries.push(RareNameCatalogEntryView {
            id,
            is_prefix: true,
            name_en: crate::localization::get_loc(key, "en").to_string(),
            name_ko: crate::localization::get_loc(key, "ko").to_string(),
        });
    }
    entries
}

/// Updates `rare_name_1` (prefix) and `rare_name_2` (suffix) on a Rare or Crafted item.
pub(crate) fn apply_rare_name_to_item(
    candidate: &mut Item,
    rare_name_1: i32,
    rare_name_2: i32,
    item_index: i32,
) -> Result<(), ActionRejection> {
    if candidate.is_compact || candidate.header.is_compact {
        return Err(ActionRejection::new(
            RejectionCode::RejectionInvalidPlacement,
            "compact_item_has_no_rare_name",
            format!("Compact item #{item_index} does not support rare name editing."),
        )
        .with_target("rare_name"));
    }
    if !matches!(
        candidate.header.quality,
        Some(ItemQuality::Rare) | Some(ItemQuality::Crafted)
    ) {
        return Err(ActionRejection::new(
            RejectionCode::RejectionInvalidPlacement,
            "not_rare_or_crafted_item",
            format!("Item #{item_index} is not Rare or Crafted."),
        )
        .with_target("rare_name"));
    }
    let suffix_len = RARE_SUFFIXES.len();
    let total_len = suffix_len + RARE_PREFIXES.len();
    let valid_prefix = usize::try_from(rare_name_1)
        .ok()
        .and_then(|id| id.checked_sub(suffix_len + 1))
        .and_then(|idx| RARE_PREFIXES.get(idx))
        .is_some_and(|k| !k.is_empty())
        && rare_name_1 <= i32::from(u8::MAX)
        && rare_name_1 <= total_len as i32;
    if !valid_prefix {
        return Err(ActionRejection::new(
            RejectionCode::RejectionStatOutOfRange,
            "invalid_rare_name_1",
            format!("Invalid rare prefix ID {rare_name_1}."),
        )
        .with_target("rare_name_1"));
    }
    let valid_suffix = usize::try_from(rare_name_2)
        .ok()
        .and_then(|id| id.checked_sub(1))
        .and_then(|idx| RARE_SUFFIXES.get(idx))
        .is_some_and(|k| !k.is_empty())
        && rare_name_2 <= i32::from(u8::MAX);
    if !valid_suffix {
        return Err(ActionRejection::new(
            RejectionCode::RejectionStatOutOfRange,
            "invalid_rare_name_2",
            format!("Invalid rare suffix ID {rare_name_2}."),
        )
        .with_target("rare_name_2"));
    }
    candidate.rare_name_1 = Some(rare_name_1 as u8);
    candidate.rare_name_2 = Some(rare_name_2 as u8);
    Ok(())
}

/// Builds the socketable rune catalog directly from `d2r-data::item_specs`.
pub fn build_rune_catalog() -> Vec<RuneCatalogEntryView> {
    let mut entries: Vec<RuneCatalogEntryView> = crate::data::item_specs::BASE_ITEM_SPECS
        .iter()
        .filter(|spec| {
            spec.code.len() == 3
                && spec.code.starts_with('r')
                && spec.code[1..].bytes().all(|b| b.is_ascii_digit())
        })
        .map(|spec| {
            let code = spec.code.to_string();
            let upper = code.to_ascii_uppercase();
            let name_en = get_loc(&code, "en").to_string();
            let name_ko = get_loc(&code, "ko").to_string();
            RuneCatalogEntryView {
                code,
                label: format!("{upper} · {name_en}"),
                name_en,
                name_ko,
                req_level: i32::from(spec.req_lvl),
            }
        })
        .collect();
    entries.sort_by(|a, b| a.code.cmp(&b.code));
    entries
}

/// Computes the allowed quality conversion targets for an editable white item.
pub fn allowed_white_quality_targets(
    item: &Item,
    policy: super::ItemEditPolicy,
) -> Vec<ItemQualityKind> {
    if policy != super::ItemEditPolicy::Editable {
        return Vec::new();
    }
    if item.is_compact || item.header.is_compact || item.header.is_runeword {
        return Vec::new();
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
        return Vec::new();
    }

    let base = item.code.trim();
    let types = type_hierarchy::get_all_item_types(base);
    if types
        .iter()
        .any(|t| matches!(*t, "char" | "scha" | "mcha" | "lcha"))
    {
        return vec![ItemQualityKind::QualityMagic, ItemQualityKind::QualityUnique];
    }
    if types.contains(&"jewl") {
        return vec![
            ItemQualityKind::QualityMagic,
            ItemQualityKind::QualityRare,
            ItemQualityKind::QualityUnique,
        ];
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

    let has_crafted_recipe = CRAFTED_CREATION_TEMPLATES.iter().any(|recipe| {
        recipe.allowed_type.map_or_else(
            || recipe.allowed_codes.contains(&base),
            |kind| types.contains(&kind),
        )
    });
    if has_crafted_recipe {
        targets.push(ItemQualityKind::QualityCrafted);
    }
    targets.push(ItemQualityKind::QualityUnique);
    targets
}

/// Returns quality conversion targets permitted when Free mode is enabled for the quality field.
/// For charms (`cm1`/`cm2`/`cm3`) and jewels (`jew`), expands targets to include out-of-game
/// `Normal`, `Rare`, and `Crafted` layouts supported by the V3 serializer.
pub fn allowed_free_quality_targets(
    item: &Item,
    policy: super::ItemEditPolicy,
) -> Vec<ItemQualityKind> {
    let legit = allowed_white_quality_targets(item, policy);
    if legit.is_empty() {
        return legit;
    }
    let types = type_hierarchy::get_all_item_types(item.code.trim());
    if types
        .iter()
        .any(|t| matches!(*t, "char" | "scha" | "mcha" | "lcha" | "jewl"))
    {
        return vec![
            ItemQualityKind::QualityNormal,
            ItemQualityKind::QualityMagic,
            ItemQualityKind::QualityRare,
            ItemQualityKind::QualityCrafted,
            ItemQualityKind::QualityUnique,
        ];
    }
    legit
}

pub fn resolve_unique_template_version(item: &Item) -> String {
    if item.header.save_is_alpha {
        "alpha-v105".to_string()
    } else {
        "d2r-v105".to_string()
    }
}

fn build_v3_unique_effects(item: &Item) -> Vec<super::ItemUniqueEffectView> {
    let Ok(plan) = ItemBuilder::unique_effect_plan(item, None) else {
        return Vec::new();
    };
    let version = resolve_unique_template_version(item);
    plan.properties
        .into_iter()
        .map(|effect| {
            let property = effect.property;
            super::ItemUniqueEffectView {
                stat_id: property.stat_id as i32,
                param: property.param as i32,
                name: property.name.clone(),
                label_ko: super::stat_label_ko(property.stat_id),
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

pub fn build_item_unique_effects(item: &Item) -> Vec<super::ItemUniqueEffectView> {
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
        out.push(super::ItemUniqueEffectView {
            stat_id: sr.stat_id as i32,
            param: eff_param as i32,
            name: sc.name.to_string(),
            label_ko: super::stat_label_ko(sr.stat_id),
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
        if let Some(prop) = super::shop_make_property(sr.stat_id, min_val, eff_param) {
            super::insert_property_before_terminator(&mut candidate.properties, prop.clone());
            super::insert_property_before_terminator(&mut candidate.stats.properties, prop);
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

pub fn build_unique_catalog() -> Vec<super::UniqueCatalogEntryView> {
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
        entries.push(super::UniqueCatalogEntryView {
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

fn preserve_conversion_wear(source: &Item, converted: &mut Item) -> Result<(), ActionRejection> {
    let (Some(source_base @ 1..), Some(current), Some(target_base @ 1..)) = (
        source.body.max_durability,
        source.body.current_durability,
        converted.body.max_durability,
    ) else {
        return Ok(());
    };
    if !is_explicit_v105(source)
        || converted.properties.iter().any(|row| row.stat_id == 152 && row.value > 0)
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
    let policy = super::item_edit_policy(item);
    if policy != super::ItemEditPolicy::Editable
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
    let saved_id = item.header.id.or(item.id).unwrap_or_else(|| {
        u32::from(item_level).wrapping_add(item_index.max(0) as u32)
    });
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
                        super::shop_make_property(sr.stat_id, effective_val, effective_param)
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
    converted.x = item.x;
    converted.y = item.y;
    converted.page = item.page;
    converted.location = item.location;
    converted.mode = item.mode;
    converted.header.x = item.header.x;
    converted.header.y = item.header.y;
    converted.header.page = item.header.page;
    converted.header.location = item.header.location;
    converted.header.mode = item.header.mode;
    converted.body.x = item.body.x;
    converted.body.y = item.body.y;
    converted.body.page = item.body.page;
    converted.body.location = item.body.location;
    converted.body.mode = item.body.mode;
    if let Some(aux) = converted.body.d2r_v3_auxiliary.as_mut() {
        aux.stored_in = item
            .body
            .d2r_v3_auxiliary
            .as_ref()
            .and_then(|a| a.stored_in);
        aux.alignment_padding = None;
    }
    converted.socketed_items = item.socketed_items.clone();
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
    let policy = super::item_edit_policy(item);
    let allowed = if allow_free_quality {
        allowed_free_quality_targets(item, policy)
    } else {
        allowed_white_quality_targets(item, policy)
    };
    if !allowed.contains(&target_quality) {
        let free_hint = if !allow_free_quality
            && allowed_free_quality_targets(item, policy).contains(&target_quality)
        {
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
    let types = type_hierarchy::get_all_item_types(base);
    let mut override_crafted_quality = false;

    let kind = match target_quality {
        ItemQualityKind::QualityLow => ManufactureKind::ManufactureLowQuality { subtype: 0 },
        ItemQualityKind::QualityNormal => ManufactureKind::ManufactureNormal,
        ItemQualityKind::QualitySuperior => ManufactureKind::ManufactureSuperior { subtype: 2 },
        ItemQualityKind::QualityMagic => {
            let (prefixes, suffixes) = deterministic_affix_pair(base, false);
            ManufactureKind::ManufactureMagic {
                prefix_id: prefixes.first().map(|&id| i32::from(id)),
                suffix_id: suffixes.first().map(|&id| i32::from(id)),
            }
        }
        ItemQualityKind::QualityRare => {
            let (prefixes, suffixes) = deterministic_affix_pair(base, true);
            ManufactureKind::ManufactureRare {
                prefix_ids: prefixes.into_iter().map(i32::from).collect(),
                suffix_ids: suffixes.into_iter().map(i32::from).collect(),
            }
        }
        ItemQualityKind::QualityCrafted => {
            if let Some(recipe) = CRAFTED_CREATION_TEMPLATES.iter().find(|r| {
                r.allowed_type.map_or_else(
                    || r.allowed_codes.contains(&base),
                    |k| types.contains(&k),
                )
            }) {
                let (prefixes, suffixes) = deterministic_affix_pair(base, true);
                ManufactureKind::ManufactureCrafted {
                    recipe_id: recipe.id as i32,
                    prefix_ids: prefixes.into_iter().map(i32::from).collect(),
                    suffix_ids: suffixes.into_iter().map(i32::from).collect(),
                }
            } else if allow_free_quality {
                let (prefixes, suffixes) = deterministic_affix_pair(base, true);
                override_crafted_quality = true;
                ManufactureKind::ManufactureRare {
                    prefix_ids: prefixes.into_iter().map(i32::from).collect(),
                    suffix_ids: suffixes.into_iter().map(i32::from).collect(),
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

    let saved_id = item.header.id.or(item.id).unwrap_or_else(|| {
        u32::from(item_level).wrapping_add(item_index.max(0) as u32)
    });
    let mut converted = manufacture_v3_item(&spec, saved_id)?;
    if override_crafted_quality {
        converted.header.quality = Some(ItemQuality::Crafted);
    }
    converted.x = item.x;
    converted.y = item.y;
    converted.page = item.page;
    converted.location = item.location;
    converted.mode = item.mode;
    converted.header.x = item.header.x;
    converted.header.y = item.header.y;
    converted.header.page = item.header.page;
    converted.header.location = item.header.location;
    converted.header.mode = item.header.mode;
    converted.body.x = item.body.x;
    converted.body.y = item.body.y;
    converted.body.page = item.body.page;
    converted.body.location = item.body.location;
    converted.body.mode = item.body.mode;
    if let Some(aux) = converted.body.d2r_v3_auxiliary.as_mut() {
        aux.stored_in = item
            .body
            .d2r_v3_auxiliary
            .as_ref()
            .and_then(|a| a.stored_in);
        aux.alignment_padding = None;
    }
    converted.socketed_items = item.socketed_items.clone();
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
