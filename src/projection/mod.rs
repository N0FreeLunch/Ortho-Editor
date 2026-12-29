//! Rust-as-Store projection layer and `elm_rs` protocol boundary for Ortho Editor.
//!
//! This module projects parsed save data into immutable `SessionView` snapshots for Elm,
//! accepts typed `UiIntent` commands, validates invariants in Rust, and exports the
//! single-source-of-truth Elm `Generated.Protocol` module via `elm_rs`.

mod export;
mod forge_bounds;
pub mod host;
pub mod manufacture;
pub mod merc;
pub mod shop_grid;
mod skills;
pub mod symmetry_fidelity;

pub use shop_grid::{PlacedShopTile, ShopGridSpecView, ShopTileFootprint};
pub use symmetry_fidelity::{
    EditSymmetryContractRow, EditSymmetryFidelityReport, compute_edit_symmetry_fidelity,
    edit_symmetry_contracts,
};

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use elm_rs::{Elm, ElmDecode, ElmEncode};
use serde::{Deserialize, Serialize};

use validator::Validate;

use self::manufacture::{
    ManufactureAffixRoll, ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy, ManufactureStaffmodView,
    compute_item_max_sockets, sync_item_legacy_mirrors,
};
use crate::data::item_specs::{DEFAULT_BELT_ROWS, get_equipped_belt_rows};
use crate::domain::character::skills::{SKILL_SECTION_LEN, SkillSection, parse_skill_section};
use crate::domain::contracts::NumericOp;
use crate::domain::contracts::character::{
    CharacterMutationContract, CharacterWireDto, LevelValue, StashGoldValue, StatPointValue,
};
use crate::domain::forensic::v105::mercenary::MercenaryState;
use crate::domain::item::ItemEditorExt;
use crate::domain::item::builder::ItemBuilder;
use crate::domain::item::entity::ItemBitRange;
use crate::domain::item::image::{ItemImageCatalog, ItemImageKey, resolve_item_image};
use crate::domain::item::stream::{ItemContainer, PlayerItemStream};
use crate::domain::stats::entity::ItemProperty;
use crate::verify::alpha_inventory_routing::is_belt_consumable;
use crate::domain::progression::Progression;
use crate::domain::progression::axiom::{
    PROG_START_FILE, V105WaypointAxiom, V105_NPC_OFFSET, V105_WAYPOINT_OFFSET,
};
use crate::domain::progression::waypoint::WaypointSet;
use crate::engine::character_sheet::{
    Difficulty, calculate_combat_sheet,
};
use crate::engine::formatter::{equipped_set_member_ids, format_item, format_item_with_set_members};
use crate::localization::get_loc;
use crate::engine::mercenary_items::{collect_mercenary_items, mercenary_item_slot};
use crate::inventory::get_item_size;
use crate::item::{HuffmanTree, Item, ItemQuality};
use crate::save::{AttributeSection, Save, class_name, map_core_sections};

/// Compute `(min_logical, max_logical, save_add)` for a stat ID from `STAT_COSTS`.
/// Returns `None` for unknown stats, `save_bits == 0`, or the `511` terminator.
fn stat_value_bounds(stat_id: u32) -> Option<(i32, i32, i32)> {
    if stat_id == 511 {
        return None;
    }
    let save_bits = crate::domain::stats::stat_save_bits(stat_id)?;
    if save_bits == 0 {
        return None;
    }
    let save_add = crate::domain::stats::stat_save_add(stat_id).unwrap_or(0);
    let raw_max: i64 = (1i64 << save_bits.min(31)) - 1;
    let min_val = (-i64::from(save_add)).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    let max_val = (raw_max - i64::from(save_add)).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    Some((min_val, max_val, save_add))
}

/// Active difficulty tab for resistance projection and progression editing.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Elm, ElmEncode, ElmDecode,
)]
pub enum DifficultyMode {
    Normal,
    Nightmare,
    Hell,
}

impl DifficultyMode {
    pub fn as_index(self) -> u8 {
        match self {
            DifficultyMode::Normal => 0,
            DifficultyMode::Nightmare => 1,
            DifficultyMode::Hell => 2,
        }
    }

    pub fn to_sheet_difficulty(self) -> Difficulty {
        match self {
            DifficultyMode::Normal => Difficulty::Normal,
            DifficultyMode::Nightmare => Difficulty::Nightmare,
            DifficultyMode::Hell => Difficulty::Hell,
        }
    }
}

/// Skill allocation rule mode used by the editor.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode,
)]
pub enum EditMode {
    #[default]
    Legit,
    Free,
}

/// Effective and capped resistance summary for the selected difficulty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct ResistanceCardView {
    pub difficulty: DifficultyMode,
    pub fire: i32,
    pub cold: i32,
    pub light: i32,
    pub poison: i32,
    pub fire_cap: i32,
    pub cold_cap: i32,
    pub light_cap: i32,
    pub poison_cap: i32,
    pub anya_bonus: i32,
    pub difficulty_penalty: i32,
}

/// Core character statistics projected for View A and View B.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct CharacterStatsView {
    pub strength_base: i32,
    pub strength_bonus: i32,
    pub dexterity_base: i32,
    pub dexterity_bonus: i32,
    pub vitality_base: i32,
    pub vitality_bonus: i32,
    pub energy_base: i32,
    pub energy_bonus: i32,
    pub life: i32,
    pub max_life: i32,
    pub mana: i32,
    pub max_mana: i32,
    pub stamina: i32,
    pub max_stamina: i32,
    pub unspent_stat_points: i32,
    pub unspent_skill_points: i32,
    pub gold_inventory: i32,
    pub gold_stash: i32,
    pub active_skill_count: i32,
    #[serde(default)]
    pub fcr: i32,
    #[serde(default)]
    pub fhr: i32,
    #[serde(default)]
    pub frw: i32,
    #[serde(default)]
    pub ias: i32,
    #[serde(default)]
    pub magic_find: i32,
    #[serde(default)]
    pub all_skills_bonus: i32,
    #[serde(default)]
    pub stat_points_rule_cap: i32,
    #[serde(default)]
    pub stat_points_invested: i32,
    #[serde(default)]
    pub life_pure: i32,
    #[serde(default)]
    pub life_bonus: i32,
    #[serde(default)]
    pub mana_pure: i32,
    #[serde(default)]
    pub mana_bonus: i32,
    #[serde(default)]
    pub stamina_pure: i32,
    #[serde(default)]
    pub stamina_bonus: i32,
}

/// Computed skill damage breakdown (pure skill + synergy + mastery + item elemental bonuses).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct SkillDamageView {
    pub elem_type: String,
    pub pure_min: i32,
    pub pure_max: i32,
    pub synergy_pct: i32,
    pub synergy_bonus_min: i32,
    pub synergy_bonus_max: i32,
    pub gear_bonus_min: i32,
    pub gear_bonus_max: i32,
    #[serde(default)]
    pub mastery_pct: i32,
    #[serde(default)]
    pub mastery_bonus_min: i32,
    #[serde(default)]
    pub mastery_bonus_max: i32,
    #[serde(default)]
    pub item_elem_skill_bonus: i32,
    #[serde(default)]
    pub item_elem_dmg_pct: i32,
    #[serde(default)]
    pub item_elem_dmg_bonus_min: i32,
    #[serde(default)]
    pub item_elem_dmg_bonus_max: i32,
    pub total_min: i32,
    pub total_max: i32,
    pub preview_only: bool,
}

/// Projected class skill node for the 30-skill tree in View B.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct SkillNodeView {
    pub skill_id: i32,
    pub slot_index: i32,
    pub tree_index: i32,
    pub row: i32,
    pub col: i32,
    pub name_en: String,
    pub name_ko: String,
    pub req_level: i32,
    pub level: i32,
    pub bonus_level: i32,
    #[serde(default)]
    pub desc_en: String,
    #[serde(default)]
    pub desc_ko: String,
    #[serde(default)]
    pub prereq_ids: Vec<i32>,
    #[serde(default)]
    pub synergy_ids: Vec<i32>,
    #[serde(default)]
    pub unlock_ids: Vec<i32>,
    #[serde(default)]
    pub damage: Option<SkillDamageView>,
}

/// Editable character profile/attribute fields mapped onto Rust `CharacterMutationContract`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub enum CharacterField {
    Level,
    Strength,
    Dexterity,
    Vitality,
    Energy,
    StatPoints,
    GoldCharacter,
    GoldStash,
}

/// Authoritative schema bounds projected by Rust for schema-guided draft UI controls.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct CharacterSchemaView {
    pub name_min_len: i32,
    pub name_max_len: i32,
    pub level_min: i32,
    pub level_max: i32,
    pub stat_min: i32,
    pub stat_max: i32,
    pub stat_points_min: i32,
    pub stat_points_max: i32,
    pub gold_character_max: i32,
    pub gold_stash_max: i32,
    #[serde(default)]
    pub class_base_str: i32,
    #[serde(default)]
    pub class_base_dex: i32,
    #[serde(default)]
    pub class_base_vit: i32,
    #[serde(default)]
    pub class_base_ene: i32,
    #[serde(default)]
    pub item_defense_max: i32,
    #[serde(default)]
    pub item_quantity_max: i32,
    #[serde(default)]
    pub skill_legit_max: i32,
    #[serde(default)]
    pub skill_free_max: i32,
    #[serde(default)]
    pub xp_thresholds: Vec<f64>,
}

/// Item counts across player containers, temporary dock, and mercenary slots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct ContainerCountsView {
    pub equipment: i32,
    pub inventory: i32,
    pub belt: i32,
    pub stash: i32,
    pub cube: i32,
    pub temp_inventory: i32,
    pub unknown: i32,
    pub mercenary: i32,
}

/// Derived mercenary combat statistics including gear and aura bonuses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct MercStatsView {
    pub level: i32,
    pub base_str: i32,
    pub bonus_str: i32,
    pub base_dex: i32,
    pub bonus_dex: i32,
    pub base_life: i32,
    pub bonus_life: i32,
    pub base_def: i32,
    pub bonus_def: i32,
    pub fire_res: i32,
    pub cold_res: i32,
    pub light_res: i32,
    pub poison_res: i32,
    pub innate_aura: String,
    pub equipment_auras: Vec<String>,
}

/// Replaced (dismissed) mercenary metadata retained in Zone 4 staging until restored or cleared.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct DismissedMercView {
    pub act_index: i32,
    pub class_name: String,
    pub subtype_name: String,
    pub level: i32,
    pub remaining_items: i32,
}

/// Selectable mercenary name option for the active Act.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct MercNameOptionView {
    pub id: i32,
    pub name: String,
    pub name_ko: String,
}

/// Selectable mercenary skill/subtype option for the active Act.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct MercSubtypeOptionView {
    pub subtype_id: i32,
    pub label: String,
    pub label_ko: String,
    pub skill: String,
    pub skill_ko: String,
}

/// Mercenary header identity and equipped item count.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct MercSummaryView {
    pub hired: bool,
    pub act_index: i32,
    pub class_name: String,
    #[serde(default)]
    pub subtype_id: i32,
    pub subtype_name: String,
    #[serde(default)]
    pub available_subtypes: Vec<MercSubtypeOptionView>,
    #[serde(default)]
    pub name_id: i32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub name_ko: String,
    #[serde(default)]
    pub available_names: Vec<MercNameOptionView>,
    pub experience: i32,
    pub stats: MercStatsView,
    pub equipped_count: i32,
    pub persistence_supported: bool,
    pub preview_only_reason: Option<String>,
    #[serde(default)]
    pub dismissed: Option<DismissedMercView>,
}

/// Canonical quest definition projected from `d2r-data` (`V105_QUESTS`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct QuestCatalogEntryView {
    pub key: String,
    pub act: i32,
    pub index: i32,
    pub name: String,
    #[serde(default)]
    pub name_ko: String,
    #[serde(default)]
    pub desc_en: String,
    #[serde(default)]
    pub desc_ko: String,
}

/// Coarse semantic progression stage derived from the 16-bit quest state word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub enum QuestSemanticStatusView {
    QuestUnstarted,
    QuestInProgress,
    QuestRewardPending,
    QuestCompleted,
}

/// Per-quest semantic status and raw 16-bit state for a single difficulty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct QuestStateEntryView {
    pub key: String,
    pub status: QuestSemanticStatusView,
    pub raw_state: i32,
}

/// Canonical waypoint definition projected from `d2r-data` (`WAYPOINTS`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct WaypointCatalogEntryView {
    pub bit: i32,
    pub act: i32,
    pub index: i32,
    pub name: String,
    #[serde(default)]
    pub name_ko: String,
}

/// Quest and waypoint completion projection across all three difficulties.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct ProgressionSummaryView {
    pub is_expansion: bool,
    #[serde(default)]
    pub waypoint_mode: EditMode,
    pub total_quests_per_difficulty: i32,
    pub total_waypoints_per_difficulty: i32,
    pub quest_catalog: Vec<QuestCatalogEntryView>,
    pub waypoint_catalog: Vec<WaypointCatalogEntryView>,
    pub normal_quests_completed: Vec<String>,
    pub nightmare_quests_completed: Vec<String>,
    pub hell_quests_completed: Vec<String>,
    #[serde(default)]
    pub normal_quest_states: Vec<QuestStateEntryView>,
    #[serde(default)]
    pub nightmare_quest_states: Vec<QuestStateEntryView>,
    #[serde(default)]
    pub hell_quest_states: Vec<QuestStateEntryView>,
    pub normal_waypoints_active: Vec<i32>,
    pub nightmare_waypoints_active: Vec<i32>,
    pub hell_waypoints_active: Vec<i32>,
}

/// Projected set bonus tier for an item tooltip (`2 items`, `3 items`, or full set).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct SetBonusView {
    pub active: bool,
    pub required_count: i32,
    pub lines: Vec<String>,
    #[serde(default)]
    pub lines_ko: Vec<String>,
}

pub const SHARED_STASH_INDEX_BASE: i32 = 100_000;
pub const SHARED_STASH_PAGE_STRIDE: i32 = 1_000;

/// Returns the 0-based normal shared stash page index for `SharedStash1..=SharedStash5`.
pub enum ForgeItemTarget {
    Character(usize),
    SharedStash { page_idx: usize, item_idx: usize },
}

fn shared_stash_item_mut(
    stash: &mut crate::domain::stash::SharedStash,
    page_idx: usize,
    item_idx: usize,
) -> Option<&mut Item> {
    let page = stash.pages.get_mut(page_idx)?;
    match &mut page.body {
        crate::domain::stash::SharedStashPageBody::Items { items, .. } => items.get_mut(item_idx),
        _ => None,
    }
}

fn shared_stash_page_index(kind: ContainerKind) -> Option<usize> {
    match kind {
        ContainerKind::SharedStash1 => Some(0),
        ContainerKind::SharedStash2 => Some(1),
        ContainerKind::SharedStash3 => Some(2),
        ContainerKind::SharedStash4 => Some(3),
        ContainerKind::SharedStash5 => Some(4),
        _ => None,
    }
}

/// Returns the `ContainerKind` corresponding to a 0-based normal shared stash page index.
pub fn container_kind_for_shared_page(page_idx: usize) -> Option<ContainerKind> {
    match page_idx {
        0 => Some(ContainerKind::SharedStash1),
        1 => Some(ContainerKind::SharedStash2),
        2 => Some(ContainerKind::SharedStash3),
        3 => Some(ContainerKind::SharedStash4),
        4 => Some(ContainerKind::SharedStash5),
        _ => None,
    }
}

/// Encodes a `(page_index, local_item_index)` pair into a non-overlapping virtual item index.
pub fn encode_shared_stash_item_index(page_idx: usize, item_idx: usize) -> i32 {
    SHARED_STASH_INDEX_BASE
        + (page_idx as i32) * SHARED_STASH_PAGE_STRIDE
        + (item_idx as i32)
}

/// Decodes a virtual shared stash item index back into `(page_index, local_item_index)`.
pub fn decode_shared_stash_item_index(item_index: i32) -> Option<(usize, usize)> {
    if item_index < SHARED_STASH_INDEX_BASE {
        return None;
    }
    let rel = item_index - SHARED_STASH_INDEX_BASE;
    let page_idx = (rel / SHARED_STASH_PAGE_STRIDE) as usize;
    let item_idx = (rel % SHARED_STASH_PAGE_STRIDE) as usize;
    Some((page_idx, item_idx))
}

/// Authoritative container classification projected by Rust for View A/B placement and intents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub enum ContainerKind {
    Stash,
    SharedStash1,
    SharedStash2,
    SharedStash3,
    SharedStash4,
    SharedStash5,
    Inventory,
    TempInventory,
    Cube,
    Belt,
    Equipment,
    MercEquipment,
    MercReplaced,
    Cursor,
    Shop,
    UnknownContainer,
}

impl ContainerKind {
    pub fn from_item_container(container: ItemContainer) -> Self {
        match container {
            ItemContainer::Equipment => ContainerKind::Equipment,
            ItemContainer::Inventory => ContainerKind::Inventory,
            ItemContainer::Belt => ContainerKind::Belt,
            ItemContainer::Stash => ContainerKind::Stash,
            ItemContainer::Cube => ContainerKind::Cube,
            ItemContainer::Unknown => ContainerKind::UnknownContainer,
        }
    }

    pub fn as_label(self) -> &'static str {
        match self {
            ContainerKind::Stash => "stash",
            ContainerKind::SharedStash1 => "shared_stash_1",
            ContainerKind::SharedStash2 => "shared_stash_2",
            ContainerKind::SharedStash3 => "shared_stash_3",
            ContainerKind::SharedStash4 => "shared_stash_4",
            ContainerKind::SharedStash5 => "shared_stash_5",
            ContainerKind::Inventory => "inventory",
            ContainerKind::TempInventory => "temp_inventory",
            ContainerKind::Cube => "cube",
            ContainerKind::Belt => "belt",
            ContainerKind::Equipment => "equipment",
            ContainerKind::MercEquipment => "merc_equipment",
            ContainerKind::MercReplaced => "merc_replaced",
            ContainerKind::Cursor => "cursor",
            ContainerKind::Shop => "shop",
            ContainerKind::UnknownContainer => "unknown",
        }
    }
}

/// Authoritative item quality / tier classification projected by Rust.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub enum ItemQualityKind {
    QualityLow,
    QualityNormal,
    QualitySuperior,
    QualityMagic,
    QualitySet,
    QualityRare,
    QualityUnique,
    QualityCrafted,
    QualityRuneword,
    QualityUnknown,
}

impl ItemQualityKind {
    // The order determines seed assignment during a full shop reroll.
    const SHOP_ROLL_QUALITIES: [Self; 4] = [
        Self::QualityMagic,
        Self::QualityRare,
        Self::QualityCrafted,
        Self::QualityUnique,
    ];

    pub fn from_item(quality: Option<ItemQuality>, is_runeword: bool) -> Self {
        if is_runeword {
            return ItemQualityKind::QualityRuneword;
        }
        match quality {
            Some(ItemQuality::Low) => ItemQualityKind::QualityLow,
            Some(ItemQuality::Normal) => ItemQualityKind::QualityNormal,
            Some(ItemQuality::High) => ItemQualityKind::QualitySuperior,
            Some(ItemQuality::Magic) => ItemQualityKind::QualityMagic,
            Some(ItemQuality::Set) => ItemQualityKind::QualitySet,
            Some(ItemQuality::Rare) => ItemQualityKind::QualityRare,
            Some(ItemQuality::Unique) => ItemQualityKind::QualityUnique,
            Some(ItemQuality::Crafted) => ItemQualityKind::QualityCrafted,
            None => ItemQualityKind::QualityUnknown,
        }
    }

    pub fn as_label(self) -> &'static str {
        match self {
            ItemQualityKind::QualityLow => "Low",
            ItemQualityKind::QualityNormal => "Normal",
            ItemQualityKind::QualitySuperior => "Superior",
            ItemQualityKind::QualityMagic => "Magic",
            ItemQualityKind::QualitySet => "Set",
            ItemQualityKind::QualityRare => "Rare",
            ItemQualityKind::QualityUnique => "Unique",
            ItemQualityKind::QualityCrafted => "Crafted",
            ItemQualityKind::QualityRuneword => "Runeword",
            ItemQualityKind::QualityUnknown => "Unknown",
        }
    }
}

/// Target container selection for `UiIntent::SpawnShopItem`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub enum ShopSpawnTarget {
    SpawnAuto,
    SpawnInventory,
    SpawnTempInventory,
}

/// Semantic role of a stat's parameter bits for UI selection/input rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub enum StatParamKind {
    ParamNone,
    ParamRaw,
    ParamClass,
    ParamElement,
    ParamSkillTab,
    ParamSkill,
    ParamPackedSkill,
    ParamMonsterType,
}

impl StatParamKind {
    fn from_tag(tag: &str) -> Self {
        match tag {
            "class" => Self::ParamClass,
            "element" => Self::ParamElement,
            "skill_tab" => Self::ParamSkillTab,
            "skill" => Self::ParamSkill,
            "packed_skill" => Self::ParamPackedSkill,
            "monster_type" => Self::ParamMonsterType,
            "raw" => Self::ParamRaw,
            _ => Self::ParamNone,
        }
    }
}

/// Selectable `(value, label)` choice for parameterized item stats.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct ParamOptionView {
    pub value: i32,
    pub label: String,
    #[serde(default)]
    pub label_ko: String,
}

/// Bit-packing bounds for `ParamPackedSkill` (`skill_id * stride + level`), sourced from `domain::stats::semantics`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct PackedSkillSpecView {
    pub stride: i32,
    pub min_level: i32,
    pub max_level: i32,
}

impl Default for PackedSkillSpecView {
    fn default() -> Self {
        Self {
            stride: crate::domain::stats::semantics::SKILL_PARAM_STRIDE,
            min_level: crate::domain::stats::semantics::SKILL_LEVEL_MIN,
            max_level: crate::domain::stats::semantics::SKILL_LEVEL_MAX,
        }
    }
}

/// Static parameter choice catalogs projected once on initial session load.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct ParamCatalogView {
    #[serde(default)]
    pub classes: Vec<ParamOptionView>,
    #[serde(default)]
    pub elements: Vec<ParamOptionView>,
    #[serde(default)]
    pub skill_tabs: Vec<ParamOptionView>,
    #[serde(default)]
    pub skills: Vec<ParamOptionView>,
    #[serde(default)]
    pub monster_types: Vec<ParamOptionView>,
    #[serde(default)]
    pub packed_skill: PackedSkillSpecView,
}

/// Isolated item-editing draft projected while Item Forge Studio is open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct ItemForgeDraftView {
    pub item_index: i32,
    pub dirty: bool,
    #[serde(default)]
    pub can_undo: bool,
    #[serde(default)]
    pub can_redo: bool,
    pub card: ItemCardView,
}

#[derive(Debug, Clone)]
struct ItemForgeDraft {
    item_index: i32,
    item: Item,
    dirty: bool,
    undo_stack: SnapshotQueue<(Item, bool)>,
    redo_stack: SnapshotQueue<(Item, bool)>,
}

/// Structured property detail projected for the Item Studio Inspector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct ItemPropertyView {
    pub stat_id: i32,
    pub name: String,
    #[serde(default)]
    pub label_ko: String,
    pub value: i32,
    pub param: i32,
    pub param_bits: i32,
    pub min_value: i32,
    pub max_value: i32,
    pub value_label: String,
    pub param_label: String,
    pub param_kind: StatParamKind,
    pub param_preview: Option<String>,
    #[serde(default)]
    pub param_preview_ko: Option<String>,
    #[serde(default)]
    pub charge_skill_id: Option<i32>,
    #[serde(default)]
    pub charge_level: Option<i32>,
    #[serde(default)]
    pub charge_current: Option<i32>,
    #[serde(default)]
    pub charge_max: Option<i32>,
    #[serde(default)]
    pub affix_source: Option<String>,
    #[serde(default)]
    pub affix_min_value: Option<i32>,
    #[serde(default)]
    pub affix_max_value: Option<i32>,
    #[serde(default)]
    pub affix_range_strict: bool,
}

/// Projected gem, rune, or jewel socketed inside a parent item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct SocketedItemView {
    pub code: String,
    pub name_en: String,
    pub name_ko: String,
    pub quality: ItemQualityKind,
    #[serde(default)]
    pub image_url: Option<String>,
    #[serde(default)]
    pub properties: Vec<String>,
    #[serde(default)]
    pub properties_ko: Vec<String>,
}

/// Projected Magic/Rare/Crafted prefix or suffix slot on an item card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct ItemAffixSlotView {
    pub slot_index: i32,
    pub is_prefix: bool,
    #[serde(default)]
    pub affix_id: Option<i32>,
    #[serde(default)]
    pub affix_name: Option<String>,
    #[serde(default)]
    pub affix_name_ko: Option<String>,
    #[serde(default)]
    pub missing_options: bool,
}

/// Spawnable prefix/suffix catalog entry for item affix editing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct AffixCatalogEntryView {
    pub id: i32,
    pub is_prefix: bool,
    pub name: String,
    #[serde(default)]
    pub name_ko: String,
    pub rare: bool,
    #[serde(default)]
    pub group: i32,
    #[serde(default)]
    pub source_version: Option<i32>,
    pub level: i32,
    pub level_req: i32,
    #[serde(default)]
    pub include_types: Vec<String>,
    #[serde(default)]
    pub exclude_types: Vec<String>,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub stat_ids: Vec<i32>,
}

/// Rare/Crafted prefix or suffix name catalog entry (`rare_name_1` / `rare_name_2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct RareNameCatalogEntryView {
    pub id: i32,
    pub is_prefix: bool,
    pub name_en: String,
    pub name_ko: String,
}

/// Socketable rune catalog entry projected from `d2r-data::item_specs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct RuneCatalogEntryView {
    pub code: String,
    pub label: String,
    pub name_en: String,
    pub name_ko: String,
    pub req_level: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct UniqueCatalogEntryView {
    pub id: i32,
    pub base_code: String,
    pub name_en: String,
    pub name_ko: String,
    pub qlvl: i32,
    pub level_req: i32,
    #[serde(default)]
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct RunewordCatalogEntryView {
    pub id: i32,
    pub name_en: String,
    pub name_ko: String,
    pub runes: Vec<String>,
    pub allowed_types: Vec<String>,
    pub excluded_types: Vec<String>,
    pub available_versions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct ItemUniqueEffectView {
    pub stat_id: i32,
    pub param: i32,
    pub name: String,
    pub label_ko: String,
    pub min_value: i32,
    pub max_value: i32,
    pub active_value: Option<i32>,
    pub template_version: String,
}

/// Authoritative editability policy projected by Rust for Item Forge & mutation guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode, Default)]
pub enum ItemEditPolicy {
    #[default]
    Editable,
    QuantityOnly,
    ImmutableCompact,
    ImmutableQuest,
}

/// Projected item summary for View A container grids and View B mercenary slots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct ItemCardView {
    pub index: i32,
    pub code: String,
    pub name_en: String,
    pub name_ko: String,
    pub quality: ItemQualityKind,
    pub container: ContainerKind,
    pub slot_label: Option<String>,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    #[serde(default)]
    pub item_level: i32,
    #[serde(default)]
    pub affix_level: i32,
    #[serde(default)]
    pub base_attributes: Vec<String>,
    #[serde(default)]
    pub base_attributes_ko: Vec<String>,
    pub properties: Vec<String>,
    #[serde(default)]
    pub properties_ko: Vec<String>,
    #[serde(default)]
    pub detailed_properties: Vec<ItemPropertyView>,
    #[serde(default)]
    pub defense: Option<i32>,
    #[serde(default)]
    pub current_durability: Option<i32>,
    #[serde(default)]
    pub max_durability: Option<i32>,
    #[serde(default)]
    pub quantity: Option<i32>,
    #[serde(default)]
    pub max_quantity: Option<i32>,
    #[serde(default)]
    pub is_ethereal: bool,
    #[serde(default)]
    pub set_name: Option<String>,
    #[serde(default)]
    pub set_name_ko: Option<String>,
    #[serde(default)]
    pub set_pieces: Vec<String>,
    #[serde(default)]
    pub set_pieces_ko: Vec<String>,
    #[serde(default)]
    pub piece_set_bonuses: Vec<SetBonusView>,
    #[serde(default)]
    pub set_bonuses: Vec<SetBonusView>,
    #[serde(default)]
    pub socket_count: i32,
    #[serde(default)]
    pub socketed_names: Vec<String>,
    #[serde(default)]
    pub socketed_items: Vec<SocketedItemView>,
    #[serde(default)]
    pub image_url: Option<String>,
    #[serde(default)]
    pub is_belt_consumable: bool,
    #[serde(default)]
    pub is_identified: bool,
    #[serde(default)]
    pub max_sockets: i32,
    #[serde(default)]
    pub item_types: Vec<String>,
    #[serde(default)]
    pub affix_slots: Vec<ItemAffixSlotView>,
    #[serde(default)]
    pub unique_version: Option<String>,
    #[serde(default)]
    pub unique_effects: Vec<ItemUniqueEffectView>,
    #[serde(default)]
    pub rare_name_1: Option<i32>,
    #[serde(default)]
    pub rare_name_2: Option<i32>,
    #[serde(default)]
    pub edit_policy: ItemEditPolicy,
    #[serde(default)]
    pub allowed_quality_targets: Vec<ItemQualityKind>,
    #[serde(default)]
    pub allowed_free_quality_targets: Vec<ItemQualityKind>,
    #[serde(default)]
    pub is_socketable_insert: bool,
    #[serde(default)]
    pub matched_runeword_id: Option<i32>,
    #[serde(default)]
    pub matched_runeword_name_en: Option<String>,
    #[serde(default)]
    pub matched_runeword_name_ko: Option<String>,
    #[serde(default)]
    pub is_runeword_unapplied: bool,
}

/// Valid placement slot projected by Rust for the currently selected move item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct AllowedMoveTargetView {
    pub container: ContainerKind,
    pub x: i32,
    pub y: i32,
}

/// Curated or data-driven item shop catalog entry projected from `d2r-data`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct ShopCatalogItemView {
    pub catalog_id: String,
    pub code: String,
    pub name_en: String,
    pub name_ko: String,
    pub quality: ItemQualityKind,
    pub category: String,
    pub width: i32,
    pub height: i32,
    pub image_url: Option<String>,
    pub summary: String,
    #[serde(default)]
    pub properties: Vec<String>,
    #[serde(default)]
    pub properties_ko: Vec<String>,
}

/// Dynamic, level-distributed rolled item offer projected for the Shop Reroll UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct ShopRolledOfferView {
    pub offer_id: String,
    pub code: String,
    pub name_en: String,
    pub name_ko: String,
    pub quality: ItemQualityKind,
    pub category: String,
    pub item_level: i32,
    pub width: i32,
    pub height: i32,
    pub image_url: Option<String>,
    pub summary: String,
    pub properties: Vec<String>,
    #[serde(default)]
    pub properties_ko: Vec<String>,
}

/// Complete Elm-facing read-only save session snapshot projected by Rust.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct StatCatalogEntryView {
    pub stat_id: i32,
    pub name: String,
    #[serde(default)]
    pub label_ko: String,
    pub min_value: i32,
    pub max_value: i32,
    pub param_bits: i32,
    pub value_label: String,
    pub param_label: String,
    pub param_kind: StatParamKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct SessionView {
    #[serde(default)]
    pub revision: i32,
    pub fixture_label: String,
    pub save_version: i32,
    pub export_supported: bool,
    pub export_unsupported_reason: Option<String>,
    pub item_dialect: String,
    pub char_name: String,
    pub char_class: String,
    pub char_level: i32,
    pub experience: f64,
    #[serde(default)]
    pub original_experience: f64,
    #[serde(default)]
    pub original_level: i32,
    pub is_expansion: bool,
    pub res_difficulty: DifficultyMode,
    pub skill_mode: EditMode,
    #[serde(default)]
    pub stat_mode: EditMode,
    pub dirty: bool,
    pub schema: CharacterSchemaView,
    pub stats: CharacterStatsView,
    pub resistances: ResistanceCardView,
    pub container_counts: ContainerCountsView,
    pub merc: MercSummaryView,
    pub progression: ProgressionSummaryView,
    pub items: Vec<ItemCardView>,
    pub merc_items: Vec<ItemCardView>,
    #[serde(default)]
    pub merc_replaced_items: Vec<ItemCardView>,
    pub temp_items: Vec<ItemCardView>,
    #[serde(default)]
    pub selected_move_item_index: Option<i32>,
    #[serde(default)]
    pub allowed_move_targets: Vec<AllowedMoveTargetView>,
    #[serde(default)]
    pub belt_move_restricted_reason: Option<String>,
    #[serde(default)]
    pub can_undo: bool,
    #[serde(default)]
    pub can_redo: bool,
    #[serde(default)]
    pub active_weapon_set: i32,
    #[serde(default)]
    pub skills: Vec<SkillNodeView>,
    #[serde(default)]
    pub shop_grid: ShopGridSpecView,
    #[serde(default)]
    pub shop_catalog: Vec<ShopCatalogItemView>,
    #[serde(default)]
    pub stat_catalog: Vec<StatCatalogEntryView>,
    #[serde(default)]
    pub param_catalog: ParamCatalogView,
    #[serde(default)]
    pub affix_catalog: Vec<AffixCatalogEntryView>,
    #[serde(default)]
    pub rare_name_catalog: Vec<RareNameCatalogEntryView>,
    #[serde(default)]
    pub rune_catalog: Vec<RuneCatalogEntryView>,
    #[serde(default)]
    pub unique_catalog: Vec<UniqueCatalogEntryView>,
    #[serde(default)]
    pub runeword_catalog: Vec<RunewordCatalogEntryView>,
    #[serde(default)]
    pub active_item_draft: Option<ItemForgeDraftView>,
    #[serde(default)]
    pub shop_ilvl_min: i32,
    #[serde(default)]
    pub shop_ilvl_max: i32,
    #[serde(default)]
    pub shop_rolled_items: Vec<ShopRolledOfferView>,
    #[serde(default)]
    pub is_hardcore: bool,
    #[serde(default)]
    pub shared_stash: Option<SharedStashView>,
}

/// Read-only Chronicle summary projected from a loaded `.d2i` shared stash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct ChronicleSummaryView {
    pub set_count: i32,
    pub unique_count: i32,
    pub runeword_count: i32,
    pub total_records: i32,
}

/// One Normal (`page_type = 0`) shared stash tab projected for Zone 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct SharedStashTabView {
    pub page_index: i32,
    pub label: String,
    pub gold: i32,
    pub items: Vec<ItemCardView>,
}

/// One stackable slot inside the v105 Advanced (`page_type = 1`) shared stash page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct AdvancedStashSlotView {
    pub code: String,
    pub name: String,
    pub category: String,
    pub group: String,
    pub col: i32,
    pub row: i32,
    pub height: i32,
    pub present: bool,
    pub quantity: i32,
    pub image_url: Option<String>,
}

/// Projected shared stash (`.d2i`) state attached to an active `EditorSession`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct SharedStashView {
    pub source_label: String,
    pub source_path: Option<String>,
    pub is_standard_location: bool,
    pub non_standard_warning: Option<String>,
    pub dirty: bool,
    pub total_gold: i32,
    pub normal_tabs: Vec<SharedStashTabView>,
    pub advanced_slots: Vec<AdvancedStashSlotView>,
    pub chronicle_summary: Option<ChronicleSummaryView>,
}

/// An edit of an existing primary property selected by its saved key.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub enum ItemPropertyEdit {
    AdjustPropertyValue { delta: i32 },
    ChangePropertyParam { new_param: i32 },
    RemoveProperty,
}

/// Typed user intents sent from Elm `Main`/`HeadlessHarness` to the Rust store.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub enum UiIntent {
    SelectResDifficulty {
        difficulty: DifficultyMode,
    },
    SelectSkillMode {
        mode: EditMode,
    },
    SelectStatMode {
        mode: EditMode,
    },
    SelectWaypointMode {
        mode: EditMode,
    },
    SetAffixRangeStrict {
        item_index: i32,
        stat_id: i32,
        param: i32,
        strict: bool,
    },
    ResetStats,
    SyncStatPointsToRules,
    SetMercLevel {
        level: i32,
    },
    SelectMercAct {
        act_index: i32,
    },
    SelectMercSubtype {
        act_index: i32,
        subtype_id: i32,
    },
    SelectMercName {
        name_id: i32,
    },
    RestoreReplacedMerc,
    ClearReplacedMerc {
        reclaim_to_storage: bool,
    },
    SetCharacterField {
        field: CharacterField,
        value: i32,
    },
    SetCharacterExperience {
        experience: f64,
    },
    RestoreOriginalExperience,
    SetCharacterName {
        name: String,
    },
    ToggleQuest {
        difficulty: DifficultyMode,
        key: String,
    },
    SetQuestSemanticStatus {
        difficulty: DifficultyMode,
        key: String,
        status: QuestSemanticStatusView,
    },
    SetQuestsBatch {
        difficulty: DifficultyMode,
        keys: Vec<String>,
        completed: bool,
    },
    SetAllDiffQuests {
        completed: bool,
    },
    ToggleWaypoint {
        difficulty: DifficultyMode,
        bit: i32,
    },
    SetWaypointsBatch {
        difficulty: DifficultyMode,
        bits: Vec<i32>,
        active: bool,
    },
    SetAllDiffWaypoints {
        active: bool,
    },
    SelectItemForMove {
        item_index: Option<i32>,
    },
    MoveItem {
        item_index: i32,
        target_container: ContainerKind,
        x: i32,
        y: i32,
    },
    Undo,
    Redo,
    ClearTempInventory,
    ToggleWeaponSwap,
    DisposeHeldItem,
    AdjustSkillRank {
        skill_id: i32,
        delta: i32,
    },
    ResetSkills,
    SpawnShopItem {
        catalog_id: String,
        target_container: ShopSpawnTarget,
    },
    RerollShop {
        ilvl_min: i32,
        ilvl_max: i32,
        #[serde(default)]
        quality: Option<ItemQualityKind>,
    },
    BuyRolledShopItem {
        offer_id: String,
        target_container: ShopSpawnTarget,
    },
    ManufactureItem {
        spec: ManufactureItemSpec,
        target_container: ShopSpawnTarget,
    },
    SetItemIdentified {
        item_index: i32,
        is_identified: bool,
        #[serde(default)]
        lossy: bool,
    },
    SetItemSockets {
        item_index: i32,
        sockets: i32,
    },
    InsertSocketedRune {
        item_index: i32,
        rune_code: String,
    },
    ClearSocketedItems {
        item_index: i32,
    },
    SetItemSingleSkillBonus {
        item_index: i32,
        skill_id: i32,
        bonus: i32,
    },
    SetItemSkillCharges {
        item_index: i32,
        skill_id: i32,
        level: i32,
        current: i32,
    },
    SetItemAffixSlot {
        item_index: i32,
        slot_index: i32,
        affix_id: Option<i32>,
        apply_effects: bool,
    },
    SetItemRareName {
        item_index: i32,
        rare_name_1: i32,
        rare_name_2: i32,
    },
    SetItemQuality {
        item_index: i32,
        quality: ItemQualityKind,
        #[serde(default)]
        allow_free_quality: bool,
    },
    ConvertItemQuality {
        item_index: i32,
        quality: ItemQualityKind,
        preserve_options: bool,
        #[serde(default)]
        allow_free_quality: bool,
    },
    ConvertItemToUnique {
        item_index: i32,
        unique_id: i32,
        allow_any_base: bool,
    },
    RestoreUniqueEffect {
        item_index: i32,
        stat_id: Option<i32>,
        param: Option<i32>,
    },
    MutateItemBase {
        item_index: i32,
        defense: Option<i32>,
        current_durability: Option<i32>,
        max_durability: Option<i32>,
        quantity: Option<i32>,
        is_ethereal: Option<bool>,
    },
    MutateItemProperty {
        item_index: i32,
        stat_id: i32,
        delta: i32,
    },
    AddItemProperty {
        item_index: i32,
        stat_id: i32,
        value: i32,
        param: i32,
    },
    RemoveItemProperty {
        item_index: i32,
        stat_id: i32,
    },
    SetItemPropertyParam {
        item_index: i32,
        stat_id: i32,
        param: i32,
    },
    EditItemProperty {
        item_index: i32,
        stat_id: i32,
        param: i32,
        edit: ItemPropertyEdit,
    },
    OpenItemForgeDraft {
        item_index: i32,
    },
    ApplyItemForgeDraft,
    DiscardItemForgeDraft,
    QuickMoveItem {
        item_index: i32,
        target_container: ContainerKind,
    },
    DuplicateItem {
        item_index: i32,
    },
    DeleteItem {
        item_index: i32,
    },
    SocketHeldItemInto {
        source_item_index: i32,
        target_item_index: i32,
        apply_runeword: bool,
        runeword_version: Option<String>,
    },
    ApplyRunewordToItem {
        item_index: i32,
        runeword_id: i32,
        free_mode: bool,
        runeword_version: Option<String>,
    },
    DetachRunewordFromItem {
        item_index: i32,
    },
    SetSharedStashGold {
        page_index: i32,
        gold: i32,
    },
    SetSharedAdvancedQuantity {
        code: String,
        quantity: i32,
    },
    MoveSharedStashItem {
        from_page: i32,
        item_index: i32,
        to_page: i32,
        dest_x: i32,
        dest_y: i32,
    },
    UnloadSharedStash,
}

/// Domain taxonomy of rejection codes returned when Rust rejects a `UiIntent`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub enum RejectionCode {
    RejectionInventoryFull,
    RejectionSlotOccupied,
    RejectionInvalidPlacement,
    RejectionStatOutOfRange,
    RejectionSkillPrerequisiteNotMet,
    RejectionOpaqueBitstreamViolation,
    RejectionMercPersistenceNotSupported,
    RejectionNothingToUndo,
    RejectionNothingToRedo,
    RejectionShopSpawnFailed,
    RejectionUnknown,
}

impl RejectionCode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::RejectionInventoryFull => "inventory_full",
            Self::RejectionSlotOccupied => "slot_occupied",
            Self::RejectionInvalidPlacement => "invalid_placement",
            Self::RejectionStatOutOfRange => "stat_out_of_range",
            Self::RejectionSkillPrerequisiteNotMet => "skill_prerequisite_not_met",
            Self::RejectionOpaqueBitstreamViolation => "opaque_bitstream_violation",
            Self::RejectionMercPersistenceNotSupported => "merc_persistence_not_supported",
            Self::RejectionNothingToUndo => "nothing_to_undo",
            Self::RejectionNothingToRedo => "nothing_to_redo",
            Self::RejectionShopSpawnFailed => "shop_spawn_failed",
            Self::RejectionUnknown => "unknown_error",
        }
    }
}

/// Suggested recovery action guided to Elm when an intent is rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub enum SuggestedRecovery {
    SuggestUndo,
    SuggestClearSlot,
    SuggestAdjustValue,
    SuggestNone,
}

/// Structured rejection returned when Rust rejects a `UiIntent` invariant violation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct ActionRejection {
    pub code: RejectionCode,
    pub raw_code: String,
    pub message: String,
    pub target_id: Option<String>,
    pub suggested_action: Option<SuggestedRecovery>,
}

impl ActionRejection {
    pub fn new(code: RejectionCode, raw_code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code,
            raw_code: raw_code.into(),
            message: message.into(),
            target_id: None,
            suggested_action: None,
        }
    }

    pub fn with_target(mut self, target: impl Into<String>) -> Self {
        self.target_id = Some(target.into());
        self
    }

    pub fn with_recovery(mut self, recovery: SuggestedRecovery) -> Self {
        self.suggested_action = Some(recovery);
        self
    }
}

/// Envelope returned from Rust over ports on load or `UiIntent` application.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Elm, ElmEncode, ElmDecode)]
pub struct SessionEnvelope {
    pub ok: bool,
    pub session: Option<SessionView>,
    pub rejection: Option<ActionRejection>,
}

/// Stateful Rust editor session backing `SessionView` projection and `UiIntent` mutations.
#[derive(Debug, Clone)]
pub struct EditorSession {
    revision: i32,
    source_bytes: Vec<u8>,
    dirty: bool,
    fixture_label: String,
    save_version: i32,
    item_dialect: String,
    char_name: String,
    char_class: String,
    char_class_id: u8,
    char_level: u8,
    experience: u32,
    original_experience: u32,
    original_level: u8,
    is_expansion: bool,
    is_hardcore: bool,
    save_source_path: Option<String>,
    shared_stash: Option<crate::domain::stash::SharedStash>,
    shared_stash_label: Option<String>,
    shared_stash_path: Option<String>,
    shared_stash_dirty: bool,
    res_difficulty: DifficultyMode,
    skill_mode: EditMode,
    stat_mode: EditMode,
    waypoint_mode: EditMode,
    active_act: u8,
    free_affix_range_stats: BTreeMap<usize, BTreeSet<(u32, u32)>>,
    attributes: AttributeSection,
    progression: Progression,
    waypoints_by_diff: [WaypointSet; 3],
    player_items_with_container: Vec<(Item, ItemContainer)>,
    item_cards: Vec<ItemCardView>,
    temp_items: Vec<ItemCardView>,
    merc_state: MercenaryState,
    merc_hired: bool,
    merc_level: i32,
    merc_act_override: Option<i32>,
    has_merc_edits: bool,
    dismissed_merc: Option<(MercenaryState, i32, i32)>,
    skill_section: SkillSection,
    has_skill_edits: bool,
    active_weapon_set: i32,
    char_edits: CharacterMutationContract,
    has_char_edits: bool,
    has_item_edits: bool,
    selected_move_item_index: Option<i32>,
    active_item_draft: Option<ItemForgeDraft>,
    shop_reroll_counter: u64,
    shop_ilvl_min: i32,
    shop_ilvl_max: i32,
    shop_rolled_offers: Vec<(ShopRolledOfferView, Item)>,
    shop_reroll_prefetch: Arc<Mutex<HashMap<(ItemQualityKind, i32, i32), VecDeque<Vec<(ShopRolledOfferView, Item)>>>>>,
    undo_stack: SnapshotQueue<SessionSnapshot>,
    redo_stack: SnapshotQueue<SessionSnapshot>,
}

/// Default maximum number of snapshots retained in each Undo/Redo history queue.
const DEFAULT_MAX_HISTORY_SNAPSHOTS: usize = 100;

/// Bounded FIFO-evicting snapshot queue for Rust-owned Undo/Redo history.
///
/// Acts as a LIFO stack for Undo/Redo (`push` / `pop`) while garbage-collecting
/// the oldest snapshot from the front (`pop_front`) once `max_entries` is reached.
#[derive(Debug, Clone)]
struct SnapshotQueue<T> {
    entries: VecDeque<T>,
    max_entries: usize,
}

impl<T> SnapshotQueue<T> {
    fn new(max_entries: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            max_entries,
        }
    }

    fn push(&mut self, snapshot: T) {
        if self.max_entries == 0 {
            return;
        }
        while self.entries.len() >= self.max_entries {
            self.entries.pop_front();
        }
        self.entries.push_back(snapshot);
    }

    fn pop(&mut self) -> Option<T> {
        self.entries.pop_back()
    }

    fn clear(&mut self) {
        self.entries.clear();
    }

    fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.entries.len()
    }
}

/// In-memory state snapshot for Rust-owned Undo/Redo history.
#[derive(Debug, Clone)]
struct SessionSnapshot {
    dirty: bool,
    res_difficulty: DifficultyMode,
    skill_mode: EditMode,
    stat_mode: EditMode,
    waypoint_mode: EditMode,
    free_affix_range_stats: BTreeMap<usize, BTreeSet<(u32, u32)>>,
    attributes: AttributeSection,
    progression: Progression,
    waypoints_by_diff: [WaypointSet; 3],
    player_items_with_container: Vec<(Item, ItemContainer)>,
    item_cards: Vec<ItemCardView>,
    temp_items: Vec<ItemCardView>,
    merc_state: MercenaryState,
    merc_hired: bool,
    merc_level: i32,
    merc_act_override: Option<i32>,
    has_merc_edits: bool,
    dismissed_merc: Option<(MercenaryState, i32, i32)>,
    skill_section: SkillSection,
    has_skill_edits: bool,
    active_weapon_set: i32,
    char_edits: CharacterMutationContract,
    has_char_edits: bool,
    has_item_edits: bool,
    selected_move_item_index: Option<i32>,
    shared_stash: Option<crate::domain::stash::SharedStash>,
    shared_stash_dirty: bool,
}

impl EditorSession {
    /// Parses a save byte slice into an `EditorSession` backed by `d2r-core` domain logic.
    pub fn from_bytes(bytes: &[u8], fixture_label: impl Into<String>) -> Result<Self, String> {
        let save = Save::from_bytes(bytes).map_err(|e| e.to_string())?;
        let map = map_core_sections(bytes).map_err(|e| e.to_string())?;
        let alpha = save.header.version == 105;
        let huffman = HuffmanTree::new();

        let attributes = AttributeSection::parse(bytes, map.gf_pos, map.if_pos)
            .map_err(|e| e.to_string())?;
        let get_stat = |id: u32| attributes.actual_value(id, alpha).unwrap_or(0);
        let char_level = get_stat(12).clamp(1, 99) as u8;
        let experience = attributes.raw_value(13).unwrap_or(0);

        let skill_section = parse_skill_section(bytes, map.if_pos, map.jm_positions.first().copied())
            .unwrap_or(SkillSection([0u8; SKILL_SECTION_LEN]));

        let is_expansion = crate::domain::header::axiom::is_expansion_save(bytes);
        let is_hardcore = crate::domain::header::axiom::is_hardcore_save(bytes);

        let progression = Progression::from_bytes(bytes, alpha)
            .value
            .map_err(|e| format!("Progression parse failure: {e:?}"))?;

        let waypoints_by_diff = if let (Some(ws), Some(w4)) = (map.ws_pos, map.w4_pos)
            && ws < w4
            && w4 <= bytes.len()
        {
            let ws_slice = &bytes[ws..w4];
            [
                WaypointSet::from_section_bytes(ws_slice, 0, is_expansion),
                WaypointSet::from_section_bytes(ws_slice, 1, is_expansion),
                WaypointSet::from_section_bytes(ws_slice, 2, is_expansion),
            ]
        } else {
            let wp_bytes = bytes.get(V105_WAYPOINT_OFFSET..).unwrap_or_default();
            let wp_anchor = PROG_START_FILE + V105WaypointAxiom::start_offset();
            [
                WaypointSet::from_bytes(wp_bytes, 0, wp_anchor, is_expansion),
                WaypointSet::from_bytes(wp_bytes, 1, wp_anchor, is_expansion),
                WaypointSet::from_bytes(wp_bytes, 2, wp_anchor, is_expansion),
            ]
        };

        let stream = PlayerItemStream::read(bytes, &huffman)?;
        let dialect_str = match stream.dialect {
            crate::domain::item::stream::ItemStreamDialect::D2rV3 => "d2r-v3",
            crate::domain::item::stream::ItemStreamDialect::Alpha => "alpha",
            crate::domain::item::stream::ItemStreamDialect::Legacy => "legacy",
        }
        .to_string();

        let set_members = equipped_set_member_ids(
            stream
                .items
                .iter()
                .filter(|item| stream.placement(item).container == ItemContainer::Equipment),
        );

        let mut player_items_with_container = Vec::with_capacity(stream.items.len());
        let mut item_cards = Vec::with_capacity(stream.items.len());
        for (idx, item) in stream.items.iter().enumerate() {
            let placement = stream.placement(item);
            let active_members = if placement.container == ItemContainer::Equipment {
                set_members.as_slice()
            } else {
                &[]
            };
            let container_kind = ContainerKind::from_item_container(placement.container);
            let resolved_slot_label = placement
                .equipment_slot
                .map(str::to_string)
                .or_else(|| {
                    if placement.container == ItemContainer::Equipment {
                        equipment_slot_label(i32::from(item.location)).map(str::to_string)
                    } else {
                        None
                    }
                });
            item_cards.push(build_item_card(
                idx as i32,
                item,
                char_level,
                active_members,
                container_kind,
                resolved_slot_label,
                i32::from(placement.x),
                i32::from(placement.y),
            ));
            player_items_with_container.push((item.clone(), placement.container));
        }

        let header = &bytes[..V105_WAYPOINT_OFFSET.min(bytes.len())];
        let w4_bytes = map
            .w4_pos
            .and_then(|pos| bytes.get(pos..))
            .or_else(|| bytes.get(V105_NPC_OFFSET..));
        let merc_state = MercenaryState::from_save(header, w4_bytes, stream.dialect);
        let collected_merc = collect_mercenary_items(bytes, &map, &huffman, &stream);
        let merc_level = i32::from(merc_state.expected_level().clamp(1, 98));
        let mut merc_item_count = 0usize;
        for item in collected_merc.items.into_iter() {
            if collected_merc.evidence.dialect == crate::domain::item::stream::ItemStreamDialect::Legacy
                && item.code.trim().is_empty()
            {
                continue;
            }
            let (slot, _source, _kind) = mercenary_item_slot(&item, collected_merc.evidence.dialect);
            let body_loc = match slot.as_str() {
                "Helm" | "Head" => 1,
                "Armor" => 3,
                "Weapon1" | "Right Hand" => 4,
                "Weapon2" | "Left Hand" | "Shield" => 5,
                _ => i32::from(item.x),
            };
            let global_idx = item_cards.len() as i32;
            item_cards.push(build_item_card(
                global_idx,
                &item,
                merc_level.clamp(1, 98) as u8,
                &[],
                ContainerKind::MercEquipment,
                merc::merc_slot_label(body_loc).map(str::to_string).or(Some(slot)),
                body_loc,
                0,
            ));
            player_items_with_container.push((item, ItemContainer::Equipment));
            merc_item_count += 1;
        }
        let merc_hired = merc_state.exists() || merc_item_count > 0;

        let mut session = Self {
            revision: 1,
            source_bytes: bytes.to_vec(),
            dirty: false,
            fixture_label: fixture_label.into(),
            save_version: save.header.version as i32,
            item_dialect: dialect_str.clone(),
            char_name: save.header.char_name.clone(),
            char_class: class_name(save.header.char_class).to_string(),
            char_class_id: save.header.char_class,
            char_level,
            experience,
            original_experience: experience,
            original_level: char_level,
            is_expansion,
            is_hardcore,
            save_source_path: None,
            shared_stash: None,
            shared_stash_label: None,
            shared_stash_path: None,
            shared_stash_dirty: false,
            res_difficulty: DifficultyMode::Normal,
            skill_mode: EditMode::Legit,
            stat_mode: EditMode::Legit,
            waypoint_mode: EditMode::Legit,
            active_act: save.header.active_act & 0x07,
            free_affix_range_stats: BTreeMap::new(),
            attributes,
            progression,
            waypoints_by_diff,
            player_items_with_container,
            item_cards,
            temp_items: Vec::new(),
            merc_state,
            merc_hired,
            merc_level,
            merc_act_override: None,
            has_merc_edits: false,
            dismissed_merc: None,
            skill_section,
            has_skill_edits: false,
            active_weapon_set: 1,
            char_edits: CharacterMutationContract::default(),
            has_char_edits: false,
            has_item_edits: false,
            selected_move_item_index: None,
            active_item_draft: None,
            shop_reroll_counter: 1,
            shop_ilvl_min: 70,
            shop_ilvl_max: 90,
            shop_rolled_offers: if dialect_str == "d2r-v3" {
                manufacture::roll_shop_offers(0x2026_1126_0001, 70, 90)
            } else {
                Vec::new()
            },
            shop_reroll_prefetch: Arc::new(Mutex::new(HashMap::new())),
            undo_stack: SnapshotQueue::new(DEFAULT_MAX_HISTORY_SNAPSHOTS),
            redo_stack: SnapshotQueue::new(DEFAULT_MAX_HISTORY_SNAPSHOTS),
        };
        if dialect_str == "d2r-v3" {
            for q in [
                ItemQualityKind::QualityMagic,
                ItemQualityKind::QualityRare,
                ItemQualityKind::QualityCrafted,
                ItemQualityKind::QualityUnique,
            ] {
                session.spawn_prefetch_for_quality(q, 70, 90);
            }
        }
        Ok(session)
    }

    /// Seeds temporary inventory dock items (used for testing dock clear flows).
    pub fn push_temp_item(&mut self, card: ItemCardView) {
        self.temp_items.push(card);
    }

    /// Projects the current store state into an immutable `SessionView` for Elm.
    pub fn project(&self) -> SessionView {
        self.project_with_catalog(true)
    }

    /// Projects the current store state after an intent, omitting static shop catalog entries.
    pub fn project_after_intent(&self) -> SessionView {
        self.project_with_catalog(false)
    }

    fn project_with_catalog(&self, include_catalog: bool) -> SessionView {
        let sheet = calculate_combat_sheet(
            Some(&self.attributes),
            Some(&self.progression.quests),
            &self.player_items_with_container,
            self.res_difficulty.to_sheet_difficulty(),
        );
        let alpha = self.save_version == 105;
        let get_stat = |id: u32| self.attributes.actual_value(id, alpha).unwrap_or(0);

        let resistances = ResistanceCardView {
            difficulty: self.res_difficulty,
            fire: sheet.fire_res.effective,
            cold: sheet.cold_res.effective,
            light: sheet.light_res.effective,
            poison: sheet.poison_res.effective,
            fire_cap: sheet.fire_res.max_cap,
            cold_cap: sheet.cold_res.max_cap,
            light_cap: sheet.light_res.max_cap,
            poison_cap: sheet.poison_res.max_cap,
            anya_bonus: sheet.fire_res.anya_bonus,
            difficulty_penalty: sheet.fire_res.difficulty_penalty,
        };

        let mut frw = 0;
        let mut magic_find = 0;
        let mut skill_bonuses = SkillBonusAggregate::default();
        for (idx, (item, _)) in self.player_items_with_container.iter().enumerate() {
            let Some(card) = self.item_cards.get(idx) else {
                continue;
            };
            let is_equipped = card.container == ContainerKind::Equipment
                && match card.slot_label.as_deref() {
                    Some("Weapon1") | Some("Weapon2") => self.active_weapon_set == 1,
                    Some("Weapon1Swap") | Some("Weapon2Swap") => self.active_weapon_set == 2,
                    _ => true,
                };
            let is_inv_charm = card.container == ContainerKind::Inventory
                && matches!(item.code.trim(), "cm1" | "cm2" | "cm3");
            if !is_equipped && !is_inv_charm {
                continue;
            }
            for prop in item
                .properties
                .iter()
                .chain(item.runeword_attributes.iter())
                .chain(item.set_attributes.iter().flatten())
            {
                match prop.stat_id {
                    96 => frw += prop.value,
                    80 => magic_find += prop.value,
                    240 => magic_find += (prop.value * i32::from(self.char_level)) / 8,
                    127 => skill_bonuses.all_skills += prop.value,
                    83 if prop.param == u32::from(self.char_class_id) => {
                        skill_bonuses.all_skills += prop.value;
                    }
                    188 => {
                        let class_id = prop.param / 8;
                        let tab_idx = (prop.param % 8) as usize;
                        if class_id == u32::from(self.char_class_id) && tab_idx < 3 {
                            skill_bonuses.tab_skills[tab_idx] += prop.value;
                        }
                    }
                    126 => {
                        if let Some(elem) = crate::data::skills::element_key_by_id(prop.param) {
                            *skill_bonuses.elem_skills.entry(elem).or_insert(0) += prop.value;
                        }
                    }
                    stat_id if crate::data::skills::passive_mastery_elem_by_stat_id(stat_id).is_some() => {
                        if let Some(elem) = crate::data::skills::passive_mastery_elem_by_stat_id(stat_id) {
                            *skill_bonuses.elem_dmg_pct.entry(elem).or_insert(0) += prop.value;
                        }
                    }
                    107 | 97 => {
                        *skill_bonuses.single_skills.entry(prop.param).or_insert(0) += prop.value;
                    }
                    _ => {}
                }
            }
        }

        let class_rule = crate::data::char_base_stats::class_base_rule(self.char_class_id);
        let lam_esen_bonus = crate::engine::character_sheet::count_lam_esen_bonuses(Some(&self.progression.quests));
        let golden_bird_bonus = crate::engine::character_sheet::count_golden_bird_bonuses(Some(&self.progression.quests));
        let lvl_i32 = i32::from(self.char_level.clamp(1, 99));
        let stat_points_rule_cap =
            (lvl_i32 - 1) * crate::data::char_base_stats::STAT_POINTS_PER_LEVEL + lam_esen_bonus;
        let stat_points_invested = (sheet.strength.base - class_rule.base_str).max(0)
            + (sheet.dexterity.base - class_rule.base_dex).max(0)
            + (sheet.vitality.base - class_rule.base_vit).max(0)
            + (sheet.energy.base - class_rule.base_ene).max(0);

        let life_pure = class_rule.base_life
            + ((lvl_i32 - 1) * class_rule.life_per_level_x4) / 4
            + ((sheet.vitality.base - class_rule.base_vit).max(0) * class_rule.life_per_vit_x4) / 4
            + golden_bird_bonus;
        let life_from_gear_vit = (sheet.vitality.bonus * class_rule.life_per_vit_x4) / 4;
        let life_per_lv = (sheet.gear_life_per_level_x8 * lvl_i32) / 8;
        let life_sub = life_pure + sheet.gear_life_flat + life_per_lv + life_from_gear_vit;
        let life_pct_bonus = (life_sub * sheet.gear_life_pct) / 100;
        let life_bonus = sheet.gear_life_flat + life_per_lv + life_from_gear_vit + life_pct_bonus;
        let effective_max_life = (life_pure + life_bonus).max(1);
        let current_life = (get_stat(6) / 256).clamp(0, effective_max_life);

        let mana_pure = class_rule.base_mana
            + ((lvl_i32 - 1) * class_rule.mana_per_level_x4) / 4
            + ((sheet.energy.base - class_rule.base_ene).max(0) * class_rule.mana_per_ene_x4) / 4;
        let mana_from_gear_ene = (sheet.energy.bonus * class_rule.mana_per_ene_x4) / 4;
        let mana_per_lv = (sheet.gear_mana_per_level_x8 * lvl_i32) / 8;
        let mana_sub = mana_pure + sheet.gear_mana_flat + mana_per_lv + mana_from_gear_ene;
        let mana_pct_bonus = (mana_sub * sheet.gear_mana_pct) / 100;
        let mana_bonus = sheet.gear_mana_flat + mana_per_lv + mana_from_gear_ene + mana_pct_bonus;
        let effective_max_mana = (mana_pure + mana_bonus).max(1);
        let current_mana = (get_stat(8) / 256).clamp(0, effective_max_mana);

        let stamina_pure = class_rule.base_stamina
            + ((lvl_i32 - 1) * class_rule.stamina_per_level_x4) / 4
            + ((sheet.vitality.base - class_rule.base_vit).max(0) * class_rule.stamina_per_vit_x4) / 4;
        let stamina_from_gear_vit = (sheet.vitality.bonus * class_rule.stamina_per_vit_x4) / 4;
        let stamina_per_lv = (sheet.gear_stamina_per_level_x8 * lvl_i32) / 8;
        let stamina_bonus = sheet.gear_stamina_flat + stamina_per_lv + stamina_from_gear_vit;
        let effective_max_stamina = (stamina_pure + stamina_bonus).max(1);
        let current_stamina = (get_stat(10) / 256).clamp(0, effective_max_stamina);

        let skills = self.project_skills(&skill_bonuses);
        let stats = CharacterStatsView {
            strength_base: sheet.strength.base,
            strength_bonus: sheet.strength.bonus,
            dexterity_base: sheet.dexterity.base,
            dexterity_bonus: sheet.dexterity.bonus,
            vitality_base: sheet.vitality.base,
            vitality_bonus: sheet.vitality.bonus,
            energy_base: sheet.energy.base,
            energy_bonus: sheet.energy.bonus,
            life: current_life,
            max_life: effective_max_life,
            mana: current_mana,
            max_mana: effective_max_mana,
            stamina: current_stamina,
            max_stamina: effective_max_stamina,
            unspent_stat_points: sheet.unspent_stat_points as i32,
            unspent_skill_points: sheet.unspent_skill_points as i32,
            gold_inventory: get_stat(14),
            gold_stash: get_stat(15),
            active_skill_count: skills.iter().filter(|skill| skill.level > 0).count() as i32,
            fcr: sheet.fcr,
            fhr: sheet.fhr,
            frw,
            ias: sheet.ias,
            magic_find,
            all_skills_bonus: skill_bonuses.all_skills,
            stat_points_rule_cap,
            stat_points_invested,
            life_pure,
            life_bonus,
            mana_pure,
            mana_bonus,
            stamina_pure,
            stamina_bonus,
        };

        let mut counts = ContainerCountsView {
            equipment: 0,
            inventory: 0,
            belt: 0,
            stash: 0,
            cube: 0,
            temp_inventory: self.temp_items.len() as i32,
            unknown: 0,
            mercenary: 0,
        };
        for card in &self.item_cards {
            match card.container {
                ContainerKind::Equipment => counts.equipment += 1,
                ContainerKind::Inventory => counts.inventory += 1,
                ContainerKind::Belt => counts.belt += 1,
                ContainerKind::Stash => counts.stash += 1,
                ContainerKind::Cube => counts.cube += 1,
                ContainerKind::TempInventory => counts.temp_inventory += 1,
                ContainerKind::MercEquipment => counts.mercenary += 1,
                ContainerKind::MercReplaced | ContainerKind::Cursor => {}
                _ => counts.unknown += 1,
            }
        }

        let progression = ProgressionSummaryView {
            is_expansion: self.is_expansion,
            waypoint_mode: self.waypoint_mode,
            total_quests_per_difficulty: if self.is_expansion { 27 } else { 21 },
            total_waypoints_per_difficulty: if self.is_expansion { 39 } else { 30 },
            quest_catalog: build_quest_catalog(self.is_expansion),
            waypoint_catalog: build_waypoint_catalog(self.is_expansion),
            normal_quests_completed: completed_quest_keys(&self.progression, 0, self.is_expansion),
            nightmare_quests_completed: completed_quest_keys(
                &self.progression,
                1,
                self.is_expansion,
            ),
            hell_quests_completed: completed_quest_keys(&self.progression, 2, self.is_expansion),
            normal_quest_states: collect_quest_states(&self.progression, 0, self.is_expansion),
            nightmare_quest_states: collect_quest_states(&self.progression, 1, self.is_expansion),
            hell_quest_states: collect_quest_states(&self.progression, 2, self.is_expansion),
            normal_waypoints_active: active_waypoint_bits(&self.waypoints_by_diff[0], self.is_expansion),
            nightmare_waypoints_active: active_waypoint_bits(&self.waypoints_by_diff[1], self.is_expansion),
            hell_waypoints_active: active_waypoint_bits(&self.waypoints_by_diff[2], self.is_expansion),
        };

        let schema = CharacterSchemaView {
            name_min_len: 2,
            name_max_len: 15,
            level_min: 1,
            level_max: 99,
            stat_min: 1,
            stat_max: 1023,
            stat_points_min: 0,
            stat_points_max: 1023,
            gold_character_max: i32::from(self.char_level.clamp(1, 99)) * 10_000,
            gold_stash_max: StashGoldValue::MAX_STASH_GOLD as i32,
            class_base_str: class_rule.base_str,
            class_base_dex: class_rule.base_dex,
            class_base_vit: class_rule.base_vit,
            class_base_ene: class_rule.base_ene,
            item_defense_max: 2037,
            item_quantity_max: 511,
            skill_legit_max: 20,
            skill_free_max: 20,
            xp_thresholds: crate::data::experience::XP_THRESHOLDS
                .iter()
                .map(|&v| f64::from(v))
                .collect(),
        };

        let export_unsupported_reason = export_unsupported_reason(self.save_version)
            .or_else(|| self.staged_item_export_reason().map(str::to_owned))
            .or_else(|| {
                self.active_item_draft
                    .as_ref()
                    .is_some_and(|draft| draft.dirty)
                    .then(|| "Cannot export .d2s while Item Forge Studio has unsaved draft changes. Save or Discard the draft first.".to_owned())
            });
        let export_supported = export_unsupported_reason.is_none();

        let (allowed_move_targets, belt_move_restricted_reason) =
            self.project_allowed_move_targets();

        let set_members = self.equipped_set_members(None);
        let player_items: Vec<ItemCardView> = self
            .item_cards
            .iter()
            .filter(|c| {
                !matches!(
                    c.container,
                    ContainerKind::MercEquipment | ContainerKind::MercReplaced
                )
            })
            .map(|card| {
                let mut projected = usize::try_from(card.index)
                    .ok()
                    .and_then(|index| self.player_items_with_container.get(index))
                    .filter(|(item, _)| item.quality == Some(ItemQuality::Set))
                    .map_or_else(
                        || card.clone(),
                        |(item, _)| {
                            build_item_card(
                                card.index,
                                item,
                                self.char_level,
                                if card.container == ContainerKind::Equipment {
                                    &set_members
                                } else {
                                    &[]
                                },
                                card.container,
                                card.slot_label.clone(),
                                card.x,
                                card.y,
                            )
                        },
                    );
                self.project_affix_range_flags(&mut projected);
                projected
            })
            .collect();

        let merc_cards: Vec<ItemCardView> = self
            .item_cards
            .iter()
            .filter(|c| c.container == ContainerKind::MercEquipment)
            .cloned()
            .collect();
        let merc_replaced_cards: Vec<ItemCardView> = self
            .item_cards
            .iter()
            .filter(|c| c.container == ContainerKind::MercReplaced)
            .cloned()
            .collect();
        let merc_item_refs: Vec<&Item> = self
            .player_items_with_container
            .iter()
            .enumerate()
            .filter(|(i, _)| self.item_cards[*i].container == ContainerKind::MercEquipment)
            .map(|(_, (it, _))| it)
            .collect();

        SessionView {
            revision: self.revision,
            fixture_label: self.fixture_label.clone(),
            save_version: self.save_version,
            export_supported,
            export_unsupported_reason,
            item_dialect: self.item_dialect.clone(),
            char_name: self.char_name.clone(),
            char_class: self.char_class.clone(),
            char_level: i32::from(self.char_level),
            experience: f64::from(self.experience),
            original_experience: f64::from(self.original_experience),
            original_level: i32::from(self.original_level),
            is_expansion: self.is_expansion,
            res_difficulty: self.res_difficulty,
            skill_mode: self.skill_mode,
            stat_mode: self.stat_mode,
            dirty: self.dirty,
            schema,
            stats,
            resistances,
            container_counts: counts,
            merc: project_mercenary(
                &self.merc_state,
                self.merc_level,
                self.merc_act_override,
                self.merc_hired,
                &merc_item_refs,
                &merc_cards,
                &self.dismissed_merc,
                &merc_replaced_cards,
                self.res_difficulty,
            ),
            progression,
            items: player_items,
            merc_items: merc_cards,
            merc_replaced_items: merc_replaced_cards,
            temp_items: self.temp_items.clone(),
            selected_move_item_index: self.selected_move_item_index,
            allowed_move_targets,
            belt_move_restricted_reason,
            can_undo: !self.undo_stack.is_empty(),
            can_redo: !self.redo_stack.is_empty(),
            active_weapon_set: self.active_weapon_set,
            skills,
            shop_grid: ShopGridSpecView::DEFAULT,
            shop_catalog: if include_catalog {
                cached_shop_catalog().to_vec()
            } else {
                Vec::new()
            },
            stat_catalog: if include_catalog {
                cached_stat_catalog().to_vec()
            } else {
                Vec::new()
            },
            param_catalog: if include_catalog {
                cached_param_catalog().clone()
            } else {
                ParamCatalogView::default()
            },
            affix_catalog: if include_catalog {
                cached_affix_catalog().to_vec()
            } else {
                Vec::new()
            },
            rare_name_catalog: if include_catalog {
                cached_rare_name_catalog().to_vec()
            } else {
                Vec::new()
            },
            rune_catalog: if include_catalog {
                cached_rune_catalog().to_vec()
            } else {
                Vec::new()
            },
            unique_catalog: if include_catalog {
                cached_unique_catalog().to_vec()
            } else {
                Vec::new()
            },
            runeword_catalog: if include_catalog {
                cached_runeword_catalog().to_vec()
            } else {
                Vec::new()
            },
            active_item_draft: self.active_item_draft.as_ref().and_then(|draft| {
                if let Some((page_idx, item_idx)) = decode_shared_stash_item_index(draft.item_index)
                {
                    let orig = self.shared_stash.as_ref()?.tab_items(page_idx)?.get(item_idx)?;
                    let container_kind = container_kind_for_shared_page(page_idx)
                        .unwrap_or(ContainerKind::Stash);
                    let mut card = build_item_card(
                        draft.item_index,
                        &draft.item,
                        self.char_level,
                        &[],
                        container_kind,
                        None,
                        i32::from(orig.x),
                        i32::from(orig.y),
                    );
                    self.project_affix_range_flags(&mut card);
                    return Some(ItemForgeDraftView {
                        item_index: draft.item_index,
                        dirty: draft.dirty,
                        can_undo: !draft.undo_stack.is_empty(),
                        can_redo: !draft.redo_stack.is_empty(),
                        card,
                    });
                }
                let idx = usize::try_from(draft.item_index).ok()?;
                let (_, container) = self.player_items_with_container.get(idx)?;
                let container_kind = self.effective_container_kind(idx, *container);
                let set_members = self.equipped_set_members(Some((idx, &draft.item)));
                let mut card = build_item_card(
                    draft.item_index,
                    &draft.item,
                    self.char_level,
                    if container_kind == ContainerKind::Equipment { &set_members } else { &[] },
                    container_kind,
                    self.item_cards.get(idx).and_then(|c| c.slot_label.clone()),
                    self.item_cards.get(idx).map_or(0, |c| c.x),
                    self.item_cards.get(idx).map_or(0, |c| c.y),
                );
                self.project_affix_range_flags(&mut card);
                Some(ItemForgeDraftView {
                    item_index: draft.item_index,
                    dirty: draft.dirty,
                    can_undo: !draft.undo_stack.is_empty(),
                    can_redo: !draft.redo_stack.is_empty(),
                    card,
                })
            }),
            shop_ilvl_min: self.shop_ilvl_min,
            shop_ilvl_max: self.shop_ilvl_max,
            shop_rolled_items: self
                .shop_rolled_offers
                .iter()
                .map(|(offer, _)| offer.clone())
                .collect(),
            is_hardcore: self.is_hardcore,
            shared_stash: self.project_shared_stash(),
        }
    }

    /// Records the disk path of the active `.d2s` save for standard `.d2i` resolution.
    pub fn set_save_source_path(&mut self, path: Option<String>) {
        self.save_source_path = path;
    }

    /// Returns whether the active character save is Hardcore (`CHAR_STATUS_OFFSET & 0x04`).
    pub fn is_hardcore(&self) -> bool {
        self.is_hardcore
    }

    /// Returns the disk path of the active `.d2s` save if loaded from disk.
    pub fn save_source_path(&self) -> Option<&str> {
        self.save_source_path.as_deref()
    }

    /// Returns the disk path of the loaded `.d2i` shared stash if loaded from disk.
    pub fn shared_stash_source_path(&self) -> Option<&str> {
        self.shared_stash_path.as_deref()
    }

    /// Loads a `.d2i` shared stash buffer into this session without disturbing the `.d2s` save.
    pub fn load_shared_stash_bytes(
        &mut self,
        bytes: &[u8],
        label: impl Into<String>,
        source_path: Option<String>,
    ) -> Result<(), String> {
        let huffman = HuffmanTree::new();
        let stash = crate::domain::stash::SharedStash::from_bytes(bytes, &huffman)
            .map_err(|e| format!("Failed to parse shared stash: {}", e.error))?;
        self.shared_stash = Some(stash);
        self.shared_stash_label = Some(label.into());
        self.shared_stash_path = source_path;
        self.shared_stash_dirty = false;
        self.revision += 1;
        Ok(())
    }

    /// Serializes the loaded shared stash via cache-free semantic reconstruction.
    pub fn to_shared_stash_bytes(&self) -> Result<Vec<u8>, String> {
        let stash = self
            .shared_stash
            .as_ref()
            .ok_or_else(|| "No shared stash is currently loaded.".to_string())?;
        let huffman = HuffmanTree::new();
        stash.to_bytes_semantic(&huffman)
    }

    fn project_shared_stash(&self) -> Option<SharedStashView> {
        let stash = self.shared_stash.as_ref()?;
        let source_label = self
            .shared_stash_label
            .clone()
            .unwrap_or_else(|| "shared_stash.d2i".to_string());
        let (is_standard_location, non_standard_warning) = evaluate_shared_stash_standard_status(
            self.save_source_path.as_deref(),
            self.shared_stash_path.as_deref(),
            &source_label,
            self.is_hardcore,
        );

        let mut normal_tabs = Vec::new();
        let mut present_advanced: HashMap<String, (i32, Option<String>)> = HashMap::new();
        let mut chronicle_summary = None;

        for (page_idx, page) in stash.pages.iter().enumerate() {
            match page.header.page_type {
                crate::domain::stash::SharedStashPageType::Normal => {
                    let tab_num = normal_tabs.len() + 1;
                    let items = match &page.body {
                        crate::domain::stash::SharedStashPageBody::Items { items, .. } => items
                            .iter()
                            .enumerate()
                            .map(|(item_idx, item)| {
                                build_item_card(
                                    encode_shared_stash_item_index(page_idx, item_idx),
                                    item,
                                    self.char_level,
                                    &[],
                                    container_kind_for_shared_page(page_idx)
                                        .unwrap_or(ContainerKind::Stash),
                                    None,
                                    i32::from(item.header.x),
                                    i32::from(item.header.y),
                                )
                            })
                            .collect(),
                        _ => Vec::new(),
                    };
                    normal_tabs.push(SharedStashTabView {
                        page_index: page_idx as i32,
                        label: format!("Shared {tab_num}"),
                        gold: i32::try_from(page.header.gold).unwrap_or(i32::MAX),
                        items,
                    });
                }
                crate::domain::stash::SharedStashPageType::Advanced => {
                    if let crate::domain::stash::SharedStashPageBody::Items { items, .. } =
                        &page.body
                    {
                        for item in items {
                            let code = item.code.trim().to_string();
                            let quantity = item
                                .body
                                .d2r_v3_auxiliary
                                .as_ref()
                                .and_then(|a| a.advanced_stash_quantity)
                                .map(i32::from)
                                .unwrap_or(0);
                            present_advanced.insert(code, (quantity, resolve_item_image_url(item)));
                        }
                    }
                }
                crate::domain::stash::SharedStashPageType::Special => {
                    if let crate::domain::stash::SharedStashPageBody::Chronicle(chronicle) =
                        &page.body
                    {
                        chronicle_summary = Some(ChronicleSummaryView {
                            set_count: i32::from(chronicle.category_counts[0]),
                            unique_count: i32::from(chronicle.category_counts[1]),
                            runeword_count: i32::from(chronicle.category_counts[2]),
                            total_records: chronicle.records.len() as i32,
                        });
                    }
                }
                crate::domain::stash::SharedStashPageType::Unknown(_) => {}
            }
        }

        // Emit all 91 canonical Advanced Stash slots from d2r-data SSoT.
        let mut advanced_slots = Vec::new();
        let mut matched_codes = BTreeSet::new();
        for spec in crate::data::advanced_stash::ADVANCED_STASH_SLOTS {
            let template = crate::data::DataRepository::get_item_template(spec.code);
            let name = template
                .map(|t| t.name.to_string())
                .unwrap_or_else(|| spec.code.to_string());
            let (present, quantity, image_url) = match present_advanced.get(spec.code) {
                Some((qty, img)) => {
                    matched_codes.insert(spec.code.to_string());
                    (
                        true,
                        *qty,
                        img.clone().or_else(|| resolve_item_image_url_by_code(spec.code)),
                    )
                }
                None => (false, 0, resolve_item_image_url_by_code(spec.code)),
            };
            advanced_slots.push(AdvancedStashSlotView {
                code: spec.code.to_string(),
                name,
                category: spec.category.to_string(),
                group: spec.group.to_string(),
                col: i32::from(spec.col),
                row: i32::from(spec.row),
                height: i32::from(spec.height),
                present,
                quantity,
                image_url,
            });
        }
        // Preserve any extra non-canonical items so nothing in page_type=1 is hidden.
        for (code, (qty, img)) in present_advanced {
            if !matched_codes.contains(&code) {
                let template = crate::data::DataRepository::get_item_template(&code);
                let category = classify_advanced_stash_category(
                    template.and_then(|t| t.item_type),
                );
                let name = template
                    .map(|t| t.name.to_string())
                    .unwrap_or_else(|| code.clone());
                advanced_slots.push(AdvancedStashSlotView {
                    code,
                    name,
                    category: category.to_string(),
                    group: "extra".to_string(),
                    col: 0,
                    row: 0,
                    height: 1,
                    present: true,
                    quantity: qty,
                    image_url: img,
                });
            }
        }

        Some(SharedStashView {
            source_label,
            source_path: self.shared_stash_path.clone(),
            is_standard_location,
            non_standard_warning,
            dirty: self.shared_stash_dirty,
            total_gold: i32::try_from(stash.total_gold()).unwrap_or(i32::MAX),
            normal_tabs,
            advanced_slots,
            chronicle_summary,
        })
    }

    fn project_affix_range_flags(&self, card: &mut ItemCardView) {
        let Ok(index) = usize::try_from(card.index) else {
            return;
        };
        if let Some(free) = self.free_affix_range_stats.get(&index) {
            for property in &mut card.detailed_properties {
                if free.contains(&(property.stat_id as u32, property.param as u32)) {
                    property.affix_range_strict = false;
                }
            }
        }
    }

    fn capture_snapshot(&self) -> SessionSnapshot {
        SessionSnapshot {
            dirty: self.dirty,
            res_difficulty: self.res_difficulty,
            skill_mode: self.skill_mode,
            stat_mode: self.stat_mode,
            waypoint_mode: self.waypoint_mode,
            free_affix_range_stats: self.free_affix_range_stats.clone(),
            attributes: self.attributes.clone(),
            progression: self.progression.clone(),
            waypoints_by_diff: self.waypoints_by_diff.clone(),
            player_items_with_container: self.player_items_with_container.clone(),
            item_cards: self.item_cards.clone(),
            temp_items: self.temp_items.clone(),
            merc_state: self.merc_state.clone(),
            merc_hired: self.merc_hired,
            merc_level: self.merc_level,
            merc_act_override: self.merc_act_override,
            has_merc_edits: self.has_merc_edits,
            dismissed_merc: self.dismissed_merc.clone(),
            skill_section: self.skill_section.clone(),
            has_skill_edits: self.has_skill_edits,
            active_weapon_set: self.active_weapon_set,
            char_edits: self.char_edits.clone(),
            has_char_edits: self.has_char_edits,
            has_item_edits: self.has_item_edits,
            selected_move_item_index: self.selected_move_item_index,
            shared_stash: self.shared_stash.clone(),
            shared_stash_dirty: self.shared_stash_dirty,
        }
    }

    /// Undo and redo keep the displaced state. Failed mercenary transfers discard it.
    fn swap_snapshot(&mut self, snap: &mut SessionSnapshot) {
        use std::mem::swap;

        swap(&mut self.dirty, &mut snap.dirty);
        swap(&mut self.res_difficulty, &mut snap.res_difficulty);
        swap(&mut self.skill_mode, &mut snap.skill_mode);
        swap(&mut self.stat_mode, &mut snap.stat_mode);
        swap(&mut self.waypoint_mode, &mut snap.waypoint_mode);
        swap(&mut self.free_affix_range_stats, &mut snap.free_affix_range_stats);
        swap(&mut self.attributes, &mut snap.attributes);
        swap(&mut self.progression, &mut snap.progression);
        swap(&mut self.waypoints_by_diff, &mut snap.waypoints_by_diff);
        swap(&mut self.player_items_with_container, &mut snap.player_items_with_container);
        swap(&mut self.item_cards, &mut snap.item_cards);
        swap(&mut self.temp_items, &mut snap.temp_items);
        swap(&mut self.merc_state, &mut snap.merc_state);
        swap(&mut self.merc_hired, &mut snap.merc_hired);
        swap(&mut self.merc_level, &mut snap.merc_level);
        swap(&mut self.merc_act_override, &mut snap.merc_act_override);
        swap(&mut self.has_merc_edits, &mut snap.has_merc_edits);
        swap(&mut self.dismissed_merc, &mut snap.dismissed_merc);
        swap(&mut self.skill_section, &mut snap.skill_section);
        swap(&mut self.has_skill_edits, &mut snap.has_skill_edits);
        swap(&mut self.active_weapon_set, &mut snap.active_weapon_set);
        swap(&mut self.char_edits, &mut snap.char_edits);
        swap(&mut self.has_char_edits, &mut snap.has_char_edits);
        swap(&mut self.has_item_edits, &mut snap.has_item_edits);
        swap(&mut self.selected_move_item_index, &mut snap.selected_move_item_index);
        swap(&mut self.shared_stash, &mut snap.shared_stash);
        swap(&mut self.shared_stash_dirty, &mut snap.shared_stash_dirty);
        self.active_item_draft = None;
    }

    fn validate_waypoint_candidate(&self, candidate: &[WaypointSet; 3]) -> Result<(), ActionRejection> {
        let harness_mode = match self.waypoint_mode {
            EditMode::Legit => crate::domain::progression::waypoint::WaypointHarnessMode::Strict,
            EditMode::Free => crate::domain::progression::waypoint::WaypointHarnessMode::Free,
        };
        let violations = crate::domain::progression::waypoint::verify_waypoint_invariants(
            candidate,
            &self.progression.quests,
            self.progression.difficulty,
            self.active_act,
            self.is_expansion,
            harness_mode,
        );
        if let Some(first) = violations.first() {
            let hint = if self.waypoint_mode == EditMode::Legit
                && !matches!(
                    first.kind,
                    crate::domain::progression::waypoint::WaypointInvariantKind::MissingTownWaypoint
                ) {
                " Switch to Free mode to override difficulty or act gates."
            } else {
                ""
            };
            return Err(ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "waypoint_invariant_violation",
                format!("{}{}", first.message, hint),
            )
            .with_target(format!("wp_{}_{}", first.difficulty, first.act))
            .with_recovery(SuggestedRecovery::SuggestAdjustValue));
        }
        Ok(())
    }

    fn active_merc_act(&self) -> i32 {
        self.merc_act_override.unwrap_or_else(|| {
            let has_equipment = self
                .item_cards
                .iter()
                .any(|card| card.container == ContainerKind::MercEquipment);
            merc::inferred_merc_act(&self.merc_state, has_equipment)
        })
    }

    fn is_current_merc_subtype(&self, act_index: i32, subtype_id: i32) -> bool {
        self.merc_hired
            && subtype_id == i32::from(self.merc_state.wire_subtype_id())
            && act_index == self.active_merc_act()
    }

    fn guard_active_forge_draft_not_in_container(
        &self,
        container: ContainerKind,
        raw_code: &'static str,
        message: &'static str,
    ) -> Result<(), ActionRejection> {
        if let Some(draft) = self.active_item_draft.as_ref() {
            let in_container = usize::try_from(draft.item_index)
                .ok()
                .and_then(|i| self.item_cards.get(i))
                .is_some_and(|card| card.container == container);
            if in_container {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    raw_code,
                    message,
                )
                .with_target(format!("item_{}", draft.item_index))
                .with_recovery(SuggestedRecovery::SuggestUndo));
            }
        }
        Ok(())
    }

    fn is_noop_mutate_item_base(
        &self,
        item_index: i32,
        defense: Option<i32>,
        current_durability: Option<i32>,
        max_durability: Option<i32>,
        quantity: Option<i32>,
        is_ethereal: Option<bool>,
    ) -> bool {
        let Some(idx) = usize::try_from(item_index)
            .ok()
            .filter(|&i| i < self.player_items_with_container.len())
        else {
            return false;
        };
        if self.guard_forge_item_container(idx, item_index).is_err() {
            return false;
        }
        let item = match self.active_item_draft.as_ref() {
            Some(draft) if draft.item_index == item_index => &draft.item,
            _ => &self.player_items_with_container[idx].0,
        };
        let only_quantity = quantity.is_some()
            && defense.is_none()
            && current_durability.is_none()
            && max_durability.is_none()
            && is_ethereal.is_none();
        if ensure_item_editable(item, item_index, only_quantity).is_err() {
            return false;
        }
        if let Some(eth) = is_ethereal
            && (eth != item.is_ethereal || eth != item.header.is_ethereal)
        {
            return false;
        }
        if let Some(def) = defense {
            let max_def = forge_bounds::defense_max();
            if def < 0 || def > max_def || item.defense != Some(def as u32) {
                return false;
            }
        }
        if let Some(max_dur) = max_durability {
            let max_dur_limit = forge_bounds::max_durability_limit();
            if max_dur < 1 || max_dur > max_dur_limit || item.max_durability != Some(max_dur as u32)
            {
                return false;
            }
        }
        let is_alpha_dialect = self.item_dialect == "alpha";
        let durability = forge_bounds::CurrentDurability::new(is_alpha_dialect);
        if let Some(cur_dur) = current_durability {
            let max_bound = durability.for_edit(item, max_durability);
            if cur_dur < 0 || cur_dur > max_bound || item.current_durability != Some(cur_dur as u32)
            {
                return false;
            }
        } else if let Some(max_dur) = max_durability {
            let cur_limit = durability.at_base(item, max_dur);
            if item
                .current_durability
                .is_some_and(|cur| cur > cur_limit.max(0) as u32)
            {
                return false;
            }
        }
        if let Some(qty) = quantity {
            let (min_qty, max_qty) = forge_bounds::quantity_range(item);
            if qty < min_qty
                || qty > max_qty
                || item.quantity != Some(qty as u32)
                || Self::validate_forge_stack_quantity(item, qty as u32).is_err()
            {
                return false;
            }
        }
        true
    }

    fn is_noop_mutate_item_property(
        &self,
        item_index: i32,
        stat_id: i32,
        target_param: Option<u32>,
        delta: i32,
    ) -> bool {
        if delta != 0 {
            return false;
        }
        let Some(idx) = usize::try_from(item_index)
            .ok()
            .filter(|&i| i < self.player_items_with_container.len())
        else {
            return false;
        };
        if self.guard_forge_item_container(idx, item_index).is_err() {
            return false;
        }
        let item = match self.active_item_draft.as_ref() {
            Some(draft) if draft.item_index == item_index => &draft.item,
            _ => &self.player_items_with_container[idx].0,
        };
        if Self::guard_identified_v3_property_edit(item, item_index).is_err() {
            return false;
        }
        let Ok(stat_u32) = u32::try_from(stat_id) else {
            return false;
        };
        if Self::guard_item_property_selector(item, item_index, stat_u32, target_param).is_err() {
            return false;
        }
        let matches_target = |property: &ItemProperty| {
            property.stat_id == stat_u32 && target_param.is_none_or(|param| property.param == param)
        };
        let Some((prev_val, prop_param)) = item
            .properties
            .iter()
            .find(|p| matches_target(p))
            .or_else(|| item.stats.properties.iter().find(|p| matches_target(p)))
            .map(|p| (p.value, p.param))
        else {
            return false;
        };
        let Some((min_val, max_val, save_add)) = stat_value_bounds(stat_u32) else {
            return false;
        };
        if prev_val < min_val || prev_val > max_val {
            return false;
        }
        let is_free = self
            .free_affix_range_stats
            .get(&idx)
            .is_some_and(|free| free.contains(&(stat_u32, prop_param)));
        if !is_free
            && let Some((_, a_min, a_max)) =
                manufacture::resolve_property_affix_info(item, stat_u32, prop_param)
        {
            let eff_min = min_val.max(a_min);
            let eff_max = max_val.min(a_max);
            if eff_min <= eff_max && (prev_val < eff_min || prev_val > eff_max) {
                return false;
            }
        }
        let has_17 = item.properties.iter().any(|p| p.stat_id == 17)
            || item.stats.properties.iter().any(|p| p.stat_id == 17);
        let has_18 = item.properties.iter().any(|p| p.stat_id == 18)
            || item.stats.properties.iter().any(|p| p.stat_id == 18);
        let sync_ed_pair = (stat_u32 == 17 || stat_u32 == 18) && has_17 && has_18;
        if sync_ed_pair {
            let partner_add_17 = stat_value_bounds(17).map(|(_, _, sa)| sa).unwrap_or(save_add);
            let partner_add_18 = stat_value_bounds(18).map(|(_, _, sa)| sa).unwrap_or(save_add);
            let prop_synced = |prop: &ItemProperty| {
                if matches_target(prop) {
                    prop.value == prev_val && prop.raw_value == prev_val + save_add
                } else if prop.stat_id == 17 {
                    prop.value == prev_val && prop.raw_value == prev_val + partner_add_17
                } else if prop.stat_id == 18 {
                    prop.value == prev_val && prop.raw_value == prev_val + partner_add_18
                } else {
                    true
                }
            };
            return item.properties.iter().all(prop_synced)
                && item.stats.properties.iter().all(prop_synced);
        }
        let first_primary_synced = item
            .properties
            .iter()
            .find(|p| matches_target(p))
            .is_none_or(|p| p.value == prev_val && p.raw_value == prev_val + save_add);
        let first_mirror_synced = item
            .stats
            .properties
            .iter()
            .find(|p| matches_target(p))
            .is_none_or(|p| p.value == prev_val && p.raw_value == prev_val + save_add);
        first_primary_synced && first_mirror_synced
    }

    fn is_noop_set_item_property_param(
        &self,
        item_index: i32,
        stat_id: i32,
        target_param: Option<u32>,
        param: i32,
    ) -> bool {
        let Ok(stat_u32) = u32::try_from(stat_id) else {
            return false;
        };
        let Some(stat_def) = crate::data::stat_costs::STAT_COSTS
            .iter()
            .find(|s| s.id == stat_u32)
        else {
            return false;
        };
        if stat_def.save_param_bits == 0 {
            return false;
        }
        let Ok(param_u32) =
            validate_stat_param(stat_def.name, stat_def.save_param_bits, stat_id, param)
        else {
            return false;
        };
        if target_param.is_some_and(|tp| tp != param_u32) {
            return false;
        }
        let Some(idx) = usize::try_from(item_index)
            .ok()
            .filter(|&i| i < self.player_items_with_container.len())
        else {
            return false;
        };
        if self.guard_forge_item_container(idx, item_index).is_err() {
            return false;
        }
        let item = match self.active_item_draft.as_ref() {
            Some(draft) if draft.item_index == item_index => &draft.item,
            _ => &self.player_items_with_container[idx].0,
        };
        if Self::guard_identified_v3_property_edit(item, item_index).is_err()
            || Self::guard_item_property_selector(item, item_index, stat_u32, target_param).is_err()
        {
            return false;
        }
        let matches_target = |property: &ItemProperty| {
            property.stat_id == stat_u32 && target_param.is_none_or(|p| property.param == p)
        };
        let mut matched = false;
        for prop in item
            .properties
            .iter()
            .chain(item.stats.properties.iter())
            .filter(|p| matches_target(p))
        {
            matched = true;
            if prop.param != param_u32 {
                return false;
            }
        }
        matched
    }

    fn is_noop_edit_item_property(
        &self,
        item_index: i32,
        stat_id: i32,
        param: i32,
        edit: &ItemPropertyEdit,
    ) -> bool {
        let Some(stat) = u32::try_from(stat_id)
            .ok()
            .and_then(crate::domain::stats::stat_cost)
            .filter(|stat| stat.save_param_bits > 0)
        else {
            return false;
        };
        let Ok(key) = validate_stat_param(stat.name, stat.save_param_bits, stat_id, param) else {
            return false;
        };
        match edit {
            ItemPropertyEdit::AdjustPropertyValue { delta } => {
                self.is_noop_mutate_item_property(item_index, stat_id, Some(key), *delta)
            }
            ItemPropertyEdit::ChangePropertyParam { new_param } => {
                self.is_noop_set_item_property_param(item_index, stat_id, Some(key), *new_param)
            }
            ItemPropertyEdit::RemoveProperty => false,
        }
    }

    fn is_noop_set_item_identified(
        &self,
        item_index: i32,
        is_identified: bool,
        lossy: bool,
    ) -> bool {
        let Some(idx) = usize::try_from(item_index)
            .ok()
            .filter(|&i| i < self.player_items_with_container.len())
        else {
            return false;
        };
        if self.guard_forge_item_container(idx, item_index).is_err() {
            return false;
        }
        let container_kind = self.item_cards[idx].container;
        let item = match self.active_item_draft.as_ref() {
            Some(draft) if draft.item_index == item_index => &draft.item,
            _ => &self.player_items_with_container[idx].0,
        };
        if ensure_item_editable(item, item_index, false).is_err() {
            return false;
        }
        let is_v3_item = item
            .body
            .d2r_v3_auxiliary
            .as_ref()
            .is_some_and(|a| a.save_version == 0x69);
        if is_v3_item
            && (item.header.mode != 0
                || !matches!(
                    container_kind,
                    ContainerKind::Inventory
                        | ContainerKind::Stash
                        | ContainerKind::Cube
                        | ContainerKind::TempInventory
                ))
        {
            return false;
        }
        if !is_identified && lossy {
            let effective_quality = item.quality.or(item.header.quality);
            let is_domain_identifiable_quality = matches!(
                effective_quality,
                Some(
                    crate::domain::item::ItemQuality::Magic
                        | crate::domain::item::ItemQuality::Set
                        | crate::domain::item::ItemQuality::Rare
                        | crate::domain::item::ItemQuality::Unique
                        | crate::domain::item::ItemQuality::Crafted
                )
            );
            if item.is_runeword
                || item.header.is_runeword
                || !is_domain_identifiable_quality
                || !item.socketed_items.is_empty()
                || item.header.is_personalized
                || item.is_personalized
            {
                return false;
            }
        }
        item.is_identified == is_identified && item.header.is_identified == is_identified
    }

    fn quest_set_completed_is_noop(
        quest: &crate::domain::progression::quest::Quest,
        completed: bool,
    ) -> bool {
        let mut simulated = quest.clone();
        simulated.set_completed(completed);
        simulated.state() == quest.state()
    }

    fn is_noop_set_quests_batch(
        &self,
        difficulty: DifficultyMode,
        keys: &[String],
        completed: bool,
    ) -> bool {
        if keys.is_empty() {
            return true;
        }
        let diff = difficulty.as_index();
        let max_act = if self.is_expansion { 5 } else { 4 };
        let key_set: BTreeSet<&str> = keys.iter().map(String::as_str).collect();
        if key_set.iter().any(|&key| {
            !self.progression.quests.quests().iter().any(|quest| {
                quest.difficulty() == diff
                    && quest.act() <= max_act
                    && quest_key(quest.act(), quest.index()) == key
            })
        }) {
            return false;
        }
        self.progression
            .quests
            .quests()
            .iter()
            .filter(|q| {
                q.difficulty() == diff
                    && q.act() <= max_act
                    && key_set.contains(quest_key(q.act(), q.index()).as_str())
            })
            .all(|q| Self::quest_set_completed_is_noop(q, completed))
    }

    fn is_noop_set_all_diff_quests(&self, completed: bool) -> bool {
        let max_act = if self.is_expansion { 5 } else { 4 };
        self.progression
            .quests
            .quests()
            .iter()
            .filter(|q| q.act() <= max_act)
            .all(|q| Self::quest_set_completed_is_noop(q, completed))
    }

    fn is_noop_set_waypoints_batch(
        &self,
        difficulty: DifficultyMode,
        bits: &[i32],
        active: bool,
    ) -> bool {
        if bits.is_empty() {
            return true;
        }
        let diff = difficulty.as_index() as usize;
        let cap_bits = crate::domain::progression::waypoint::VersionalWaypointAxiom::resolve(
            self.is_expansion,
        )
        .total_waypoints;
        let max_bits = self.waypoints_by_diff[diff].waypoints().len().min(cap_bits);
        if bits
            .iter()
            .any(|&bit| bit < 0 || (bit as usize) >= max_bits)
        {
            return false;
        }
        let wps = self.waypoints_by_diff[diff].waypoints();
        bits.iter()
            .all(|&bit| wps[bit as usize].is_active() == active)
            && self
                .validate_waypoint_candidate(&self.waypoints_by_diff)
                .is_ok()
    }

    fn build_all_diff_waypoints_candidate(&self, active: bool) -> [WaypointSet; 3] {
        let max_act = if self.is_expansion { 5u8 } else { 4u8 };
        let mut candidate = self.waypoints_by_diff.clone();
        for set in &mut candidate {
            for wp in set.waypoints_mut().iter_mut() {
                if wp.act() <= max_act {
                    wp.set_active(active);
                }
            }
        }
        if !active {
            let harness_mode = match self.waypoint_mode {
                EditMode::Legit => {
                    crate::domain::progression::waypoint::WaypointHarnessMode::Strict
                }
                EditMode::Free => crate::domain::progression::waypoint::WaypointHarnessMode::Free,
            };
            let missing_towns = crate::domain::progression::waypoint::verify_waypoint_invariants(
                &candidate,
                &self.progression.quests,
                self.progression.difficulty,
                self.active_act,
                self.is_expansion,
                harness_mode,
            );
            for violation in missing_towns {
                if violation.kind
                    == crate::domain::progression::waypoint::WaypointInvariantKind::MissingTownWaypoint
                {
                    if let Some(set) = candidate.get_mut(violation.difficulty as usize) {
                        for wp in set.waypoints_mut().iter_mut() {
                            if wp.act() == violation.act && wp.index() == 0 {
                                wp.set_active(true);
                            }
                        }
                    }
                }
            }
        }
        candidate
    }

    fn waypoints_active_eq(&self, other: &[WaypointSet; 3]) -> bool {
        self.waypoints_by_diff
            .iter()
            .zip(other.iter())
            .all(|(a, b)| {
                a.waypoints()
                    .iter()
                    .zip(b.waypoints().iter())
                    .all(|(wa, wb)| wa.is_active() == wb.is_active())
            })
    }

    fn is_noop_set_all_diff_waypoints(&self, active: bool) -> bool {
        let candidate = self.build_all_diff_waypoints_candidate(active);
        self.waypoints_active_eq(&candidate)
            && self.validate_waypoint_candidate(&candidate).is_ok()
    }

    fn is_noop_character_field(&self, field: CharacterField, value: i32) -> bool {
        if self.stat_mode == EditMode::Legit && field == CharacterField::StatPoints {
            return false;
        }
        let alpha = self.save_version == 105;
        match field {
            CharacterField::Level => {
                (1..=99).contains(&value)
                    && value == i32::from(self.char_level)
                    && {
                        let (min_xp, max_xp) = char_xp_range_for_level(value as u8);
                        self.experience >= min_xp && self.experience <= max_xp
                    }
            }
            CharacterField::Strength => {
                (1..=1023).contains(&value) && self.attributes.actual_value(0, alpha) == Some(value)
            }
            CharacterField::Energy => {
                (1..=1023).contains(&value) && self.attributes.actual_value(1, alpha) == Some(value)
            }
            CharacterField::Dexterity => {
                (1..=1023).contains(&value) && self.attributes.actual_value(2, alpha) == Some(value)
            }
            CharacterField::Vitality => {
                (1..=1023).contains(&value) && self.attributes.actual_value(3, alpha) == Some(value)
            }
            CharacterField::StatPoints => {
                (0..=1023).contains(&value)
                    && self.attributes.actual_value(4, alpha).unwrap_or(0) == value
            }
            CharacterField::GoldCharacter => {
                value >= 0
                    && value <= i32::from(self.char_level.clamp(1, 99)) * 10_000
                    && self.attributes.actual_value(14, alpha).unwrap_or(0) == value
            }
            CharacterField::GoldStash => {
                value >= 0
                    && value <= StashGoldValue::MAX_STASH_GOLD as i32
                    && self.attributes.actual_value(15, alpha).unwrap_or(0) == value
            }
        }
    }

    fn is_noop_quick_move_same_container(
        &self,
        item_index: i32,
        target_container: ContainerKind,
    ) -> bool {
        if self
            .active_item_draft
            .as_ref()
            .is_some_and(|d| d.item_index == item_index)
        {
            return false;
        }
        self.selected_move_item_index == Some(item_index)
            && usize::try_from(item_index)
                .ok()
                .and_then(|i| self.item_cards.get(i))
                .is_some_and(|card| card.container == target_container)
    }

    fn is_noop_set_item_sockets(&self, item_index: i32, sockets: i32) -> bool {
        let Some(idx) = usize::try_from(item_index)
            .ok()
            .filter(|&i| i < self.player_items_with_container.len())
        else {
            return false;
        };
        if self.guard_forge_item_container(idx, item_index).is_err() {
            return false;
        }
        let item = match self.active_item_draft.as_ref() {
            Some(draft) if draft.item_index == item_index => &draft.item,
            _ => &self.player_items_with_container[idx].0,
        };
        if item.is_compact
            || item.header.is_compact
            || item.header.is_runeword
            || item.is_runeword
            || Self::guard_identified_v3_property_edit(item, item_index).is_err()
        {
            return false;
        }
        let max_sockets = compute_item_max_sockets(item);
        if max_sockets == 0
            || sockets < 0
            || sockets > max_sockets
            || sockets < item.socketed_items.len() as i32
        {
            return false;
        }
        i32::from(item.sockets.unwrap_or(0)) == sockets
    }

    fn is_noop_reset_stats(&self) -> bool {
        let alpha = self.save_version == 105;
        let rule = crate::data::char_base_stats::class_base_rule(self.char_class_id);
        let cur_str = self.attributes.actual_value(0, alpha).unwrap_or(rule.base_str);
        let cur_ene = self.attributes.actual_value(1, alpha).unwrap_or(rule.base_ene);
        let cur_dex = self.attributes.actual_value(2, alpha).unwrap_or(rule.base_dex);
        let cur_vit = self.attributes.actual_value(3, alpha).unwrap_or(rule.base_vit);
        cur_str == rule.base_str.max(1)
            && cur_ene == rule.base_ene.max(1)
            && cur_dex == rule.base_dex.max(1)
            && cur_vit == rule.base_vit.max(1)
    }

    fn is_noop_sync_stat_points_to_rules(&self) -> bool {
        let alpha = self.save_version == 105;
        let rule = crate::data::char_base_stats::class_base_rule(self.char_class_id);
        let lam_esen_bonus =
            crate::engine::character_sheet::count_lam_esen_bonuses(Some(&self.progression.quests));
        let lvl = i32::from(self.char_level.clamp(1, 99));
        let rule_cap =
            (lvl - 1) * crate::data::char_base_stats::STAT_POINTS_PER_LEVEL + lam_esen_bonus;
        let cur_str = self.attributes.actual_value(0, alpha).unwrap_or(rule.base_str);
        let cur_ene = self.attributes.actual_value(1, alpha).unwrap_or(rule.base_ene);
        let cur_dex = self.attributes.actual_value(2, alpha).unwrap_or(rule.base_dex);
        let cur_vit = self.attributes.actual_value(3, alpha).unwrap_or(rule.base_vit);
        let invested = (cur_str - rule.base_str).max(0)
            + (cur_ene - rule.base_ene).max(0)
            + (cur_dex - rule.base_dex).max(0)
            + (cur_vit - rule.base_vit).max(0);
        let next_unspent = (rule_cap - invested).clamp(0, 1023);
        let current_unspent = self.attributes.actual_value(4, alpha).unwrap_or(0).max(0);
        current_unspent == next_unspent
    }

    fn is_noop_reset_skills(&self) -> bool {
        crate::save::class_skill_base_id(self.char_class_id).is_some()
            && self.skill_section.0.iter().all(|&lvl| lvl == 0)
    }

    fn is_noop_same_cell_move(
        &self,
        item_index: i32,
        target_container: ContainerKind,
        x: i32,
        y: i32,
    ) -> bool {
        if self
            .active_item_draft
            .as_ref()
            .is_some_and(|d| d.item_index == item_index)
        {
            return false;
        }
        if let (Some((src_page, src_idx)), Some(dst_page)) = (
            decode_shared_stash_item_index(item_index),
            shared_stash_page_index(target_container),
        ) {
            return src_page == dst_page
                && self
                    .shared_stash
                    .as_ref()
                    .and_then(|s| s.tab_items(src_page))
                    .and_then(|items| items.get(src_idx))
                    .is_some_and(|it| i32::from(it.header.x) == x && i32::from(it.header.y) == y);
        }
        if !matches!(
            target_container,
            ContainerKind::Inventory
                | ContainerKind::Stash
                | ContainerKind::Cube
                | ContainerKind::Belt
                | ContainerKind::TempInventory
                | ContainerKind::MercEquipment
                | ContainerKind::MercReplaced
        ) {
            return false;
        }
        usize::try_from(item_index)
            .ok()
            .and_then(|i| self.item_cards.get(i))
            .is_some_and(|card| card.container == target_container && card.x == x && card.y == y)
    }

    fn is_noop_character_experience(&self, experience: f64) -> bool {
        if !experience.is_finite()
            || experience.fract() != 0.0
            || experience < 0.0
            || experience > f64::from(u32::MAX)
        {
            return false;
        }
        let xp = experience.round() as u32;
        xp == self.experience && char_level_for_experience(xp) == self.char_level
    }

    fn is_noop_quest_semantic_status(
        &self,
        difficulty: DifficultyMode,
        key: &str,
        status: QuestSemanticStatusView,
    ) -> bool {
        let diff = difficulty.as_index();
        let max_act = if self.is_expansion { 5 } else { 4 };
        let domain_status = match status {
            QuestSemanticStatusView::QuestUnstarted => {
                crate::domain::progression::quest::QuestSemanticStatus::Unstarted
            }
            QuestSemanticStatusView::QuestInProgress => {
                crate::domain::progression::quest::QuestSemanticStatus::InProgress
            }
            QuestSemanticStatusView::QuestRewardPending => {
                crate::domain::progression::quest::QuestSemanticStatus::RewardPending
            }
            QuestSemanticStatusView::QuestCompleted => {
                crate::domain::progression::quest::QuestSemanticStatus::Completed
            }
        };
        self.progression
            .quests
            .quests()
            .iter()
            .find(|q| {
                q.difficulty() == diff
                    && q.act() <= max_act
                    && quest_key(q.act(), q.index()) == key
            })
            .is_some_and(|q| q.semantic_status() == domain_status)
    }

    fn stage_dismissed_merc_for_act_switch(
        &mut self,
        current_act: i32,
    ) -> Result<(), ActionRejection> {
        if !self.merc_hired {
            return Ok(());
        }
        self.guard_active_forge_draft_not_in_container(
            ContainerKind::MercEquipment,
            "forge_draft_active_on_merc_switch",
            "Apply or discard the active Item Forge draft on the mercenary item before switching mercenaries.",
        )?;
        let has_active_items = self
            .item_cards
            .iter()
            .any(|card| card.container == ContainerKind::MercEquipment);
        let has_replaced_items = self
            .item_cards
            .iter()
            .any(|card| card.container == ContainerKind::MercReplaced);
        if has_active_items && has_replaced_items {
            return Err(ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "merc_replaced_staging_occupied",
                "Clear or restore the staged Replaced Mercenary items before switching away from an equipped mercenary.",
            )
            .with_target("merc_replaced")
            .with_recovery(SuggestedRecovery::SuggestClearSlot));
        }
        // Preserve existing Replaced Staging metadata when switching through an unequipped interim Act.
        if has_active_items || !has_replaced_items || self.dismissed_merc.is_none() {
            self.dismissed_merc = Some((self.merc_state.clone(), self.merc_level, current_act));
        }
        for card in &mut self.item_cards {
            if card.container == ContainerKind::MercEquipment {
                card.container = ContainerKind::MercReplaced;
            }
        }
        Ok(())
    }

    /// Applies one `UiIntent` in Rust and returns a `SessionEnvelope`.
    pub fn apply_intent(&mut self, intent: UiIntent) -> SessionEnvelope {
        let draft_item_idx = self.active_item_draft.as_ref().map(|d| d.item_index);
        let is_draft_scoped = match &intent {
            UiIntent::MutateItemBase { item_index, .. }
            | UiIntent::MutateItemProperty { item_index, .. }
            | UiIntent::AddItemProperty { item_index, .. }
            | UiIntent::RemoveItemProperty { item_index, .. }
            | UiIntent::SetItemPropertyParam { item_index, .. }
            | UiIntent::EditItemProperty { item_index, .. }
            | UiIntent::SetItemIdentified { item_index, .. }
            | UiIntent::SetItemSockets { item_index, .. }
            | UiIntent::InsertSocketedRune { item_index, .. }
            | UiIntent::ClearSocketedItems { item_index }
            | UiIntent::SetItemSingleSkillBonus { item_index, .. }
            | UiIntent::SetItemSkillCharges { item_index, .. }
            | UiIntent::SetItemAffixSlot { item_index, .. }
            | UiIntent::SetItemRareName { item_index, .. }
            | UiIntent::SetItemQuality { item_index, .. }
            | UiIntent::ConvertItemQuality { item_index, .. }
            | UiIntent::ConvertItemToUnique { item_index, .. }
            | UiIntent::RestoreUniqueEffect { item_index, .. }
            | UiIntent::ApplyRunewordToItem { item_index, .. }
            | UiIntent::DetachRunewordFromItem { item_index } => {
                draft_item_idx == Some(*item_index)
            }
            _ => false,
        };
        let mutates_history = !is_draft_scoped
            && matches!(
                intent,
                UiIntent::SetMercLevel { .. }
                    | UiIntent::SelectMercAct { .. }
                    | UiIntent::SelectMercSubtype { .. }
                    | UiIntent::SelectMercName { .. }
                    | UiIntent::RestoreReplacedMerc
                    | UiIntent::ClearReplacedMerc { .. }
                    | UiIntent::ToggleQuest { .. }
                    | UiIntent::SetQuestSemanticStatus { .. }
                    | UiIntent::SetQuestsBatch { .. }
                    | UiIntent::SetAllDiffQuests { .. }
                    | UiIntent::ToggleWaypoint { .. }
                    | UiIntent::SetWaypointsBatch { .. }
                    | UiIntent::SetAllDiffWaypoints { .. }
                    | UiIntent::SetCharacterField { .. }
                    | UiIntent::SetCharacterExperience { .. }
                    | UiIntent::RestoreOriginalExperience
                    | UiIntent::ResetStats
                    | UiIntent::SyncStatPointsToRules
                    | UiIntent::SetCharacterName { .. }
                    | UiIntent::MoveItem { .. }
                    | UiIntent::ClearTempInventory
                    | UiIntent::DisposeHeldItem
                    | UiIntent::AdjustSkillRank { .. }
                    | UiIntent::ResetSkills
                    | UiIntent::SpawnShopItem { .. }
                    | UiIntent::BuyRolledShopItem { .. }
                    | UiIntent::ManufactureItem { .. }
                    | UiIntent::SetItemIdentified { .. }
                    | UiIntent::SetItemSockets { .. }
                    | UiIntent::InsertSocketedRune { .. }
                    | UiIntent::ClearSocketedItems { .. }
                    | UiIntent::SetItemSingleSkillBonus { .. }
                    | UiIntent::SetItemSkillCharges { .. }
                    | UiIntent::SetItemAffixSlot { .. }
                    | UiIntent::SetItemRareName { .. }
                    | UiIntent::SetItemQuality { .. }
                    | UiIntent::ConvertItemQuality { .. }
                    | UiIntent::ConvertItemToUnique { .. }
                    | UiIntent::RestoreUniqueEffect { .. }
                    | UiIntent::MutateItemBase { .. }
                    | UiIntent::MutateItemProperty { .. }
                    | UiIntent::AddItemProperty { .. }
                    | UiIntent::RemoveItemProperty { .. }
                    | UiIntent::SetItemPropertyParam { .. }
                    | UiIntent::EditItemProperty { .. }
                    | UiIntent::ApplyItemForgeDraft
                    | UiIntent::QuickMoveItem { .. }
                    | UiIntent::DuplicateItem { .. }
                    | UiIntent::DeleteItem { .. }
                    | UiIntent::SocketHeldItemInto { .. }
                    | UiIntent::ApplyRunewordToItem { .. }
                    | UiIntent::DetachRunewordFromItem { .. }
                    | UiIntent::SetSharedStashGold { .. }
                    | UiIntent::SetSharedAdvancedQuantity { .. }
                    | UiIntent::MoveSharedStashItem { .. }
            )
            && !matches!(
                intent,
                UiIntent::ApplyItemForgeDraft
                    if self.active_item_draft.as_ref().is_none_or(|d| !d.dirty)
            )
            && !matches!(
                intent,
                UiIntent::SelectMercAct { act_index }
                    if self.merc_hired && act_index == self.active_merc_act()
            )
            && !matches!(
                intent,
                UiIntent::SelectMercSubtype { act_index, subtype_id }
                    if self.is_current_merc_subtype(act_index, subtype_id)
            )
            && !matches!(
                intent,
                UiIntent::SelectMercName { name_id }
                    if self.merc_hired && name_id == i32::from(self.merc_state.name_id)
            )
            && !matches!(intent, UiIntent::AdjustSkillRank { delta: 0, .. })
            && !matches!(
                intent,
                UiIntent::SetQuestsBatch {
                    difficulty,
                    ref keys,
                    completed,
                } if self.is_noop_set_quests_batch(difficulty, keys, completed)
            )
            && !matches!(
                intent,
                UiIntent::SetAllDiffQuests { completed }
                    if self.is_noop_set_all_diff_quests(completed)
            )
            && !matches!(
                intent,
                UiIntent::SetWaypointsBatch {
                    difficulty,
                    ref bits,
                    active,
                } if self.is_noop_set_waypoints_batch(difficulty, bits, active)
            )
            && !matches!(
                intent,
                UiIntent::SetAllDiffWaypoints { active }
                    if self.is_noop_set_all_diff_waypoints(active)
            )
            && !matches!(
                intent,
                UiIntent::SetItemIdentified {
                    item_index,
                    is_identified,
                    lossy,
                } if self.is_noop_set_item_identified(item_index, is_identified, lossy)
            )
            && !matches!(
                intent,
                UiIntent::ClearTempInventory if !self.has_temp_inventory_items()
            )
            && !matches!(
                intent,
                UiIntent::SetMercLevel { level }
                    if self.merc_hired
                        && level == self.merc_level
                        && self.merc_state.experience == merc::exp_for_merc_level(level)
            )
            && !matches!(
                intent,
                UiIntent::SetCharacterName { ref name } if name.trim() == self.char_name
            )
            && !matches!(
                intent,
                UiIntent::RestoreOriginalExperience
                    if self.experience == self.original_experience
                        && self.char_level == self.original_level.clamp(1, 99)
            )
            && !matches!(
                intent,
                UiIntent::SetCharacterExperience { experience }
                    if self.is_noop_character_experience(experience)
            )
            && !matches!(
                intent,
                UiIntent::SetQuestSemanticStatus {
                    difficulty,
                    ref key,
                    status,
                } if self.is_noop_quest_semantic_status(difficulty, key, status)
            )
            && !matches!(intent, UiIntent::ResetStats if self.is_noop_reset_stats())
            && !matches!(
                intent,
                UiIntent::SyncStatPointsToRules if self.is_noop_sync_stat_points_to_rules()
            )
            && !matches!(intent, UiIntent::ResetSkills if self.is_noop_reset_skills())
            && !matches!(
                intent,
                UiIntent::MoveItem {
                    item_index,
                    target_container,
                    x,
                    y,
                } if self.is_noop_same_cell_move(item_index, target_container, x, y)
            )
            && !matches!(
                intent,
                UiIntent::SetCharacterField { field, value }
                    if self.is_noop_character_field(field, value)
            )
            && !matches!(
                intent,
                UiIntent::QuickMoveItem {
                    item_index,
                    target_container,
                } if self.is_noop_quick_move_same_container(item_index, target_container)
            )
            && !matches!(
                intent,
                UiIntent::SetItemSockets {
                    item_index,
                    sockets,
                } if self.is_noop_set_item_sockets(item_index, sockets)
            )
            && !matches!(
                intent,
                UiIntent::MutateItemBase {
                    item_index,
                    defense,
                    current_durability,
                    max_durability,
                    quantity,
                    is_ethereal,
                } if self.is_noop_mutate_item_base(
                    item_index,
                    defense,
                    current_durability,
                    max_durability,
                    quantity,
                    is_ethereal,
                )
            )
            && !matches!(
                intent,
                UiIntent::MutateItemProperty {
                    item_index,
                    stat_id,
                    delta,
                } if self.is_noop_mutate_item_property(item_index, stat_id, None, delta)
            )
            && !matches!(
                intent,
                UiIntent::SetItemPropertyParam {
                    item_index,
                    stat_id,
                    param,
                } if self.is_noop_set_item_property_param(item_index, stat_id, None, param)
            )
            && !matches!(
                intent,
                UiIntent::EditItemProperty {
                    item_index,
                    stat_id,
                    param,
                    ref edit,
                } if self.is_noop_edit_item_property(item_index, stat_id, param, edit)
            );
        let pre_snapshot = if mutates_history {
            Some(self.capture_snapshot())
        } else {
            None
        };
        match self.apply_intent_inner(intent) {
            Ok(()) => {
                if let Some(snap) = pre_snapshot {
                    self.undo_stack.push(snap);
                    self.redo_stack.clear();
                }
                self.revision = self.revision.saturating_add(1);
                SessionEnvelope {
                    ok: true,
                    session: Some(self.project_after_intent()),
                    rejection: None,
                }
            }
            Err(rejection) => SessionEnvelope {
                ok: false,
                session: Some(self.project_after_intent()),
                rejection: Some(rejection),
            },
        }
    }

    fn apply_intent_inner(&mut self, intent: UiIntent) -> Result<(), ActionRejection> {
        match intent {
            UiIntent::SelectResDifficulty { difficulty } => {
                self.res_difficulty = difficulty;
                Ok(())
            }
            UiIntent::SelectSkillMode { mode } => {
                self.skill_mode = mode;
                Ok(())
            }
            UiIntent::SelectStatMode { mode } => {
                self.stat_mode = mode;
                Ok(())
            }
            UiIntent::SelectWaypointMode { mode } => {
                self.waypoint_mode = mode;
                Ok(())
            }
            UiIntent::SetAffixRangeStrict {
                item_index,
                stat_id,
                param,
                strict,
            } => {
                let _target = self.resolve_forge_item_target(item_index)?;
                let index = item_index as usize;
                let (Ok(stat), Ok(param)) = (u32::try_from(stat_id), u32::try_from(param)) else {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionStatOutOfRange,
                        "invalid_affix_range_property",
                        format!("Invalid property identity ({stat_id}, {param}) for item {item_index}."),
                    )
                    .with_target(format!("stat_{stat_id}")));
                };
                let key = (stat, param);
                if !strict {
                    self.free_affix_range_stats.entry(index).or_default().insert(key);
                } else if let std::collections::btree_map::Entry::Occupied(mut entry) =
                    self.free_affix_range_stats.entry(index)
                {
                    entry.get_mut().remove(&key);
                    if entry.get().is_empty() {
                        entry.remove();
                    }
                }
                Ok(())
            }
            UiIntent::ResetStats => self.apply_reset_stats(),
            UiIntent::SyncStatPointsToRules => self.apply_sync_stat_points_to_rules(),
            UiIntent::SetMercLevel { level } => {
                if !(1..=98).contains(&level) {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionStatOutOfRange,
                        "merc_level_out_of_range",
                        format!("Mercenary level must stay within 1..=98 (got {level})"),
                    )
                    .with_target("merc_level")
                    .with_recovery(SuggestedRecovery::SuggestAdjustValue));
                }
                if !self.merc_hired {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionInvalidPlacement,
                        "merc_not_hired",
                        "Hire or select a mercenary Act before changing mercenary level.",
                    )
                    .with_target("merc_level")
                    .with_recovery(SuggestedRecovery::SuggestUndo));
                }
                let expected_xp = merc::exp_for_merc_level(level);
                if level == self.merc_level && self.merc_state.experience == expected_xp {
                    return Ok(());
                }
                self.merc_level = level;
                self.merc_state.experience = expected_xp;
                self.has_merc_edits = true;
                self.dirty = true;
                Ok(())
            }
            UiIntent::SelectMercAct { act_index } => {
                if !matches!(act_index, 1 | 2 | 3 | 5) {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionStatOutOfRange,
                        "invalid_merc_act",
                        format!("Mercenary act must be 1, 2, 3, or 5 (got {act_index})"),
                    )
                    .with_target("merc_act")
                    .with_recovery(SuggestedRecovery::SuggestAdjustValue));
                }
                if !self.is_expansion && act_index == 5 {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionInvalidPlacement,
                        "expansion_merc_on_classic",
                        "Act 5 mercenaries are not available on Classic (non-Expansion) saves.",
                    )
                    .with_target("merc_act"));
                }
                let current_act = self.active_merc_act();
                if self.merc_hired && current_act == act_index {
                    return Ok(());
                }
                self.stage_dismissed_merc_for_act_switch(current_act)?;
                self.merc_hired = true;
                self.merc_act_override = Some(act_index);
                merc::apply_merc_act_preset(&mut self.merc_state, act_index);
                if self.merc_level <= 1 {
                    let target_lvl = (i32::from(self.char_level) - 1).clamp(1, 98);
                    self.merc_level = target_lvl;
                    self.merc_state.experience = merc::exp_for_merc_level(target_lvl);
                }
                self.has_merc_edits = true;
                self.dirty = true;
                Ok(())
            }
            UiIntent::SelectMercSubtype {
                act_index,
                subtype_id,
            } => {
                if !matches!(act_index, 1 | 2 | 3 | 5) {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionStatOutOfRange,
                        "invalid_merc_act",
                        format!("Mercenary act must be 1, 2, 3, or 5 (got {act_index})"),
                    )
                    .with_target("merc_act")
                    .with_recovery(SuggestedRecovery::SuggestAdjustValue));
                }
                if !self.is_expansion && act_index == 5 {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionInvalidPlacement,
                        "expansion_merc_on_classic",
                        "Act 5 mercenaries are not available on Classic (non-Expansion) saves.",
                    )
                    .with_target("merc_act"));
                }
                if self.is_current_merc_subtype(act_index, subtype_id) {
                    return Ok(());
                }
                let valid_subtype = u8::try_from(subtype_id).ok().and_then(|id| {
                    crate::data::merc_subtypes::resolve_merc_subtype(act_index, id)
                        .map(|entry| (id, entry))
                });
                let Some((wire_id, entry)) = valid_subtype else {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionStatOutOfRange,
                        "invalid_merc_subtype",
                        format!(
                            "Mercenary subtype {subtype_id} is not valid for Act {act_index}."
                        ),
                    )
                    .with_target("merc_subtype")
                    .with_recovery(SuggestedRecovery::SuggestAdjustValue));
                };
                let current_act = self.active_merc_act();
                if self.merc_hired
                    && current_act == act_index
                    && self.merc_state.d2r_v3_identity.is_some()
                    && entry.requires_one_handed_swords()
                {
                    for card in self.item_cards.iter().filter(|card| {
                        card.container == ContainerKind::MercEquipment && matches!(card.x, 4 | 5)
                    }) {
                        if let Err(code) =
                            merc::item_fits_merc_slot(&card.code, card.x, act_index, Some(entry))
                        {
                            return Err(ActionRejection::new(
                                RejectionCode::RejectionInvalidPlacement,
                                code,
                                format!(
                                    "Move '{}' to storage before selecting Frenzy. Frenzy can equip only one-handed swords.",
                                    card.code.trim()
                                ),
                            )
                            .with_target("merc_subtype"));
                        }
                    }
                }
                if !self.merc_hired || current_act != act_index {
                    self.stage_dismissed_merc_for_act_switch(current_act)?;
                    self.merc_hired = true;
                    self.merc_act_override = Some(act_index);
                    merc::apply_merc_act_preset(&mut self.merc_state, act_index);
                    if self.merc_level <= 1 {
                        let target_lvl = (i32::from(self.char_level) - 1).clamp(1, 98);
                        self.merc_level = target_lvl;
                        self.merc_state.experience = merc::exp_for_merc_level(target_lvl);
                    }
                }
                merc::apply_merc_subtype_preset(&mut self.merc_state, entry, wire_id);
                self.has_merc_edits = true;
                self.dirty = true;
                Ok(())
            }
            UiIntent::SelectMercName { name_id } => {
                if !self.merc_hired {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionInvalidPlacement,
                        "merc_not_hired",
                        "Hire or select a mercenary Act before choosing a mercenary name.",
                    )
                    .with_target("merc_name")
                    .with_recovery(SuggestedRecovery::SuggestUndo));
                }
                if name_id == i32::from(self.merc_state.name_id) {
                    return Ok(());
                }
                let current_act = self.active_merc_act();
                let valid_entry = u16::try_from(name_id)
                    .ok()
                    .and_then(|id| {
                        crate::data::merc_names::merc_names_for_act(current_act)
                            .iter()
                            .find(|e| e.id == id)
                    });
                let Some(entry) = valid_entry else {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionStatOutOfRange,
                        "invalid_merc_name",
                        format!("Mercenary name id {name_id} is not valid for Act {current_act}."),
                    )
                    .with_target("merc_name")
                    .with_recovery(SuggestedRecovery::SuggestAdjustValue));
                };
                self.merc_state.name_id = entry.id;
                self.has_merc_edits = true;
                self.dirty = true;
                Ok(())
            }
            UiIntent::RestoreReplacedMerc => {
                let has_replaced_items = self
                    .item_cards
                    .iter()
                    .any(|c| c.container == ContainerKind::MercReplaced);
                if self.dismissed_merc.is_none() && !has_replaced_items {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionInvalidPlacement,
                        "no_replaced_merc",
                        "No replaced mercenary is staged for restoration.",
                    )
                    .with_target("merc_replaced"));
                }
                self.guard_active_forge_draft_not_in_container(
                    ContainerKind::MercEquipment,
                    "forge_draft_active_on_merc_switch",
                    "Apply or discard the active Item Forge draft on the mercenary item before switching mercenaries.",
                )?;
                let has_active_items = self
                    .item_cards
                    .iter()
                    .any(|c| c.container == ContainerKind::MercEquipment);
                let current_act = self
                    .merc_act_override
                    .unwrap_or_else(|| merc::inferred_merc_act(&self.merc_state, has_active_items));
                let prev_active = if self.merc_hired {
                    Some((self.merc_state.clone(), self.merc_level, current_act))
                } else {
                    None
                };
                if let Some((old_state, old_lvl, old_act)) = self.dismissed_merc.take() {
                    self.merc_state = old_state;
                    self.merc_level = old_lvl;
                    self.merc_act_override = Some(old_act);
                }
                self.dismissed_merc = prev_active;
                for card in &mut self.item_cards {
                    if card.container == ContainerKind::MercEquipment {
                        card.container = ContainerKind::MercReplaced;
                    } else if card.container == ContainerKind::MercReplaced {
                        card.container = ContainerKind::MercEquipment;
                    }
                }
                self.merc_hired = true;
                self.has_merc_edits = true;
                self.dirty = true;
                Ok(())
            }
            UiIntent::ClearReplacedMerc { reclaim_to_storage } => {
                let has_replaced_items = self
                    .item_cards
                    .iter()
                    .any(|c| c.container == ContainerKind::MercReplaced);
                if self.dismissed_merc.is_none() && !has_replaced_items {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionInvalidPlacement,
                        "no_replaced_merc",
                        "No replaced mercenary staging to clear.",
                    )
                    .with_target("merc_replaced"));
                }
                if reclaim_to_storage {
                    let mut pre_reclaim = self.capture_snapshot();
                    let replaced_indices: Vec<i32> = self
                        .item_cards
                        .iter()
                        .filter(|c| c.container == ContainerKind::MercReplaced)
                        .map(|c| c.index)
                        .collect();
                    for idx_val in replaced_indices {
                        let (w, h) = self
                            .item_cards
                            .get(idx_val as usize)
                            .map(|c| (c.width.max(1), c.height.max(1)))
                            .unwrap_or((1, 1));
                        let moved = if let Some((fx, fy)) =
                            self.find_free_grid_slot(ContainerKind::Inventory, 10, 4, w, h)
                        {
                            self.apply_move_item(idx_val, ContainerKind::Inventory, fx, fy)
                        } else if let Some((fx, fy)) =
                            self.find_free_grid_slot(ContainerKind::Stash, 10, 10, w, h)
                        {
                            self.apply_move_item(idx_val, ContainerKind::Stash, fx, fy)
                        } else if let Some((fx, fy)) =
                            self.find_free_grid_slot(ContainerKind::TempInventory, 9, 4, w, h)
                        {
                            self.apply_move_item(idx_val, ContainerKind::TempInventory, fx, fy)
                        } else {
                            self.swap_snapshot(&mut pre_reclaim);
                            return Err(ActionRejection::new(
                                RejectionCode::RejectionInventoryFull,
                                "no_free_slot",
                                "Inventory, Stash, and Temp Inventory do not have enough free space to reclaim all replaced mercenary items.",
                            )
                            .with_target("merc_replaced")
                            .with_recovery(SuggestedRecovery::SuggestClearSlot));
                        };
                        if let Err(err) = moved {
                            self.swap_snapshot(&mut pre_reclaim);
                            return Err(err);
                        }
                    }
                }
                self.remove_player_items(|card| card.container == ContainerKind::MercReplaced);
                self.dismissed_merc = None;
                self.has_merc_edits = true;
                self.dirty = true;
                Ok(())
            }
            UiIntent::ToggleQuest { difficulty, key } => {
                let diff = difficulty.as_index();
                let max_act = if self.is_expansion { 5 } else { 4 };
                let Some(quest) = self
                    .progression
                    .quests
                    .quests_mut()
                    .iter_mut()
                    .find(|q| {
                        q.difficulty() == diff
                            && q.act() <= max_act
                            && quest_key(q.act(), q.index()) == key
                    })
                else {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionUnknown,
                        "unknown_quest_key",
                        format!("Unknown quest key `{key}` for {difficulty:?}"),
                    )
                    .with_target(key));
                };
                let next = !quest.is_completed();
                quest.set_completed(next);
                self.dirty = true;
                Ok(())
            }
            UiIntent::SetQuestSemanticStatus {
                difficulty,
                key,
                status,
            } => {
                let diff = difficulty.as_index();
                let max_act = if self.is_expansion { 5 } else { 4 };
                let Some(quest) = self
                    .progression
                    .quests
                    .quests_mut()
                    .iter_mut()
                    .find(|q| {
                        q.difficulty() == diff
                            && q.act() <= max_act
                            && quest_key(q.act(), q.index()) == key
                    })
                else {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionUnknown,
                        "unknown_quest_key",
                        format!("Unknown quest key `{key}` for {difficulty:?}"),
                    )
                    .with_target(key));
                };
                let domain_status = match status {
                    QuestSemanticStatusView::QuestUnstarted => {
                        crate::domain::progression::quest::QuestSemanticStatus::Unstarted
                    }
                    QuestSemanticStatusView::QuestInProgress => {
                        crate::domain::progression::quest::QuestSemanticStatus::InProgress
                    }
                    QuestSemanticStatusView::QuestRewardPending => {
                        crate::domain::progression::quest::QuestSemanticStatus::RewardPending
                    }
                    QuestSemanticStatusView::QuestCompleted => {
                        crate::domain::progression::quest::QuestSemanticStatus::Completed
                    }
                };
                if quest.semantic_status() == domain_status {
                    return Ok(());
                }
                quest.set_semantic_status(domain_status);
                self.dirty = true;
                Ok(())
            }
            UiIntent::SetQuestsBatch {
                difficulty,
                keys,
                completed,
            } => {
                if self.is_noop_set_quests_batch(difficulty, &keys, completed) {
                    return Ok(());
                }
                let diff = difficulty.as_index();
                let max_act = if self.is_expansion { 5 } else { 4 };
                let key_set: BTreeSet<String> = keys.into_iter().collect();
                if let Some(key) = key_set.iter().find(|key| {
                    !self.progression.quests.quests().iter().any(|quest| {
                        quest.difficulty() == diff
                            && quest.act() <= max_act
                            && quest_key(quest.act(), quest.index()) == key.as_str()
                    })
                }) {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionUnknown,
                        "unknown_quest_batch",
                        format!(
                            "Unknown quest key `{key}` for {difficulty:?}; no quests were changed."
                        ),
                    )
                    .with_target(key.clone()));
                }
                let mut matched = 0usize;
                for quest in self.progression.quests.quests_mut().iter_mut() {
                    if quest.difficulty() == diff
                        && quest.act() <= max_act
                        && key_set.contains(&quest_key(quest.act(), quest.index()))
                    {
                        quest.set_completed(completed);
                        matched += 1;
                    }
                }
                if matched == 0 && !key_set.is_empty() {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionUnknown,
                        "unknown_quest_batch",
                        format!("No matching quests found for {difficulty:?}"),
                    ));
                }
                if matched > 0 {
                    self.dirty = true;
                }
                Ok(())
            }
            UiIntent::SetAllDiffQuests { completed } => {
                if self.is_noop_set_all_diff_quests(completed) {
                    return Ok(());
                }
                let max_act = if self.is_expansion { 5 } else { 4 };
                for quest in self.progression.quests.quests_mut().iter_mut() {
                    if quest.act() <= max_act {
                        quest.set_completed(completed);
                    }
                }
                self.dirty = true;
                Ok(())
            }
            UiIntent::ToggleWaypoint { difficulty, bit } => {
                let diff = difficulty.as_index() as usize;
                let cap_bits = crate::domain::progression::waypoint::VersionalWaypointAxiom::resolve(
                    self.is_expansion,
                )
                .total_waypoints;
                let max_bits = self.waypoints_by_diff[diff].waypoints().len().min(cap_bits) as i32;
                if bit < 0 || bit >= max_bits {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionStatOutOfRange,
                        "waypoint_bit_out_of_range",
                        format!("Waypoint bit {bit} is outside 0..{max_bits}"),
                    )
                    .with_target(format!("wp_{diff}_{bit}"))
                    .with_recovery(SuggestedRecovery::SuggestAdjustValue));
                }
                let mut candidate = self.waypoints_by_diff.clone();
                let wp = &mut candidate[diff].waypoints_mut()[bit as usize];
                let next = !wp.is_active();
                wp.set_active(next);
                self.validate_waypoint_candidate(&candidate)?;
                self.waypoints_by_diff = candidate;
                self.dirty = true;
                Ok(())
            }
            UiIntent::SetWaypointsBatch {
                difficulty,
                bits,
                active,
            } => {
                if self.is_noop_set_waypoints_batch(difficulty, &bits, active) {
                    return Ok(());
                }
                let diff = difficulty.as_index() as usize;
                let cap_bits = crate::domain::progression::waypoint::VersionalWaypointAxiom::resolve(
                    self.is_expansion,
                )
                .total_waypoints;
                let max_bits = self.waypoints_by_diff[diff].waypoints().len().min(cap_bits);
                let touched = !bits.is_empty();
                if let Some(bit) = bits
                    .iter()
                    .copied()
                    .find(|&bit| bit < 0 || (bit as usize) >= max_bits)
                {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionStatOutOfRange,
                        "waypoint_bit_out_of_range",
                        format!("Waypoint bit {bit} is outside 0..{max_bits}"),
                    )
                    .with_target(format!("wp_{diff}_{bit}"))
                    .with_recovery(SuggestedRecovery::SuggestAdjustValue));
                }
                let mut candidate = self.waypoints_by_diff.clone();
                let wps = candidate[diff].waypoints_mut();
                for bit in bits {
                    wps[bit as usize].set_active(active);
                }
                if touched {
                    self.validate_waypoint_candidate(&candidate)?;
                    self.waypoints_by_diff = candidate;
                    self.dirty = true;
                }
                Ok(())
            }
            UiIntent::SetAllDiffWaypoints { active } => {
                let candidate = self.build_all_diff_waypoints_candidate(active);
                self.validate_waypoint_candidate(&candidate)?;
                if self.waypoints_active_eq(&candidate) {
                    return Ok(());
                }
                self.waypoints_by_diff = candidate;
                self.dirty = true;
                Ok(())
            }
            UiIntent::SetCharacterField { field, value } => {
                if self.is_noop_character_field(field, value) {
                    return Ok(());
                }
                let mut legit_next_unspent: Option<u32> = None;
                if self.stat_mode == EditMode::Legit {
                    let alpha = self.save_version == 105;
                    let class_rule = crate::data::char_base_stats::class_base_rule(self.char_class_id);
                    let unspent_now = self.attributes.actual_value(4, alpha).unwrap_or(0).max(0);
                    match field {
                        CharacterField::StatPoints => {
                            return Err(ActionRejection::new(
                                RejectionCode::RejectionStatOutOfRange,
                                "stat_points_locked_in_legit_mode",
                                "Unspent stat points are rule-managed in Legit mode. Switch to Free mode or use Sync to Rules.",
                            )
                            .with_target("stat_points")
                            .with_recovery(SuggestedRecovery::SuggestAdjustValue));
                        }
                        CharacterField::Strength
                        | CharacterField::Dexterity
                        | CharacterField::Vitality
                        | CharacterField::Energy => {
                            let (stat_id, base_min, target_name) = match field {
                                CharacterField::Strength => (0u32, class_rule.base_str, "strength"),
                                CharacterField::Dexterity => (2u32, class_rule.base_dex, "dexterity"),
                                CharacterField::Vitality => (3u32, class_rule.base_vit, "vitality"),
                                CharacterField::Energy => (1u32, class_rule.base_ene, "energy"),
                                _ => unreachable!(),
                            };
                            let current_val = self.attributes.actual_value(stat_id, alpha).unwrap_or(0);
                            let floor_val = base_min.min(current_val);
                            if value < floor_val {
                                return Err(ActionRejection::new(
                                    RejectionCode::RejectionStatOutOfRange,
                                    "stat_below_class_base",
                                    format!("Cannot reduce {target_name} below class base ({base_min}) in Legit mode."),
                                )
                                .with_target(target_name)
                                .with_recovery(SuggestedRecovery::SuggestAdjustValue));
                            }
                            let delta = value - current_val;
                            if delta > unspent_now {
                                return Err(ActionRejection::new(
                                    RejectionCode::RejectionStatOutOfRange,
                                    "insufficient_stat_points",
                                    format!(
                                        "Insufficient unspent stat points (need {delta}, remaining {unspent_now}) in Legit mode."
                                    ),
                                )
                                .with_target(target_name)
                                .with_recovery(SuggestedRecovery::SuggestAdjustValue));
                            }
                            let next_unspent_i32 = unspent_now - delta;
                            if next_unspent_i32 > 1023 {
                                return Err(ActionRejection::new(
                                    RejectionCode::RejectionStatOutOfRange,
                                    "stat_points_overflow",
                                    format!(
                                        "Reducing {target_name} would exceed the 10-bit unspent stat point limit (1023; got {next_unspent_i32})."
                                    ),
                                )
                                .with_target("stat_points")
                                .with_recovery(SuggestedRecovery::SuggestAdjustValue));
                            }
                            legit_next_unspent = Some(next_unspent_i32.max(0) as u32);
                        }
                        _ => {}
                    }
                }
                let current_exp = self.experience;
                self.apply_character_edit(|edits| {
                    match field {
                        CharacterField::Level => {
                            let lvl = u8::try_from(value).map_err(|_| {
                                format!(
                                    "Character level {value} must be an integer between 1 and 99."
                                )
                            })?;
                            let vo = LevelValue::new(lvl).map_err(|e| e.to_string())?;
                            edits.level = Some(NumericOp::Set(vo));
                            let (min_xp, max_xp) = char_xp_range_for_level(lvl);
                            if current_exp < min_xp || current_exp > max_xp {
                                edits.experience = Some(NumericOp::Set(min_xp));
                            }
                        }
                        CharacterField::Strength
                        | CharacterField::Dexterity
                        | CharacterField::Vitality
                        | CharacterField::Energy
                        | CharacterField::StatPoints => {
                            let pts = u32::try_from(value).map_err(|_| {
                                format!("Stat value {value} cannot be negative.")
                            })?;
                            let vo = StatPointValue::new(pts, 1023).map_err(|e| e.to_string())?;
                            let slot = match field {
                                CharacterField::Strength => &mut edits.strength,
                                CharacterField::Dexterity => &mut edits.dexterity,
                                CharacterField::Vitality => &mut edits.vitality,
                                CharacterField::Energy => &mut edits.energy,
                                CharacterField::StatPoints => &mut edits.stat_points,
                                _ => unreachable!(),
                            };
                            *slot = Some(NumericOp::Set(vo));
                            if let Some(next_unspent) = legit_next_unspent {
                                let unspent_vo =
                                    StatPointValue::new(next_unspent, 1023).map_err(|e| e.to_string())?;
                                edits.stat_points = Some(NumericOp::Set(unspent_vo));
                            }
                        }
                        CharacterField::GoldCharacter => {
                            let gold = u32::try_from(value).map_err(|_| {
                                format!("Character inventory gold {value} cannot be negative.")
                            })?;
                            edits.gold_character = Some(NumericOp::Set(gold));
                        }
                        CharacterField::GoldStash => {
                            let gold = u32::try_from(value).map_err(|_| {
                                format!("Private stash gold {value} cannot be negative.")
                            })?;
                            let vo = StashGoldValue::new(gold).map_err(|e| e.to_string())?;
                            edits.gold_stash = Some(NumericOp::Set(vo));
                        }
                    }
                    Ok(())
                })
            }
            UiIntent::SetCharacterExperience { experience } => {
                if !experience.is_finite()
                    || experience.fract() != 0.0
                    || experience < 0.0
                    || experience > f64::from(u32::MAX)
                {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionStatOutOfRange,
                        "invalid_character_experience",
                        format!(
                            "Experience {experience} must be an integer between 0 and {}.",
                            u32::MAX
                        ),
                    )
                    .with_target("experience")
                    .with_recovery(SuggestedRecovery::SuggestAdjustValue));
                }
                let xp = experience.round() as u32;
                let next_level = char_level_for_experience(xp);
                if xp == self.experience && next_level == self.char_level {
                    return Ok(());
                }
                self.apply_character_edit(|edits| {
                    let vo = LevelValue::new(next_level).map_err(|e| e.to_string())?;
                    edits.experience = Some(NumericOp::Set(xp));
                    edits.level = Some(NumericOp::Set(vo));
                    Ok(())
                })
            }
            UiIntent::RestoreOriginalExperience => {
                let orig_xp = self.original_experience;
                let orig_lvl = self.original_level.clamp(1, 99);
                if self.experience == orig_xp && self.char_level == orig_lvl {
                    return Ok(());
                }
                self.apply_character_edit(|edits| {
                    let vo = LevelValue::new(orig_lvl).map_err(|e| e.to_string())?;
                    edits.experience = Some(NumericOp::Set(orig_xp));
                    edits.level = Some(NumericOp::Set(vo));
                    Ok(())
                })
            }
            UiIntent::SetCharacterName { name } => {
                let trimmed = name.trim().to_string();
                if trimmed == self.char_name {
                    return Ok(());
                }
                if !trimmed
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionStatOutOfRange,
                        "invalid_character_mutation",
                        "Character name must use 2 to 15 ASCII alphanumeric, '-' or '_' characters.",
                    )
                    .with_target("char_name")
                    .with_recovery(SuggestedRecovery::SuggestAdjustValue));
                }
                let dto = CharacterWireDto {
                    name: Some(trimmed.clone()),
                    ..Default::default()
                };
                if let Err(err) = dto.validate() {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionStatOutOfRange,
                        "invalid_character_mutation",
                        err.to_string(),
                    )
                    .with_target("char_name")
                    .with_recovery(SuggestedRecovery::SuggestAdjustValue));
                }
                self.apply_character_edit(|edits| {
                    edits.name = Some(trimmed);
                    Ok(())
                })
            }
            UiIntent::SelectItemForMove { item_index } => {
                if self.item_cards.iter().any(|c| c.container == ContainerKind::Cursor) {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionInvalidPlacement,
                        "cursor_item_must_be_placed",
                        "Place the swapped item held on the cursor into a slot or click Undo.",
                    )
                    .with_target("cursor")
                    .with_recovery(SuggestedRecovery::SuggestUndo));
                }
                if let Some(idx) = item_index {
                    let valid_player = usize::try_from(idx)
                        .ok()
                        .is_some_and(|i| i < self.player_items_with_container.len());
                    let valid_shared = decode_shared_stash_item_index(idx).is_some_and(|(p, i)| {
                        self.shared_stash
                            .as_ref()
                            .and_then(|s| s.tab_items(p))
                            .is_some_and(|items| i < items.len())
                    });
                    if !valid_player && !valid_shared {
                        return Err(ActionRejection::new(
                            RejectionCode::RejectionUnknown,
                            "item_not_found",
                            format!("Item index {idx} was not found in the player or shared stash stream."),
                        )
                        .with_target(format!("item_{idx}")));
                    }
                }
                self.selected_move_item_index = item_index;
                Ok(())
            }
            UiIntent::MoveItem {
                item_index,
                target_container,
                x,
                y,
            } => self.apply_move_item(item_index, target_container, x, y),
            UiIntent::Undo => {
                if let Some(draft) = self.active_item_draft.as_mut() {
                    let (prev_item, prev_dirty) = draft.undo_stack.pop().ok_or_else(|| {
                        ActionRejection::new(
                            RejectionCode::RejectionNothingToUndo,
                            "nothing_to_undo",
                            "No draft actions available to undo.",
                        )
                        .with_recovery(SuggestedRecovery::SuggestNone)
                    })?;
                    let cur_item = std::mem::replace(&mut draft.item, prev_item);
                    let cur_dirty = std::mem::replace(&mut draft.dirty, prev_dirty);
                    draft.redo_stack.push((cur_item, cur_dirty));
                    return Ok(());
                }
                let mut snapshot = self.undo_stack.pop().ok_or_else(|| {
                    ActionRejection::new(
                        RejectionCode::RejectionNothingToUndo,
                        "nothing_to_undo",
                        "No actions available to undo.",
                    )
                    .with_recovery(SuggestedRecovery::SuggestNone)
                })?;
                self.swap_snapshot(&mut snapshot);
                self.redo_stack.push(snapshot);
                Ok(())
            }
            UiIntent::Redo => {
                if let Some(draft) = self.active_item_draft.as_mut() {
                    let (next_item, next_dirty) = draft.redo_stack.pop().ok_or_else(|| {
                        ActionRejection::new(
                            RejectionCode::RejectionNothingToRedo,
                            "nothing_to_redo",
                            "No draft actions available to redo.",
                        )
                        .with_recovery(SuggestedRecovery::SuggestNone)
                    })?;
                    let cur_item = std::mem::replace(&mut draft.item, next_item);
                    let cur_dirty = std::mem::replace(&mut draft.dirty, next_dirty);
                    draft.undo_stack.push((cur_item, cur_dirty));
                    return Ok(());
                }
                let mut snapshot = self.redo_stack.pop().ok_or_else(|| {
                    ActionRejection::new(
                        RejectionCode::RejectionNothingToRedo,
                        "nothing_to_redo",
                        "No actions available to redo.",
                    )
                    .with_recovery(SuggestedRecovery::SuggestNone)
                })?;
                self.swap_snapshot(&mut snapshot);
                self.undo_stack.push(snapshot);
                Ok(())
            }
            UiIntent::ClearTempInventory => {
                if !self.has_temp_inventory_items() {
                    return Ok(());
                }
                self.guard_active_forge_draft_not_in_container(
                    ContainerKind::TempInventory,
                    "forge_draft_active_on_clear_temp_inventory",
                    "Apply or discard the active Item Forge draft on the Temp Inventory item before clearing Temp Inventory.",
                )?;
                self.temp_items.clear();
                if self.remove_player_items(|card| card.container == ContainerKind::TempInventory) {
                    self.has_item_edits = true;
                    self.dirty = true;
                }
                self.selected_move_item_index = None;
                Ok(())
            }
            UiIntent::ToggleWeaponSwap => {
                self.active_weapon_set = if self.active_weapon_set == 2 { 1 } else { 2 };
                Ok(())
            }
            UiIntent::DisposeHeldItem => {
                let item_index = self.selected_move_item_index.ok_or_else(|| {
                    ActionRejection::new(
                        RejectionCode::RejectionUnknown,
                        "no_held_item",
                        "Pick up an item before disposing it at the shop.",
                    )
                })?;
                self.dispose_item_by_index(item_index)
            }
            UiIntent::AdjustSkillRank { skill_id, delta } => {
                self.apply_adjust_skill_rank(skill_id, delta)
            }
            UiIntent::ResetSkills => self.apply_reset_skills(),
            UiIntent::SpawnShopItem {
                catalog_id,
                target_container,
            } => self.apply_spawn_shop_item(&catalog_id, target_container),
            UiIntent::RerollShop {
                ilvl_min,
                ilvl_max,
                quality,
            } => self.apply_reroll_shop(ilvl_min, ilvl_max, quality),
            UiIntent::BuyRolledShopItem {
                offer_id,
                target_container,
            } => self.apply_buy_rolled_shop_item(&offer_id, target_container),
            UiIntent::ManufactureItem {
                spec,
                target_container,
            } => self.apply_manufacture_item(&spec, target_container),
            UiIntent::SetItemIdentified {
                item_index,
                is_identified,
                lossy,
            } => self.apply_set_item_identified(item_index, is_identified, lossy),
            UiIntent::SetItemSockets {
                item_index,
                sockets,
            } => self.apply_set_item_sockets(item_index, sockets),
            UiIntent::InsertSocketedRune {
                item_index,
                rune_code,
            } => self.apply_insert_socketed_rune(item_index, &rune_code),
            UiIntent::ClearSocketedItems { item_index } => {
                self.apply_clear_socketed_items(item_index)
            }
            UiIntent::SetItemSingleSkillBonus {
                item_index,
                skill_id,
                bonus,
            } => self.apply_set_item_single_skill_bonus(item_index, skill_id, bonus),
            UiIntent::SetItemSkillCharges {
                item_index,
                skill_id,
                level,
                current,
            } => self.apply_set_item_skill_charges(item_index, skill_id, level, current),
            UiIntent::SetItemAffixSlot {
                item_index,
                slot_index,
                affix_id,
                apply_effects,
            } => self.apply_set_item_affix_slot(item_index, slot_index, affix_id, apply_effects),
            UiIntent::SetItemRareName {
                item_index,
                rare_name_1,
                rare_name_2,
            } => self.apply_set_item_rare_name(item_index, rare_name_1, rare_name_2),
            UiIntent::SetItemQuality {
                item_index,
                quality,
                allow_free_quality,
            } => self.apply_set_item_quality(item_index, quality, allow_free_quality),
            UiIntent::ConvertItemQuality {
                item_index,
                quality,
                preserve_options,
                allow_free_quality,
            } => self.apply_convert_item_quality(
                item_index,
                quality,
                preserve_options,
                allow_free_quality,
            ),
            UiIntent::ConvertItemToUnique {
                item_index,
                unique_id,
                allow_any_base,
            } => self.apply_convert_item_to_unique(item_index, unique_id, allow_any_base),
            UiIntent::RestoreUniqueEffect {
                item_index,
                stat_id,
                param,
            } => self.apply_restore_unique_effect(item_index, stat_id, param),
            UiIntent::MutateItemBase {
                item_index,
                defense,
                current_durability,
                max_durability,
                quantity,
                is_ethereal,
            } => self.apply_mutate_item_base(
                item_index,
                defense,
                current_durability,
                max_durability,
                quantity,
                is_ethereal,
            ),
            UiIntent::MutateItemProperty {
                item_index,
                stat_id,
                delta,
            } => self.apply_mutate_item_property(item_index, stat_id, None, delta),
            UiIntent::AddItemProperty {
                item_index,
                stat_id,
                value,
                param,
            } => self.apply_add_item_property(item_index, stat_id, value, param),
            UiIntent::RemoveItemProperty {
                item_index,
                stat_id,
            } => self.apply_remove_item_property(item_index, stat_id, None),
            UiIntent::SetItemPropertyParam {
                item_index,
                stat_id,
                param,
            } => self.apply_set_item_property_param(item_index, stat_id, None, param),
            UiIntent::EditItemProperty { item_index, stat_id, param, edit } => {
                self.apply_edit_item_property(item_index, stat_id, param, edit)
            }
            UiIntent::OpenItemForgeDraft { item_index } => {
                self.apply_open_item_forge_draft(item_index)
            }
            UiIntent::ApplyItemForgeDraft => self.apply_apply_item_forge_draft(),
            UiIntent::DiscardItemForgeDraft => self.apply_discard_item_forge_draft(),
            UiIntent::QuickMoveItem {
                item_index,
                target_container,
            } => self.apply_quick_move_item(item_index, target_container),
            UiIntent::DuplicateItem { item_index } => self.apply_duplicate_item(item_index),
            UiIntent::DeleteItem { item_index } => self.dispose_item_by_index(item_index),
            UiIntent::SocketHeldItemInto {
                source_item_index,
                target_item_index,
                apply_runeword,
                runeword_version,
            } => self.apply_socket_held_item_into(
                source_item_index,
                target_item_index,
                apply_runeword,
                runeword_version.as_deref(),
            ),
            UiIntent::ApplyRunewordToItem {
                item_index,
                runeword_id,
                free_mode,
                runeword_version,
            } => self.apply_runeword_to_item(
                item_index,
                runeword_id,
                free_mode,
                runeword_version.as_deref(),
            ),
            UiIntent::DetachRunewordFromItem { item_index } => {
                self.apply_detach_runeword_from_item(item_index)
            }
            UiIntent::SetSharedStashGold { page_index, gold } => {
                self.apply_set_shared_stash_gold(page_index, gold)
            }
            UiIntent::SetSharedAdvancedQuantity { code, quantity } => {
                self.apply_set_shared_advanced_quantity(&code, quantity)
            }
            UiIntent::MoveSharedStashItem {
                from_page,
                item_index,
                to_page,
                dest_x,
                dest_y,
            } => self.apply_move_shared_stash_item(from_page, item_index, to_page, dest_x, dest_y),
            UiIntent::UnloadSharedStash => {
                self.shared_stash = None;
                self.shared_stash_label = None;
                self.shared_stash_path = None;
                self.shared_stash_dirty = false;
                Ok(())
            }
        }
    }

    fn apply_set_shared_stash_gold(&mut self, page_index: i32, gold: i32) -> Result<(), ActionRejection> {
        let idx = usize::try_from(page_index).map_err(|_| {
            ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "invalid_shared_page",
                format!("Invalid shared stash page index {page_index}."),
            )
        })?;
        let clamped_gold = u32::try_from(gold.clamp(0, 12_500_000)).unwrap_or(0);
        let stash = self.shared_stash.as_mut().ok_or_else(|| {
            ActionRejection::new(
                RejectionCode::RejectionUnknown,
                "no_shared_stash",
                "No shared stash is currently loaded.",
            )
        })?;
        stash.set_tab_gold(idx, clamped_gold).map_err(|msg| {
            ActionRejection::new(RejectionCode::RejectionInvalidPlacement, "shared_gold_failed", msg)
        })?;
        self.shared_stash_dirty = true;
        Ok(())
    }

    fn apply_set_shared_advanced_quantity(
        &mut self,
        code: &str,
        quantity: i32,
    ) -> Result<(), ActionRejection> {
        if !(0..=99).contains(&quantity) {
            return Err(ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "advanced_qty_out_of_range",
                format!("Stack quantity {quantity} must be between 0 and 99."),
            ));
        }
        let stash = self.shared_stash.as_mut().ok_or_else(|| {
            ActionRejection::new(
                RejectionCode::RejectionUnknown,
                "no_shared_stash",
                "No shared stash is currently loaded.",
            )
        })?;
        stash
            .set_advanced_stack_quantity(code, quantity as u8)
            .map_err(|msg| {
                ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "advanced_qty_failed",
                    msg,
                )
            })?;
        self.shared_stash_dirty = true;
        Ok(())
    }

    fn apply_move_shared_stash_item(
        &mut self,
        from_page: i32,
        item_index: i32,
        to_page: i32,
        dest_x: i32,
        dest_y: i32,
    ) -> Result<(), ActionRejection> {
        let (Ok(fp), Ok(idx), Ok(tp), Ok(dx), Ok(dy)) = (
            usize::try_from(from_page),
            usize::try_from(item_index),
            usize::try_from(to_page),
            u8::try_from(dest_x),
            u8::try_from(dest_y),
        ) else {
            return Err(ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "invalid_shared_move_coords",
                "Shared stash move coordinates must be non-negative.",
            ));
        };
        let stash = self.shared_stash.as_mut().ok_or_else(|| {
            ActionRejection::new(
                RejectionCode::RejectionUnknown,
                "no_shared_stash",
                "No shared stash is currently loaded.",
            )
        })?;
        stash
            .move_item_between_tabs(fp, idx, tp, Some((dx, dy)))
            .map_err(|msg| {
                ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "shared_move_failed",
                    msg,
                )
            })?;
        self.shared_stash_dirty = true;
        Ok(())
    }
}

enum SocketEdit {
    SetCount(i32),
    Insert,
    Clear,
    ApplyRuneword,
    DetachRuneword,
}

impl SocketEdit {
    fn commit(
        self,
        item: &mut Item,
        mut candidate: Item,
        is_v3_session: bool,
        item_index: i32,
    ) -> Result<(), ActionRejection> {
        EditorSession::sync_and_validate_forge_candidate(&mut candidate, is_v3_session)
            .map_err(|e| {
                let (code, message) = match self {
                    Self::SetCount(sockets) => (
                        "v3_socket_serialize_rejected",
                        format!("Socket count {sockets} rejected by V3 serializer: {e}"),
                    ),
                    Self::Insert => (
                        "v3_socket_insert_rejected",
                        format!("Socket insertion rejected by V3 serializer: {e}"),
                    ),
                    Self::Clear => (
                        "v3_socket_clear_rejected",
                        format!("Clearing sockets rejected by V3 serializer: {e}"),
                    ),
                    Self::ApplyRuneword => (
                        "v3_runeword_apply_rejected",
                        format!("Runeword application rejected by V3 serializer: {e}"),
                    ),
                    Self::DetachRuneword => (
                        "v3_runeword_detach_rejected",
                        format!("Runeword detachment rejected by V3 serializer: {e}"),
                    ),
                };
                ActionRejection::new(RejectionCode::RejectionOpaqueBitstreamViolation, code, message)
                    .with_target(format!("item_{item_index}"))
            })?;
        *item = candidate;
        Ok(())
    }
}

#[derive(Debug, Default, Clone)]
struct SkillBonusAggregate {
    all_skills: i32,
    tab_skills: [i32; 3],
    elem_skills: BTreeMap<&'static str, i32>,
    elem_dmg_pct: BTreeMap<&'static str, i32>,
    single_skills: BTreeMap<u32, i32>,
}

impl EditorSession {

    fn dispose_item_by_index(&mut self, item_index: i32) -> Result<(), ActionRejection> {
        if self
            .active_item_draft
            .as_ref()
            .is_some_and(|d| d.item_index == item_index)
        {
            return Err(ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "forge_draft_active_on_delete_item",
                "Apply or discard the active Item Forge draft on this item before deleting it.",
            )
            .with_target(format!("item_{item_index}"))
            .with_recovery(SuggestedRecovery::SuggestUndo));
        }
        if let Some((src_page, src_idx)) = decode_shared_stash_item_index(item_index) {
            let stash = self.shared_stash.as_mut().ok_or_else(|| {
                ActionRejection::new(
                    RejectionCode::RejectionUnknown,
                    "no_shared_stash",
                    "No shared stash is currently loaded.",
                )
            })?;
            let exists = stash
                .tab_items(src_page)
                .and_then(|items| items.get(src_idx))
                .is_some();
            if !exists {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionUnknown,
                    "item_not_found",
                    format!("Shared stash item index {item_index} was not found."),
                )
                .with_target(format!("item_{item_index}")));
            }
            stash.remove_item(src_page, src_idx).map_err(|msg| {
                ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "shared_remove_failed",
                    msg,
                )
            })?;
            if self.selected_move_item_index == Some(item_index) {
                self.selected_move_item_index = None;
            }
            self.shared_stash_dirty = true;
            return Ok(());
        }
        let idx = self.validate_player_item_idx(item_index)?;
        if self.item_dialect == "d2r-v3" && self.is_worn_belt(idx) {
            self.validate_belt_rows_within_capacity(i32::from(DEFAULT_BELT_ROWS))?;
        }
        self.remove_player_items(|card| card.index == item_index);
        self.selected_move_item_index = None;
        self.has_item_edits = true;
        self.dirty = true;
        Ok(())
    }

    fn remove_player_items(&mut self, should_remove: impl Fn(&ItemCardView) -> bool) -> bool {
        let mut next_index = 0;
        let new_indices: Vec<_> = self.item_cards.iter().map(|card| {
            if should_remove(card) {
                None
            } else {
                let index = next_index;
                next_index += 1;
                Some(index)
            }
        }).collect();
        if next_index == self.item_cards.len() {
            return false;
        }

        // Change all position-indexed state with the same old-to-new mapping.
        debug_assert_eq!(self.player_items_with_container.len(), self.item_cards.len());
        let mut indices = new_indices.iter().copied();
        self.player_items_with_container.retain(|_| indices.next().flatten().is_some());
        let mut indices = new_indices.iter().copied();
        self.item_cards.retain_mut(|card| {
            let Some(index) = indices.next().flatten() else {
                return false;
            };
            card.index = index as i32;
            true
        });

        self.free_affix_range_stats = std::mem::take(&mut self.free_affix_range_stats)
            .into_iter()
            .filter_map(|(old, free)| new_indices.get(old).copied().flatten().map(|new| (new, free)))
            .collect();
        let remap = |old| {
            let index = usize::try_from(old).ok()?;
            new_indices.get(index).copied().flatten().map(|new| new as i32)
        };
        self.selected_move_item_index = self.selected_move_item_index.and_then(remap);
        if let Some(draft) = self.active_item_draft.as_mut() {
            if let Some(index) = remap(draft.item_index) {
                draft.item_index = index;
            } else {
                self.active_item_draft = None;
            }
        }
        true
    }

    fn validate_player_item_idx(&self, item_index: i32) -> Result<usize, ActionRejection> {
        usize::try_from(item_index)
            .ok()
            .filter(|&i| i < self.player_items_with_container.len())
            .ok_or_else(|| {
                ActionRejection::new(
                    RejectionCode::RejectionUnknown,
                    "item_not_found",
                    format!("Item index {item_index} was not found in the player stream."),
                )
                .with_target(format!("item_{item_index}"))
            })
    }

    fn effective_container_kind(&self, idx: usize, container: ItemContainer) -> ContainerKind {
        match self.item_cards.get(idx).map(|c| c.container) {
            Some(
                existing @ (ContainerKind::TempInventory
                | ContainerKind::Cursor
                | ContainerKind::MercReplaced),
            ) => existing,
            _ => ContainerKind::from_item_container(container),
        }
    }

    fn equipped_set_members(&self, replacement: Option<(usize, &Item)>) -> Vec<u16> {
        equipped_set_member_ids(
            self.player_items_with_container
                .iter()
                .enumerate()
                .filter(|(index, (item, _))| {
                    self.item_cards.get(*index).is_some_and(|card| {
                        card.container == ContainerKind::Equipment
                            && if self.item_dialect == "d2r-v3" {
                                match item.location {
                                    4 | 5 => self.active_weapon_set == 1,
                                    11 | 12 => self.active_weapon_set == 2,
                                    _ => true,
                                }
                            } else {
                                match card.slot_label.as_deref() {
                                    Some("Weapon1") | Some("Weapon2") => {
                                        self.active_weapon_set == 1
                                    }
                                    Some("Weapon1Swap") | Some("Weapon2Swap") => {
                                        self.active_weapon_set == 2
                                    }
                                    _ => true,
                                }
                            }
                    })
                })
                .map(|(index, (item, _))| {
                    replacement
                        .filter(|(target, _)| *target == index)
                        .map_or(item, |(_, item)| item)
                }),
        )
    }

    fn rebuild_player_item_card_at(&mut self, idx: usize) {
        let set_members = self.equipped_set_members(None);
        let (item, container) = &self.player_items_with_container[idx];
        let container_kind = self.effective_container_kind(idx, *container);
        let new_card = build_item_card(
            idx as i32,
            item,
            self.char_level,
            if container_kind == ContainerKind::Equipment {
                &set_members
            } else {
                &[]
            },
            container_kind,
            self.item_cards.get(idx).and_then(|c| c.slot_label.clone()),
            self.item_cards.get(idx).map_or(0, |c| c.x),
            self.item_cards.get(idx).map_or(0, |c| c.y),
        );
        self.item_cards[idx] = new_card;
    }

    fn validate_forge_stack_quantity(item: &Item, quantity: u32) -> Result<(), ActionRejection> {
        crate::domain::contracts::ItemBoundaryValidator::validate_stack_quantity(item, quantity)
            .map_err(|violation| {
                let code = if violation.code == "invalid_range" {
                    "quantity_out_of_range".into()
                } else {
                    violation.code.into_owned()
                };
                ActionRejection::new(RejectionCode::RejectionStatOutOfRange, code, violation.message)
                    .with_target("item_quantity")
                    .with_recovery(SuggestedRecovery::SuggestAdjustValue)
            })
    }

    fn apply_forge_item_edit<F>(item: &mut Item, edit: F) -> Result<(), ActionRejection>
    where
        F: FnOnce(&mut Item) -> Result<(), ActionRejection>,
    {
        if item.quantity.is_none() || !crate::engine::quantity::uses_v3_stack_quantity(item) {
            return edit(item);
        }

        let mut candidate = item.clone();
        edit(&mut candidate)?;
        let is_stack_bonus = |property: &&crate::domain::stats::ItemProperty| {
            property.stat_id == crate::engine::quantity::EXTRA_STACK_STAT_ID
        };
        if candidate.header.is_identified == item.header.is_identified
            && item
                .properties
                .iter()
                .filter(is_stack_bonus)
                .ne(candidate.properties.iter().filter(is_stack_bonus))
            && let Some(quantity) = candidate.quantity
        {
            Self::validate_forge_stack_quantity(&candidate, quantity)?;
        }
        *item = candidate;
        Ok(())
    }

    fn has_temp_inventory_items(&self) -> bool {
        !self.temp_items.is_empty()
            || self
                .item_cards
                .iter()
                .any(|c| c.container == ContainerKind::TempInventory)
    }

    fn guard_forge_item_container(&self, idx: usize, item_index: i32) -> Result<(), ActionRejection> {
        let container =
            self.effective_container_kind(idx, self.player_items_with_container[idx].1);
        if matches!(container, ContainerKind::Cursor | ContainerKind::MercReplaced) {
            return Err(ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "invalid_forge_item_container",
                "Items staged in Cursor or Replaced Mercenary Staging cannot be edited in Item Forge.",
            )
            .with_target(format!("item_{item_index}"))
            .with_recovery(SuggestedRecovery::SuggestUndo));
        }
        Ok(())
    }

    fn resolve_forge_item_target(
        &self,
        item_index: i32,
    ) -> Result<ForgeItemTarget, ActionRejection> {
        if let Some((page_idx, item_idx)) = decode_shared_stash_item_index(item_index) {
            let exists = self
                .shared_stash
                .as_ref()
                .and_then(|s| s.tab_items(page_idx))
                .and_then(|items| items.get(item_idx))
                .is_some();
            if !exists {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionUnknown,
                    "item_not_found",
                    format!("Shared stash item index {item_index} was not found."),
                )
                .with_target(format!("item_{item_index}")));
            }
            return Ok(ForgeItemTarget::SharedStash { page_idx, item_idx });
        }
        let idx = self.validate_player_item_idx(item_index)?;
        self.guard_forge_item_container(idx, item_index)?;
        Ok(ForgeItemTarget::Character(idx))
    }

    fn mutate_forge_item<F>(&mut self, item_index: i32, f: F) -> Result<(), ActionRejection>
    where
        F: FnOnce(&mut Item) -> Result<(), ActionRejection>,
    {
        let target = self.resolve_forge_item_target(item_index)?;
        if let Some(draft) = self
            .active_item_draft
            .as_mut()
            .filter(|d| d.item_index == item_index)
        {
            let prev_snapshot = (draft.item.clone(), draft.dirty);
            Self::apply_forge_item_edit(&mut draft.item, f)?;
            draft.item.bits.clear();
            if let Some(aux) = draft.item.body.d2r_v3_auxiliary.as_mut() {
                aux.alignment_padding = None;
            }
            draft.undo_stack.push(prev_snapshot);
            draft.redo_stack.clear();
            draft.dirty = true;
            return Ok(());
        }
        match target {
            ForgeItemTarget::Character(idx) => {
                let item = &mut self.player_items_with_container[idx].0;
                Self::apply_forge_item_edit(item, f)?;
                item.bits.clear();
                if let Some(aux) = item.body.d2r_v3_auxiliary.as_mut() {
                    aux.alignment_padding = None;
                }
                self.rebuild_player_item_card_at(idx);
                self.has_item_edits = true;
                self.dirty = true;
                Ok(())
            }
            ForgeItemTarget::SharedStash { page_idx, item_idx } => {
                let item = self
                    .shared_stash
                    .as_mut()
                    .and_then(|s| shared_stash_item_mut(s, page_idx, item_idx))
                    .ok_or_else(|| {
                        ActionRejection::new(
                            RejectionCode::RejectionUnknown,
                            "item_not_found",
                            format!("Shared stash item index {item_index} was not found."),
                        )
                        .with_target(format!("item_{item_index}"))
                    })?;
                Self::apply_forge_item_edit(item, f)?;
                item.bits.clear();
                if let Some(aux) = item.body.d2r_v3_auxiliary.as_mut() {
                    aux.alignment_padding = None;
                }
                self.shared_stash_dirty = true;
                Ok(())
            }
        }
    }

    fn guard_identified_v3_property_edit(
        item: &Item,
        item_index: i32,
    ) -> Result<(), ActionRejection> {
        ensure_item_editable(item, item_index, false)?;
        let is_v3 = item
            .body
            .d2r_v3_auxiliary
            .as_ref()
            .is_some_and(|a| a.save_version == 0x69 || a.concealed_stats.is_some());
        if is_v3 && !item.header.is_identified {
            return Err(ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "unidentified_v3_item_immutable",
                "Unidentified D2R v3 items cannot have their stats, sockets, or properties edited before identification.",
            )
            .with_target(format!("item_{item_index}"))
            .with_recovery(SuggestedRecovery::SuggestUndo));
        }
        Ok(())
    }

    fn guard_unambiguous_v3_property(
        item: &Item,
        item_index: i32,
        stat_id: u32,
    ) -> Result<(), ActionRejection> {
        if !crate::engine::is_explicit_v105(item)
            || !crate::domain::stats::stat_cost(stat_id).is_some_and(|stat| stat.save_param_bits > 0)
        {
            return Ok(());
        }

        let mut primary = item.properties.iter().filter(|p| p.stat_id == stat_id);
        let mut mirror = item.stats.properties.iter().filter(|p| p.stat_id == stat_id);
        let conflicting_params = primary
            .next()
            .zip(mirror.next())
            .is_some_and(|(left, right)| left.param != right.param);
        if conflicting_params || primary.next().is_some() || mirror.next().is_some() {
            return Err(ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "ambiguous_item_property",
                format!("Stat ID {stat_id} does not select a unique property on item index {item_index}."),
            )
            .with_target(format!("stat_{stat_id}")));
        }
        Ok(())
    }

    fn apply_set_item_identified(
        &mut self,
        item_index: i32,
        is_identified: bool,
        lossy: bool,
    ) -> Result<(), ActionRejection> {
        if self.is_noop_set_item_identified(item_index, is_identified, lossy) {
            return Ok(());
        }
        let target = self.resolve_forge_item_target(item_index)?;
        let container_kind = match target {
            ForgeItemTarget::Character(idx) => self.item_cards[idx].container,
            ForgeItemTarget::SharedStash { page_idx, .. } => {
                container_kind_for_shared_page(page_idx).unwrap_or(ContainerKind::Stash)
            }
        };
        let is_v3_session = self.item_dialect == "d2r-v3";
        let is_alpha = self.item_dialect == "alpha";

        self.mutate_forge_item(item_index, |item| {
            ensure_item_editable(item, item_index, false)?;
            let is_v3_item = item
                .body
                .d2r_v3_auxiliary
                .as_ref()
                .is_some_and(|a| a.save_version == 0x69);
            if is_v3_item
                && (item.header.mode != 0
                    || !matches!(
                        container_kind,
                        ContainerKind::Inventory
                            | ContainerKind::Stash
                            | ContainerKind::SharedStash1
                            | ContainerKind::SharedStash2
                            | ContainerKind::SharedStash3
                            | ContainerKind::SharedStash4
                            | ContainerKind::SharedStash5
                            | ContainerKind::Cube
                            | ContainerKind::TempInventory
                    ))
            {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "identification_requires_stored_item",
                    "V3 identification state can only be toggled on stored items (Inventory, Stash, Cube, or Temp Inventory).",
                )
                .with_target(format!("item_{item_index}"))
                .with_recovery(SuggestedRecovery::SuggestUndo));
            }
            let mut candidate = item.clone();
            if !is_identified && lossy {
                let effective_quality = candidate.quality.or(candidate.header.quality);
                let is_domain_identifiable_quality = matches!(
                    effective_quality,
                    Some(
                        crate::domain::item::ItemQuality::Magic
                            | crate::domain::item::ItemQuality::Set
                            | crate::domain::item::ItemQuality::Rare
                            | crate::domain::item::ItemQuality::Unique
                            | crate::domain::item::ItemQuality::Crafted
                    )
                );
                if candidate.is_runeword
                    || candidate.header.is_runeword
                    || !is_domain_identifiable_quality
                {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionInvalidPlacement,
                        "lossy_unidentified_requires_magic_or_higher",
                        "Normal, Low, Superior, and Runeword items cannot be unidentified under game domain rules. Use Lossless mode instead.",
                    )
                    .with_target(format!("item_{item_index}")));
                }
                if !candidate.socketed_items.is_empty() {
                    let mut editor = candidate.edit();
                    let _removed = editor.remove_socketed_items();
                    editor.commit();
                }
                if candidate.header.is_personalized || candidate.is_personalized {
                    candidate.is_personalized = false;
                    candidate.header.is_personalized = false;
                    candidate.header.flags &= !(1 << 24);
                    candidate.personalized_player_name = None;
                }
            }
            if let Some(aux) = candidate.body.d2r_v3_auxiliary.as_mut() {
                aux.alignment_padding = None;
            }
            candidate.edit().set_identified(is_identified).commit();
            sync_item_legacy_mirrors(&mut candidate);
            let huffman = HuffmanTree::new();
            if is_v3_session && is_v3_item {
                candidate.to_bits_d2r_v3(&huffman).map_err(|e| {
                    ActionRejection::new(
                        RejectionCode::RejectionOpaqueBitstreamViolation,
                        "v3_identification_serialize_rejected",
                        format!("Identification state rejected by V3 serializer: {e}"),
                    )
                    .with_target(format!("item_{item_index}"))
                })?;
            } else {
                candidate.to_bytes(0, &huffman, is_alpha).map_err(|e| {
                    ActionRejection::new(
                        RejectionCode::RejectionOpaqueBitstreamViolation,
                        "identification_serialize_rejected",
                        format!("Identification state rejected by serializer: {e}"),
                    )
                    .with_target(format!("item_{item_index}"))
                })?;
            }
            *item = candidate;
            Ok(())
        })
    }

    fn forge_edit_candidate(item: &Item) -> Item {
        let mut candidate = item.clone();
        if let Some(aux) = candidate.body.d2r_v3_auxiliary.as_mut() {
            aux.alignment_padding = None;
        }
        candidate
    }

    fn sync_and_validate_forge_candidate(
        candidate: &mut Item,
        is_v3_session: bool,
    ) -> std::io::Result<()> {
        sync_item_legacy_mirrors(candidate);
        if is_v3_session {
            let huffman = HuffmanTree::new();
            candidate.to_bits_d2r_v3(&huffman)?;
        }
        Ok(())
    }

    fn apply_set_item_sockets(
        &mut self,
        item_index: i32,
        sockets: i32,
    ) -> Result<(), ActionRejection> {
        if self.is_noop_set_item_sockets(item_index, sockets) {
            return Ok(());
        }
        let is_v3_session = self.item_dialect == "d2r-v3";
        self.mutate_forge_item(item_index, |item| {
            if item.header.is_compact {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "compact_item_immutable",
                    "Compact items do not support sockets.",
                )
                .with_target(format!("item_{item_index}")));
            }
            Self::guard_identified_v3_property_edit(item, item_index)?;
            if item.header.is_runeword {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "runeword_sockets_immutable",
                    "Runeword socket count cannot be changed directly.",
                )
                .with_target(format!("item_{item_index}")));
            }
            let max_sockets = compute_item_max_sockets(item);
            if max_sockets == 0 {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "item_not_socketable",
                    format!("Item '{}' cannot carry sockets.", item.code.trim()),
                )
                .with_target(format!("item_{item_index}")));
            }
            if sockets < 0 || sockets > max_sockets {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionStatOutOfRange,
                    "sockets_out_of_range",
                    format!("Socket count {sockets} must stay within 0..={max_sockets}."),
                )
                .with_target(format!("item_{item_index}"))
                .with_recovery(SuggestedRecovery::SuggestAdjustValue));
            }
            let filled = item.socketed_items.len() as i32;
            if sockets < filled {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "sockets_below_filled_count",
                    format!("Cannot reduce sockets to {sockets} while {filled} socketed items are inserted; clear sockets first."),
                )
                .with_target(format!("item_{item_index}"))
                .with_recovery(SuggestedRecovery::SuggestClearSlot));
            }
            let mut candidate = Self::forge_edit_candidate(item);
            candidate.edit().set_sockets(sockets as u8).commit();
            SocketEdit::SetCount(sockets).commit(item, candidate, is_v3_session, item_index)
        })
    }

    fn apply_insert_socketed_rune(
        &mut self,
        item_index: i32,
        rune_code: &str,
    ) -> Result<(), ActionRejection> {
        let is_v3_session = self.item_dialect == "d2r-v3";
        let rune_trimmed = rune_code.trim().to_string();
        self.mutate_forge_item(item_index, |item| {
            if item.header.is_compact {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "compact_item_immutable",
                    "Compact items cannot accept socketed runes.",
                )
                .with_target(format!("item_{item_index}")));
            }
            Self::guard_identified_v3_property_edit(item, item_index)?;
            if item.header.is_runeword {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "runeword_sockets_immutable",
                    "Cannot insert socketed runes into a completed runeword.",
                )
                .with_target(format!("item_{item_index}")));
            }
            let total = item.sockets.unwrap_or(0) as usize;
            let filled = item.socketed_items.len();
            if total == 0 || filled >= total {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "no_empty_socket",
                    format!("No empty socket available ({filled} / {total})."),
                )
                .with_target(format!("item_{item_index}"))
                .with_recovery(SuggestedRecovery::SuggestClearSlot));
            }
            let rune = manufacture::v3_rune_socket_child(
                &rune_trimmed,
                filled as u8,
                item.header.version,
            )?;
            let mut candidate = Self::forge_edit_candidate(item);
            candidate.edit().add_socketed_item(rune).commit();
            SocketEdit::Insert.commit(item, candidate, is_v3_session, item_index)
        })
    }

    fn validate_runeword_version(version: Option<&str>) -> Result<(), ActionRejection> {
        if let Some(ver) = version {
            if ver.trim() != "d2r-v105" {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "invalid_runeword_version",
                    format!("Unsupported runeword version '{ver}'; expected 'd2r-v105'."),
                )
                .with_target("runeword_version"));
            }
        }
        Ok(())
    }

    fn apply_socket_held_item_into(
        &mut self,
        source_item_index: i32,
        target_item_index: i32,
        apply_runeword: bool,
        runeword_version: Option<&str>,
    ) -> Result<(), ActionRejection> {
        if source_item_index == target_item_index {
            return Err(ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "cannot_socket_into_self",
                "Cannot socket an item into itself.",
            )
            .with_target(format!("item_{target_item_index}")));
        }
        if apply_runeword {
            Self::validate_runeword_version(runeword_version)?;
        }
        let is_v3_session = self.item_dialect == "d2r-v3";
        let src_idx = self.validate_player_item_idx(source_item_index)?;
        let tgt_idx = self.validate_player_item_idx(target_item_index)?;

        if let Some(draft) = self.active_item_draft.as_ref()
            && (draft.item_index == source_item_index || draft.item_index == target_item_index)
        {
            return Err(ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "forge_draft_active_on_socket_item",
                "Save or discard the active Item Forge draft before socketing this item.",
            )
            .with_target(format!("item_{target_item_index}"))
            .with_recovery(SuggestedRecovery::SuggestUndo));
        }

        let source_container =
            self.effective_container_kind(src_idx, self.player_items_with_container[src_idx].1);
        if source_container == ContainerKind::MercReplaced {
            return Err(ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "invalid_socket_source_container",
                "Items staged in Replaced Mercenary Staging cannot be socketed directly.",
            )
            .with_target(format!("item_{source_item_index}")));
        }
        let target_container =
            self.effective_container_kind(tgt_idx, self.player_items_with_container[tgt_idx].1);
        if matches!(
            target_container,
            ContainerKind::Cursor | ContainerKind::MercReplaced | ContainerKind::Belt
        ) {
            return Err(ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "invalid_socket_target_container",
                "Target items in Cursor, Belt, or Replaced Mercenary Staging cannot accept sockets directly.",
            )
            .with_target(format!("item_{target_item_index}")));
        }

        let source_item = self.player_items_with_container[src_idx].0.clone();
        let target_item = self.player_items_with_container[tgt_idx].0.clone();

        if !manufacture::is_socketable_insert_item(&source_item) {
            return Err(ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "not_socketable_insert",
                format!(
                    "Item '{}' is not a rune, gem, or jewel.",
                    source_item.code.trim()
                ),
            )
            .with_target(format!("item_{source_item_index}")));
        }
        if !source_item.header.is_compact && !source_item.header.is_identified {
            return Err(ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "unidentified_socketable_insert",
                "Unidentified jewels cannot be socketed before identification.",
            )
            .with_target(format!("item_{source_item_index}")));
        }
        if target_item.header.is_compact {
            return Err(ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "compact_item_immutable",
                "Compact items cannot accept socketed items.",
            )
            .with_target(format!("item_{target_item_index}")));
        }
        Self::guard_identified_v3_property_edit(&target_item, target_item_index)?;
        if target_item.header.is_runeword {
            return Err(ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "runeword_sockets_immutable",
                "Cannot insert socketed items into a completed runeword.",
            )
            .with_target(format!("item_{target_item_index}")));
        }
        let total = target_item.sockets.unwrap_or(0) as usize;
        let filled = target_item.socketed_items.len();
        if total == 0 || filled >= total {
            return Err(ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "no_empty_socket",
                format!("No empty socket available ({filled} / {total})."),
            )
            .with_target(format!("item_{target_item_index}"))
            .with_recovery(SuggestedRecovery::SuggestClearSlot));
        }

        let mut child = ItemBuilder::with_item(Self::forge_edit_candidate(&source_item))
            .placement(
                crate::data::affix_creation_policy::V3_RUNE_SOCKET_CHILD_MODE,
                0,
                filled as u8,
                0,
                0,
            )
            .build();
        let child_is_compact = child.header.is_compact;
        if let Some(aux) = child.body.d2r_v3_auxiliary.as_mut() {
            aux.stored_in = Some(0);
            aux.alignment_padding = None;
            aux.advanced_stash_quantity = if child_is_compact { Some(0) } else { None };
        }
        child.bits.clear();

        let mut candidate = Self::forge_edit_candidate(&target_item);
        candidate.edit().add_socketed_item(child).commit();
        if apply_runeword {
            if let Some((rw_id, _, _)) = manufacture::match_runeword_recipe_for_item(&candidate) {
                manufacture::apply_runeword_effects_to_existing_host(&mut candidate, rw_id)?;
            }
        }
        SocketEdit::Insert.commit(
            &mut self.player_items_with_container[tgt_idx].0,
            candidate,
            is_v3_session,
            target_item_index,
        )?;
        self.rebuild_player_item_card_at(tgt_idx);
        self.remove_player_items(|card| card.index == source_item_index);
        self.has_item_edits = true;
        self.dirty = true;
        Ok(())
    }

    fn apply_runeword_to_item(
        &mut self,
        item_index: i32,
        runeword_id: i32,
        free_mode: bool,
        runeword_version: Option<&str>,
    ) -> Result<(), ActionRejection> {
        Self::validate_runeword_version(runeword_version)?;
        let rw_id = u32::try_from(runeword_id).map_err(|_| {
            ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "unknown_runeword_template",
                format!("Runeword ID {runeword_id} is invalid."),
            )
            .with_target(format!("item_{item_index}"))
        })?;
        let is_v3_session = self.item_dialect == "d2r-v3";
        self.mutate_forge_item(item_index, |item| {
            if item.header.is_compact {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "compact_item_immutable",
                    "Compact items cannot carry runewords.",
                )
                .with_target(format!("item_{item_index}")));
            }
            Self::guard_identified_v3_property_edit(item, item_index)?;
            if !free_mode {
                if item.header.is_runeword {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionInvalidPlacement,
                        "runeword_already_applied_strict",
                        "Strict mode requires detaching the existing runeword before applying another.",
                    )
                    .with_target(format!("item_{item_index}")));
                }
                let matched = manufacture::match_runeword_recipe_for_item(item);
                if matched.as_ref().map(|(id, _, _)| *id) != Some(rw_id) {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionInvalidPlacement,
                        "runeword_recipe_mismatch",
                        "Host item sockets, quality, or base type do not match the requested runeword.",
                    )
                    .with_target(format!("item_{item_index}")));
                }
            } else if item.socketed_items.is_empty() {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "runeword_requires_socketed_item",
                    "Runeword requires at least one socketed child item for V3 save encoding.",
                )
                .with_target(format!("item_{item_index}")));
            }

            let mut candidate = Self::forge_edit_candidate(item);
            manufacture::apply_runeword_effects_to_existing_host(&mut candidate, rw_id)?;
            SocketEdit::ApplyRuneword.commit(item, candidate, is_v3_session, item_index)
        })
    }

    fn apply_detach_runeword_from_item(&mut self, item_index: i32) -> Result<(), ActionRejection> {
        let is_v3_session = self.item_dialect == "d2r-v3";
        self.mutate_forge_item(item_index, |item| {
            if item.header.is_compact {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "compact_item_immutable",
                    "Compact items do not carry runewords.",
                )
                .with_target(format!("item_{item_index}")));
            }
            Self::guard_identified_v3_property_edit(item, item_index)?;
            if !item.header.is_runeword {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "item_not_runeword",
                    "Item does not have an active runeword to detach.",
                )
                .with_target(format!("item_{item_index}")));
            }

            let mut candidate = Self::forge_edit_candidate(item);
            candidate.header.is_runeword = false;
            candidate.header.flags &=
                !crate::data::generated::layout_policy::D2rV3ItemHeaderFlags::RUNEWORD;
            candidate.runeword_id = None;
            candidate.runeword_level = None;
            candidate.runeword_attributes.clear();
            candidate.stats.runeword_attributes.clear();
            candidate.bits.clear();
            SocketEdit::DetachRuneword.commit(item, candidate, is_v3_session, item_index)
        })
    }

    fn apply_clear_socketed_items(&mut self, item_index: i32) -> Result<(), ActionRejection> {
        let is_v3_session = self.item_dialect == "d2r-v3";
        self.mutate_forge_item(item_index, |item| {
            if item.header.is_compact {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "compact_item_immutable",
                    "Compact items do not hold socketed children.",
                )
                .with_target(format!("item_{item_index}")));
            }
            Self::guard_identified_v3_property_edit(item, item_index)?;
            if item.header.is_runeword {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "runeword_sockets_immutable",
                    "Runeword socketed runes cannot be cleared directly.",
                )
                .with_target(format!("item_{item_index}")));
            }
            if item.socketed_items.is_empty() {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "no_socketed_items",
                    "This item has no socketed items to clear.",
                )
                .with_target(format!("item_{item_index}")));
            }
            let mut candidate = Self::forge_edit_candidate(item);
            {
                let mut editor = candidate.edit();
                let _removed = editor.remove_socketed_items();
                editor.commit();
            }
            SocketEdit::Clear.commit(item, candidate, is_v3_session, item_index)
        })
    }

    fn apply_set_item_single_skill_bonus(
        &mut self,
        item_index: i32,
        skill_id: i32,
        bonus: i32,
    ) -> Result<(), ActionRejection> {
        let is_v3_session = self.item_dialect == "d2r-v3";
        let skill = u16::try_from(skill_id).map_err(|_| {
            ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "single_skill_bonus_rejected",
                format!("Skill ID {skill_id} is out of range."),
            )
            .with_target(format!("single_skill_{skill_id}"))
            .with_recovery(SuggestedRecovery::SuggestAdjustValue)
        })?;
        let bonus_u8 = u8::try_from(bonus).map_err(|_| {
            ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "single_skill_bonus_rejected",
                format!("Single-skill bonus {bonus} is out of range."),
            )
            .with_target(format!("single_skill_{skill_id}"))
            .with_recovery(SuggestedRecovery::SuggestAdjustValue)
        })?;
        self.mutate_forge_item(item_index, |item| {
            Self::guard_identified_v3_property_edit(item, item_index)?;
            let mut candidate = Self::forge_edit_candidate(item);
            candidate
                .edit()
                .set_primary_single_skill_bonus(skill, bonus_u8)
                .map_err(|msg| {
                    ActionRejection::new(
                        RejectionCode::RejectionStatOutOfRange,
                        "single_skill_bonus_rejected",
                        msg,
                    )
                    .with_target(format!("single_skill_{skill_id}"))
                    .with_recovery(SuggestedRecovery::SuggestAdjustValue)
                })?
                .commit();
            Self::sync_and_validate_forge_candidate(&mut candidate, is_v3_session).map_err(|e| {
                ActionRejection::new(
                    RejectionCode::RejectionOpaqueBitstreamViolation,
                    "v3_single_skill_serialize_rejected",
                    format!("Single-skill bonus edit rejected by V3 serializer: {e}"),
                )
                .with_target(format!("single_skill_{skill_id}"))
            })?;
            *item = candidate;
            Ok(())
        })
    }

    fn apply_set_item_skill_charges(
        &mut self,
        item_index: i32,
        skill_id: i32,
        level: i32,
        current: i32,
    ) -> Result<(), ActionRejection> {
        let is_v3_session = self.item_dialect == "d2r-v3";
        let skill = u16::try_from(skill_id).map_err(|_| {
            ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "skill_charges_rejected",
                format!("Charged skill ID {skill_id} is out of range."),
            )
            .with_target(format!("skill_charges_{skill_id}"))
            .with_recovery(SuggestedRecovery::SuggestAdjustValue)
        })?;
        let lvl = u8::try_from(level).map_err(|_| {
            ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "skill_charges_rejected",
                format!("Charged skill level {level} is out of range."),
            )
            .with_target(format!("skill_charges_{skill_id}"))
            .with_recovery(SuggestedRecovery::SuggestAdjustValue)
        })?;
        let cur = u8::try_from(current).map_err(|_| {
            ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "skill_charges_rejected",
                format!("Current charges {current} must stay within 0..=255."),
            )
            .with_target(format!("skill_charges_{skill_id}"))
            .with_recovery(SuggestedRecovery::SuggestAdjustValue)
        })?;
        self.mutate_forge_item(item_index, |item| {
            Self::guard_identified_v3_property_edit(item, item_index)?;
            let mut candidate = Self::forge_edit_candidate(item);
            candidate
                .edit()
                .set_primary_skill_charges(skill, lvl, cur)
                .map_err(|msg| {
                    ActionRejection::new(
                        RejectionCode::RejectionStatOutOfRange,
                        "skill_charges_rejected",
                        msg,
                    )
                    .with_target(format!("skill_charges_{skill_id}"))
                    .with_recovery(SuggestedRecovery::SuggestAdjustValue)
                })?
                .commit();
            Self::sync_and_validate_forge_candidate(&mut candidate, is_v3_session).map_err(|e| {
                ActionRejection::new(
                    RejectionCode::RejectionOpaqueBitstreamViolation,
                    "v3_skill_charges_serialize_rejected",
                    format!("Skill charges edit rejected by V3 serializer: {e}"),
                )
                .with_target(format!("skill_charges_{skill_id}"))
            })?;
            *item = candidate;
            Ok(())
        })
    }

    fn apply_set_item_affix_slot(
        &mut self,
        item_index: i32,
        slot_index: i32,
        affix_id: Option<i32>,
        apply_effects: bool,
    ) -> Result<(), ActionRejection> {
        let _target = self.resolve_forge_item_target(item_index)?;
        let index = item_index as usize;
        let is_v3_session = self.item_dialect == "d2r-v3";
        let mut auto_free_keys: Vec<(u32, u32)> = Vec::new();
        self.mutate_forge_item(item_index, |item| {
            Self::guard_identified_v3_property_edit(item, item_index)?;
            let mut candidate = Self::forge_edit_candidate(item);
            manufacture::apply_affix_slot_to_item(
                &mut candidate,
                slot_index,
                affix_id,
                apply_effects,
                item_index,
            )?;
            if is_v3_session && apply_effects {
                manufacture::reconcile_affix_overlaps(item, &mut candidate, slot_index)?;
            }
            Self::sync_and_validate_forge_candidate(&mut candidate, is_v3_session).map_err(|e| {
                ActionRejection::new(
                    RejectionCode::RejectionOpaqueBitstreamViolation,
                    "v3_affix_serialize_rejected",
                    format!("Affix slot edit rejected by V3 serializer: {e}"),
                )
                .with_target(format!("affix_slot_{slot_index}"))
            })?;
            if !apply_effects && affix_id.is_some() {
                for prop in &candidate.stats.properties {
                    if prop.stat_id == 511 {
                        continue;
                    }
                    if manufacture::resolve_property_affix_info(
                        &candidate,
                        prop.stat_id,
                        prop.param,
                    )
                    .is_some()
                    {
                        auto_free_keys.push((prop.stat_id, prop.param));
                    }
                }
            }
            *item = candidate;
            Ok(())
        })?;
        if !auto_free_keys.is_empty() {
            let free = self.free_affix_range_stats.entry(index).or_default();
            for key in auto_free_keys {
                free.insert(key);
            }
        }
        Ok(())
    }

    fn apply_set_item_rare_name(
        &mut self,
        item_index: i32,
        rare_name_1: i32,
        rare_name_2: i32,
    ) -> Result<(), ActionRejection> {
        let is_v3_session = self.item_dialect == "d2r-v3";
        self.mutate_forge_item(item_index, |item| {
            Self::guard_identified_v3_property_edit(item, item_index)?;
            let mut candidate = Self::forge_edit_candidate(item);
            manufacture::apply_rare_name_to_item(
                &mut candidate,
                rare_name_1,
                rare_name_2,
                item_index,
            )?;
            Self::sync_and_validate_forge_candidate(&mut candidate, is_v3_session).map_err(|e| {
                ActionRejection::new(
                    RejectionCode::RejectionOpaqueBitstreamViolation,
                    "v3_rare_name_serialize_rejected",
                    format!("Rare name edit rejected by V3 serializer: {e}"),
                )
                .with_target("rare_name")
            })?;
            *item = candidate;
            Ok(())
        })
    }

    fn apply_set_item_quality(
        &mut self,
        item_index: i32,
        quality: ItemQualityKind,
        allow_free_quality: bool,
    ) -> Result<(), ActionRejection> {
        self.mutate_forge_item(item_index, |item| {
            let converted = manufacture::convert_white_item_quality(
                item,
                quality,
                allow_free_quality,
                item_index,
            )?;
            *item = converted;
            Ok(())
        })
    }

    fn apply_convert_item_quality(
        &mut self,
        item_index: i32,
        quality: ItemQualityKind,
        preserve_options: bool,
        allow_free_quality: bool,
    ) -> Result<(), ActionRejection> {
        self.mutate_forge_item(item_index, |item| {
            let converted = manufacture::convert_item_quality(
                item,
                quality,
                preserve_options,
                allow_free_quality,
                item_index,
            )?;
            *item = converted;
            Ok(())
        })
    }

    fn apply_convert_item_to_unique(
        &mut self,
        item_index: i32,
        unique_id: i32,
        allow_any_base: bool,
    ) -> Result<(), ActionRejection> {
        self.mutate_forge_item(item_index, |item| {
            Self::guard_identified_v3_property_edit(item, item_index)?;
            let converted = manufacture::convert_item_to_unique(
                item,
                unique_id,
                allow_any_base,
                item_index,
            )?;
            *item = converted;
            Ok(())
        })
    }

    fn apply_restore_unique_effect(
        &mut self,
        item_index: i32,
        stat_id: Option<i32>,
        param: Option<i32>,
    ) -> Result<(), ActionRejection> {
        self.mutate_forge_item(item_index, |item| {
            Self::guard_identified_v3_property_edit(item, item_index)?;
            manufacture::restore_unique_effect(item, stat_id, param, item_index)
        })
    }

    fn apply_open_item_forge_draft(&mut self, item_index: i32) -> Result<(), ActionRejection> {
        let target = self.resolve_forge_item_target(item_index)?;
        let item = match target {
            ForgeItemTarget::Character(idx) => self.player_items_with_container[idx].0.clone(),
            ForgeItemTarget::SharedStash { page_idx, item_idx } => self
                .shared_stash
                .as_ref()
                .and_then(|s| s.tab_items(page_idx))
                .and_then(|items| items.get(item_idx))
                .cloned()
                .ok_or_else(|| {
                    ActionRejection::new(
                        RejectionCode::RejectionUnknown,
                        "item_not_found",
                        format!("Shared stash item index {item_index} was not found."),
                    )
                    .with_target(format!("item_{item_index}"))
                })?,
        };
        self.active_item_draft = Some(ItemForgeDraft {
            item_index,
            item,
            dirty: false,
            undo_stack: SnapshotQueue::new(DEFAULT_MAX_HISTORY_SNAPSHOTS),
            redo_stack: SnapshotQueue::new(DEFAULT_MAX_HISTORY_SNAPSHOTS),
        });
        Ok(())
    }

    fn apply_apply_item_forge_draft(&mut self) -> Result<(), ActionRejection> {
        let Some(draft) = self.active_item_draft.take() else {
            return Err(ActionRejection::new(
                RejectionCode::RejectionUnknown,
                "no_active_item_draft",
                "No active Item Forge draft to apply.",
            )
            .with_target("item_forge_draft"));
        };
        let target = match self.resolve_forge_item_target(draft.item_index) {
            Ok(t) => t,
            Err(err) => {
                self.active_item_draft = Some(draft);
                return Err(err);
            }
        };
        if !draft.dirty {
            return Ok(());
        }
        let mut committed = draft.item;
        committed.bits.clear();
        match target {
            ForgeItemTarget::Character(idx) => {
                self.player_items_with_container[idx].0 = committed;
                self.rebuild_player_item_card_at(idx);
                self.has_item_edits = true;
                self.dirty = true;
                Ok(())
            }
            ForgeItemTarget::SharedStash { page_idx, item_idx } => {
                let slot = self
                    .shared_stash
                    .as_mut()
                    .and_then(|s| shared_stash_item_mut(s, page_idx, item_idx))
                    .ok_or_else(|| {
                        ActionRejection::new(
                            RejectionCode::RejectionUnknown,
                            "item_not_found",
                            format!(
                                "Shared stash item index {} was not found.",
                                draft.item_index
                            ),
                        )
                        .with_target(format!("item_{}", draft.item_index))
                    })?;
                let (orig_x, orig_y) = (slot.x, slot.y);
                set_item_placement(&mut committed, orig_x, orig_y, 4, 0, 0, Some(5));
                *slot = committed;
                self.shared_stash_dirty = true;
                Ok(())
            }
        }
    }

    fn apply_discard_item_forge_draft(&mut self) -> Result<(), ActionRejection> {
        self.active_item_draft = None;
        Ok(())
    }

    fn apply_mutate_item_base(
        &mut self,
        item_index: i32,
        defense: Option<i32>,
        current_durability: Option<i32>,
        max_durability: Option<i32>,
        quantity: Option<i32>,
        is_ethereal: Option<bool>,
    ) -> Result<(), ActionRejection> {
        if self.is_noop_mutate_item_base(
            item_index,
            defense,
            current_durability,
            max_durability,
            quantity,
            is_ethereal,
        ) {
            return Ok(());
        }
        let is_alpha_dialect = self.item_dialect == "alpha";
        let only_quantity = quantity.is_some()
            && defense.is_none()
            && current_durability.is_none()
            && max_durability.is_none()
            && is_ethereal.is_none();
        self.mutate_forge_item(item_index, |item| {
            ensure_item_editable(item, item_index, only_quantity)?;

        use crate::domain::item::ethereal::{PhysicalFieldEdits, is_v3_transition, resolve_v3_transition};
        let transition = is_ethereal.filter(|_| !is_alpha_dialect && is_v3_transition(item, is_ethereal));
        let (defense, current_durability, max_durability) = if let Some(enabled) = transition {
            let field = |value: Option<i32>, name: &str| {
                value.map(u32::try_from).transpose().map_err(|_| {
                    ActionRejection::new(
                        RejectionCode::RejectionStatOutOfRange,
                        "ethereal_transition",
                        "Physical fields cannot be negative.",
                    ).with_target(format!("item_{name}"))
                })
            };
            let requested = PhysicalFieldEdits {
                defense: field(defense, "defense")?,
                current_durability: field(current_durability, "durability")?,
                max_durability: field(max_durability, "max_durability")?,
            };
            let resolved = resolve_v3_transition(item, item, enabled, requested).map_err(|error| {
                ActionRejection::new(RejectionCode::RejectionStatOutOfRange, "ethereal_transition", error.message)
                    .with_target(format!("item_{}", error.field))
                    .with_recovery(SuggestedRecovery::SuggestAdjustValue)
            })?;
            (
                resolved.defense.map(|n| n as i32),
                resolved.current_durability.map(|n| n as i32),
                resolved.max_durability.map(|n| n as i32),
            )
        } else {
            (defense, current_durability, max_durability)
        };

        if let Some(def) = defense {
            if item.defense.is_none() {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionStatOutOfRange,
                    "defense_not_applicable",
                    format!("Item index {item_index} does not have a defense field."),
                )
                .with_target("item_defense"));
            }
            let max_def = forge_bounds::defense_max();
            if def < 0 || def > max_def {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionStatOutOfRange,
                    "defense_out_of_range",
                    format!("Defense must be between 0 and {max_def} (got {def})."),
                )
                .with_target("item_defense")
                .with_recovery(SuggestedRecovery::SuggestAdjustValue));
            }
        }

        if let Some(max_dur) = max_durability {
            if item.max_durability.is_none() {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionStatOutOfRange,
                    "max_durability_not_applicable",
                    format!("Item index {item_index} does not have a max durability field."),
                )
                .with_target("item_max_durability"));
            }
            let max_dur_limit = forge_bounds::max_durability_limit();
            if max_dur < 1 || max_dur > max_dur_limit {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionStatOutOfRange,
                    "max_durability_out_of_range",
                    format!("Max durability must be between 1 and {max_dur_limit} (got {max_dur})."),
                )
                .with_target("item_max_durability")
                .with_recovery(SuggestedRecovery::SuggestAdjustValue));
            }
        }

        let durability = forge_bounds::CurrentDurability::new(is_alpha_dialect);

        if let Some(cur_dur) = current_durability {
            if item.current_durability.is_none() {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionStatOutOfRange,
                    "durability_not_applicable",
                    format!("Item index {item_index} does not have a durability field."),
                )
                .with_target("item_durability"));
            }
            let max_bound = if transition.is_some() {
                durability.bit_limit
            } else {
                durability.for_edit(item, max_durability)
            };
            if cur_dur < 0 || cur_dur > max_bound {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionStatOutOfRange,
                    "durability_out_of_range",
                    format!("Durability must be between 0 and {max_bound} (got {cur_dur})."),
                )
                .with_target("item_durability")
                .with_recovery(SuggestedRecovery::SuggestAdjustValue));
            }
        }

        if let Some(qty) = quantity {
            if item.quantity.is_none() {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionStatOutOfRange,
                    "quantity_not_applicable",
                    format!("Item index {item_index} does not have a quantity field."),
                )
                .with_target("item_quantity"));
            }
            let (min_qty, max_qty) = forge_bounds::quantity_range(item);
            if qty < min_qty || qty > max_qty {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionStatOutOfRange,
                    "quantity_out_of_range",
                    format!("Quantity must be between {min_qty} and {max_qty} (got {qty})."),
                )
                .with_target("item_quantity")
                .with_recovery(SuggestedRecovery::SuggestAdjustValue));
            }
            Self::validate_forge_stack_quantity(item, qty as u32)?;
        }

        {
            let mut editor = item.edit();
            if let Some(def) = defense {
                editor.set_defense(def as u32);
            }
            if current_durability.is_some() || max_durability.is_some() {
                let maximum = max_durability.map(|n| n as u32).or(editor.item().max_durability);
                let cur_limit = maximum
                    .map(|base| durability.at_base(editor.item(), base as i32) as u32);
                let current = current_durability.map(|n| n as u32).or_else(|| {
                    editor
                        .item()
                        .current_durability
                        .map(|value| cur_limit.map_or(value, |limit| value.min(limit)))
                });
                if let (Some(cur), Some(max)) = (current, maximum) {
                    editor.set_durability(cur, max);
                } else {
                    editor.item_mut().set_durability(current, maximum);
                }
            }
            if let Some(qty) = quantity {
                editor.set_quantity(qty as u32);
            }
            if let Some(eth) = is_ethereal {
                editor.set_ethereal(eth);
            }
            editor.commit();
        }
        sync_item_legacy_mirrors(item);

        Ok(())
        })
    }

    fn apply_edit_item_property(
        &mut self,
        item_index: i32,
        stat_id: i32,
        param: i32,
        edit: ItemPropertyEdit,
    ) -> Result<(), ActionRejection> {
        let stat = u32::try_from(stat_id)
            .ok()
            .and_then(crate::domain::stats::stat_cost)
            .filter(|stat| stat.save_param_bits > 0)
            .ok_or_else(|| {
                ActionRejection::new(
                    RejectionCode::RejectionStatOutOfRange,
                    "item_property_key_unsupported",
                    format!("Stat ID {stat_id} does not have a saved parameter."),
                )
                .with_target(format!("stat_{stat_id}"))
            })?;
        let key = Some(validate_stat_param(stat.name, stat.save_param_bits, stat_id, param)?);
        match edit {
            ItemPropertyEdit::AdjustPropertyValue { delta } =>
                self.apply_mutate_item_property(item_index, stat_id, key, delta),
            ItemPropertyEdit::ChangePropertyParam { new_param } =>
                self.apply_set_item_property_param(item_index, stat_id, key, new_param),
            ItemPropertyEdit::RemoveProperty =>
                self.apply_remove_item_property(item_index, stat_id, key),
        }
    }

    fn guard_item_property_selector(
        item: &Item,
        item_index: i32,
        stat_id: u32,
        param: Option<u32>,
    ) -> Result<(), ActionRejection> {
        if let Some(param) = param {
            return crate::domain::item::ItemEditor::primary_property_index(item, stat_id, param).map(|_| ()).map_err(|message| {
                ActionRejection::new(
                    RejectionCode::RejectionStatOutOfRange,
                    "item_property_key_unresolved",
                    message,
                )
                .with_target(format!("stat_{stat_id}_{param}"))
            });
        }
        Self::guard_unambiguous_v3_property(item, item_index, stat_id)
    }

    fn apply_mutate_item_property(
        &mut self,
        item_index: i32,
        stat_id: i32,
        target_param: Option<u32>,
        delta: i32,
    ) -> Result<(), ActionRejection> {
        if self.is_noop_mutate_item_property(item_index, stat_id, target_param, delta) {
            return Ok(());
        }
        let _target = self.resolve_forge_item_target(item_index)?;
        let index = item_index as usize;
        let free_affix_range_stats = self.free_affix_range_stats.get(&index).cloned();
        self.mutate_forge_item(item_index, |item| {
        Self::guard_identified_v3_property_edit(item, item_index)?;

        let stat_u32 = stat_id as u32;
        Self::guard_item_property_selector(item, item_index, stat_u32, target_param)?;
        let matches_target = |property: &ItemProperty| {
            property.stat_id == stat_u32 && target_param.is_none_or(|param| property.param == param)
        };
        let existing_prop = item
            .properties
            .iter()
            .find(|p| matches_target(p))
            .or_else(|| item.stats.properties.iter().find(|p| matches_target(p)))
            .map(|p| (p.value, p.param));
        let Some((prev_val, prop_param)) = existing_prop else {
            return Err(ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "stat_not_found_on_item",
                format!("Stat ID {stat_id} does not exist on item index {item_index}."),
            )
            .with_target(format!("stat_{stat_id}")));
        };

        let (min_val, max_val, save_add) = stat_value_bounds(stat_u32).ok_or_else(|| {
            ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "stat_not_writable",
                format!("Stat ID {stat_id} is not writable or has no bit-width definition."),
            )
            .with_target(format!("stat_{stat_id}"))
        })?;

        let new_val = prev_val.checked_add(delta).ok_or_else(|| {
            ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "stat_value_out_of_range",
                format!(
                    "Stat ID {stat_id} value overflowed when adding delta {delta} (allowed {min_val}..={max_val})."
                ),
            )
            .with_target(format!("stat_{stat_id}"))
            .with_recovery(SuggestedRecovery::SuggestAdjustValue)
        })?;
        if new_val < min_val || new_val > max_val {
            return Err(ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "stat_value_out_of_range",
                format!(
                    "Stat ID {stat_id} value {new_val} is outside allowed bounds {min_val}..={max_val}."
                ),
            )
            .with_target(format!("stat_{stat_id}"))
            .with_recovery(SuggestedRecovery::SuggestAdjustValue));
        }
        if !free_affix_range_stats.as_ref().is_some_and(|free| free.contains(&(stat_u32, prop_param))) {
            if let Some((src, a_min, a_max)) =
                manufacture::resolve_property_affix_info(item, stat_u32, prop_param)
            {
                let eff_min = min_val.max(a_min);
                let eff_max = max_val.min(a_max);
                if eff_min <= eff_max && (new_val < eff_min || new_val > eff_max) {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionStatOutOfRange,
                        "affix_stat_value_out_of_range",
                        format!(
                            "Stat ID {stat_id} value {new_val} is outside {src} bounds {eff_min}..={eff_max}. Switch to Free Range to override."
                        ),
                    )
                    .with_target(format!("stat_{stat_id}"))
                    .with_recovery(SuggestedRecovery::SuggestAdjustValue));
                }
            }
        }

        let has_17 = item.properties.iter().any(|p| p.stat_id == 17)
            || item.stats.properties.iter().any(|p| p.stat_id == 17);
        let has_18 = item.properties.iter().any(|p| p.stat_id == 18)
            || item.stats.properties.iter().any(|p| p.stat_id == 18);
        let sync_ed_pair = (stat_u32 == 17 || stat_u32 == 18) && has_17 && has_18;
        let partner_add_17 = stat_value_bounds(17).map(|(_, _, sa)| sa).unwrap_or(save_add);
        let partner_add_18 = stat_value_bounds(18).map(|(_, _, sa)| sa).unwrap_or(save_add);

        let update_prop = |prop: &mut crate::domain::stats::ItemProperty| -> bool {
            let sa = if matches_target(prop) {
                save_add
            } else if sync_ed_pair && prop.stat_id == 17 {
                partner_add_17
            } else if sync_ed_pair && prop.stat_id == 18 {
                partner_add_18
            } else {
                return false;
            };
            prop.value = new_val;
            prop.raw_value = new_val + sa;
            true
        };

        let mut matched = false;
        for prop in &mut item.properties {
            if update_prop(prop) {
                matched = true;
                if !sync_ed_pair {
                    break;
                }
            }
        }
        // Also synchronize item.stats.properties so that both alias vectors remain identical
        for prop in &mut item.stats.properties {
            if update_prop(prop) {
                matched = true;
                if !sync_ed_pair {
                    break;
                }
            }
        }

        if !matched {
            return Err(ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "stat_not_found_on_item",
                format!("Stat ID {stat_id} does not exist on item index {item_index}."),
            )
            .with_target(format!("stat_{stat_id}")));
        }

        Ok(())
        })
    }

    fn apply_add_item_property(
        &mut self,
        item_index: i32,
        stat_id: i32,
        value: i32,
        param: i32,
    ) -> Result<(), ActionRejection> {
        let stat_u32 = u32::try_from(stat_id).map_err(|_| {
            ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "stat_not_writable",
                format!("Stat ID {stat_id} is invalid."),
            )
            .with_target(format!("stat_{stat_id}"))
        })?;

        let stat_def = crate::data::stat_costs::STAT_COSTS
            .iter()
            .find(|s| s.id == stat_u32)
            .ok_or_else(|| {
                ActionRejection::new(
                    RejectionCode::RejectionStatOutOfRange,
                    "stat_not_writable",
                    format!("Stat ID {stat_id} is not defined in STAT_COSTS."),
                )
                .with_target(format!("stat_{stat_id}"))
            })?;

        let param_u32 = validate_stat_param(stat_def.name, stat_def.save_param_bits, stat_id, param)?;

        let (min_val, max_val, save_add) = stat_value_bounds(stat_u32).ok_or_else(|| {
            ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "stat_not_writable",
                format!("Stat ID {stat_id} is not writable."),
            )
            .with_target(format!("stat_{stat_id}"))
        })?;

        if value < min_val || value > max_val {
            return Err(ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "stat_value_out_of_range",
                format!(
                    "Stat ID {stat_id} value {value} is outside allowed bounds {min_val}..={max_val}."
                ),
            )
            .with_target(format!("stat_{stat_id}"))
            .with_recovery(SuggestedRecovery::SuggestAdjustValue));
        }

        let is_ed_pair = stat_u32 == 17 || stat_u32 == 18;
        let ed_pair_specs = if is_ed_pair {
            let def_17 = crate::data::stat_costs::STAT_COSTS
                .iter()
                .find(|s| s.id == 17);
            let def_18 = crate::data::stat_costs::STAT_COSTS
                .iter()
                .find(|s| s.id == 18);
            let bounds_17 = stat_value_bounds(17);
            let bounds_18 = stat_value_bounds(18);
            match (def_17, def_18, bounds_17, bounds_18) {
                (Some(d17), Some(d18), Some((min17, max17, sa17)), Some((min18, max18, sa18))) => {
                    if value < min17 || value > max17 || value < min18 || value > max18 {
                        return Err(ActionRejection::new(
                            RejectionCode::RejectionStatOutOfRange,
                            "stat_value_out_of_range",
                            format!(
                                "Enhanced Damage value {value} is outside allowed pair bounds."
                            ),
                        )
                        .with_target(format!("stat_{stat_id}"))
                        .with_recovery(SuggestedRecovery::SuggestAdjustValue));
                    }
                    Some(((d17.name, sa17), (d18.name, sa18)))
                }
                _ => None,
            }
        } else {
            None
        };

        let _target = self.resolve_forge_item_target(item_index)?;
        let index = item_index as usize;
        let free = self.free_affix_range_stats.get(&index)
            .is_some_and(|stats| stats.contains(&(stat_u32, param_u32)));
        self.mutate_forge_item(item_index, |item| {
            Self::guard_identified_v3_property_edit(item, item_index)?;
            if !free {
                if let Some((src, a_min, a_max)) =
                    manufacture::resolve_property_affix_info(item, stat_u32, param_u32)
                {
                    let eff_min = min_val.max(a_min);
                    let eff_max = max_val.min(a_max);
                    if eff_min <= eff_max && (value < eff_min || value > eff_max) {
                        return Err(ActionRejection::new(
                            RejectionCode::RejectionStatOutOfRange,
                            "affix_stat_value_out_of_range",
                            format!(
                                "Stat ID {stat_id} value {value} is outside {src} bounds {eff_min}..={eff_max}. Switch to Free Range to override."
                            ),
                        )
                        .with_target(format!("stat_{stat_id}"))
                        .with_recovery(SuggestedRecovery::SuggestAdjustValue));
                    }
                }
            }
            if item.is_compact {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "compact_item_immutable",
                    "Compact items do not carry a property list.",
                )
                .with_target(format!("item_{item_index}")));
            }

            let has_parameterized_sibling = crate::engine::is_explicit_v105(item)
                && stat_def.save_param_bits > 0
                && item.properties.iter().chain(&item.stats.properties).any(|p| p.stat_id == stat_u32);
            if has_parameterized_sibling {
                let reject = |message| {
                    ActionRejection::new(
                        RejectionCode::RejectionStatOutOfRange,
                        "item_property_key_unresolved",
                        message,
                    )
                    .with_target(format!("stat_{stat_id}_{param_u32}"))
                };
                crate::domain::item::ItemEditor::validate_primary_property_list(item).map_err(reject)?;
                let mut params = BTreeSet::new();
                if item.properties.iter().filter(|p| p.stat_id == stat_u32).any(|p| {
                    !p.is_verified() || p.is_opaque || p.opaque_bits.is_some() || !params.insert(p.param)
                }) {
                    return Err(reject("Existing property keys are unresolved."));
                }
            }
            let already_exists = if is_ed_pair {
                item.properties
                    .iter()
                    .any(|p| p.stat_id == 17 || p.stat_id == 18)
                    || item
                        .stats
                        .properties
                        .iter()
                        .any(|p| p.stat_id == 17 || p.stat_id == 18)
            } else {
                item.properties.iter().chain(&item.stats.properties).any(|p| {
                    p.stat_id == stat_u32 && (!has_parameterized_sibling || p.param == param_u32)
                })
            };
            if already_exists {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionStatOutOfRange,
                    "stat_already_exists",
                    format!("Stat ID {stat_id} already exists on item index {item_index}."),
                )
                .with_target(format!("stat_{stat_id}")));
            }

            if let Some(((name17, sa17), (name18, sa18))) = ed_pair_specs {
                let prop17 = crate::domain::stats::ItemProperty::new(
                    17,
                    name17.to_string(),
                    0,
                    value + sa17,
                    value,
                    crate::domain::item::entity::ItemBitRange::default(),
                );
                let prop18 = crate::domain::stats::ItemProperty::new(
                    18,
                    name18.to_string(),
                    0,
                    value + sa18,
                    value,
                    crate::domain::item::entity::ItemBitRange::default(),
                );
                insert_property_before_terminator(&mut item.properties, prop17.clone());
                insert_property_before_terminator(&mut item.properties, prop18.clone());
                insert_property_before_terminator(&mut item.stats.properties, prop17);
                insert_property_before_terminator(&mut item.stats.properties, prop18);
            } else {
                let new_prop = crate::domain::stats::ItemProperty::new(
                    stat_u32,
                    stat_def.name.to_string(),
                    param_u32,
                    value + save_add,
                    value,
                    crate::domain::item::entity::ItemBitRange::default(),
                );
                if has_parameterized_sibling {
                    let pos = item.properties.iter()
                        .position(|p| p.stat_id == stat_u32 && p.param > param_u32)
                        .or_else(|| item.properties.iter().rposition(|p| p.stat_id == stat_u32).map(|i| i + 1))
                        .expect("validated existing primary property");
                    item.properties.insert(pos, new_prop.clone());
                    if !item.stats.properties.is_empty() {
                        item.stats.properties.insert(pos, new_prop);
                    }
                } else {
                    insert_property_before_terminator(&mut item.properties, new_prop.clone());
                    insert_property_before_terminator(&mut item.stats.properties, new_prop);
                }
            }
            Ok(())
        })
    }

    fn apply_set_item_property_param(
        &mut self,
        item_index: i32,
        stat_id: i32,
        target_param: Option<u32>,
        param: i32,
    ) -> Result<(), ActionRejection> {
        if self.is_noop_set_item_property_param(item_index, stat_id, target_param, param) {
            return Ok(());
        }
        let stat_u32 = u32::try_from(stat_id).map_err(|_| {
            ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "stat_not_writable",
                format!("Stat ID {stat_id} is invalid."),
            )
            .with_target(format!("stat_{stat_id}"))
        })?;

        let stat_def = crate::data::stat_costs::STAT_COSTS
            .iter()
            .find(|s| s.id == stat_u32)
            .ok_or_else(|| {
                ActionRejection::new(
                    RejectionCode::RejectionStatOutOfRange,
                    "stat_not_writable",
                    format!("Stat ID {stat_id} is not defined in STAT_COSTS."),
                )
                .with_target(format!("stat_{stat_id}"))
            })?;

        if stat_def.save_param_bits == 0 {
            return Err(ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "stat_param_not_applicable",
                format!("Stat '{}' (#{stat_id}) does not take a parameter.", stat_def.name),
            )
            .with_target(format!("stat_{stat_id}")));
        }

        let param_u32 = validate_stat_param(stat_def.name, stat_def.save_param_bits, stat_id, param)?;
        self.mutate_forge_item(item_index, |item| {
            Self::guard_identified_v3_property_edit(item, item_index)?;
            Self::guard_item_property_selector(item, item_index, stat_u32, target_param)?;
            if let Some(target_param) = target_param
                && target_param != param_u32
                && item.properties.iter().any(|p| p.stat_id == stat_u32 && p.param == param_u32)
            {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionStatOutOfRange,
                    "stat_already_exists",
                    "A property already uses the destination key.",
                )
                .with_target(format!("stat_{stat_id}_{param}")));
            }
            let matches_target = |property: &ItemProperty| {
                property.stat_id == stat_u32 && target_param.is_none_or(|param| property.param == param)
            };
            let mut matched = false;
            for prop in &mut item.properties {
                if matches_target(prop) {
                    prop.param = param_u32;
                    matched = true;
                }
            }
            for prop in &mut item.stats.properties {
                if matches_target(prop) {
                    prop.param = param_u32;
                    matched = true;
                }
            }
            if !matched {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionStatOutOfRange,
                    "stat_not_found_on_item",
                    format!("Stat ID {stat_id} does not exist on item index {item_index}."),
                )
                .with_target(format!("stat_{stat_id}")));
            }
            Ok(())
        })
    }

    fn apply_remove_item_property(
        &mut self,
        item_index: i32,
        stat_id: i32,
        target_param: Option<u32>,
    ) -> Result<(), ActionRejection> {
        let stat_u32 = stat_id as u32;
        if stat_u32 == 511 {
            return Err(ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "terminator_immutable",
                "Cannot remove property terminator (stat 511).",
            )
            .with_target("stat_511"));
        }
        self.mutate_forge_item(item_index, |item| {
            Self::guard_identified_v3_property_edit(item, item_index)?;
            Self::guard_item_property_selector(item, item_index, stat_u32, target_param)?;
            let before_props = item.properties.len();
            let before_stats = item.stats.properties.len();
            if stat_u32 == 17 || stat_u32 == 18 {
                item.properties.retain(|p| p.stat_id != 17 && p.stat_id != 18);
                item.stats.properties.retain(|p| p.stat_id != 17 && p.stat_id != 18);
            } else {
                let keep = |p: &ItemProperty| p.stat_id != stat_u32
                    || target_param.is_some_and(|param| p.param != param);
                item.properties.retain(keep);
                item.stats.properties.retain(keep);
            }

            if item.properties.len() == before_props && item.stats.properties.len() == before_stats {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionStatOutOfRange,
                    "stat_not_found_on_item",
                    format!("Stat ID {stat_id} does not exist on item index {item_index}."),
                )
                .with_target(format!("stat_{stat_id}")));
            }
            Ok(())
        })
    }

    fn apply_reset_stats(&mut self) -> Result<(), ActionRejection> {
        if self.is_noop_reset_stats() {
            return Ok(());
        }
        let alpha = self.save_version == 105;
        let rule = crate::data::char_base_stats::class_base_rule(self.char_class_id);
        let cur_str = self.attributes.actual_value(0, alpha).unwrap_or(rule.base_str);
        let cur_ene = self.attributes.actual_value(1, alpha).unwrap_or(rule.base_ene);
        let cur_dex = self.attributes.actual_value(2, alpha).unwrap_or(rule.base_dex);
        let cur_vit = self.attributes.actual_value(3, alpha).unwrap_or(rule.base_vit);
        let refund = (cur_str - rule.base_str).max(0)
            + (cur_ene - rule.base_ene).max(0)
            + (cur_dex - rule.base_dex).max(0)
            + (cur_vit - rule.base_vit).max(0);
        let unspent_now = self.attributes.actual_value(4, alpha).unwrap_or(0).max(0);
        let raw_next_unspent = unspent_now + refund;
        if self.stat_mode == EditMode::Legit && raw_next_unspent > 1023 {
            return Err(ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "stat_points_overflow",
                format!(
                    "Resetting stats would refund {refund} point(s) and exceed the 10-bit unspent stat point limit (1023; got {raw_next_unspent})."
                ),
            )
            .with_target("stat_points")
            .with_recovery(SuggestedRecovery::SuggestAdjustValue));
        }
        let next_unspent = raw_next_unspent.clamp(0, 1023) as u32;

        self.apply_character_edit(|edits| {
            edits.strength = Some(NumericOp::Set(
                StatPointValue::new(rule.base_str.max(1) as u32, 1023).map_err(|e| e.to_string())?,
            ));
            edits.energy = Some(NumericOp::Set(
                StatPointValue::new(rule.base_ene.max(1) as u32, 1023).map_err(|e| e.to_string())?,
            ));
            edits.dexterity = Some(NumericOp::Set(
                StatPointValue::new(rule.base_dex.max(1) as u32, 1023).map_err(|e| e.to_string())?,
            ));
            edits.vitality = Some(NumericOp::Set(
                StatPointValue::new(rule.base_vit.max(1) as u32, 1023).map_err(|e| e.to_string())?,
            ));
            edits.stat_points = Some(NumericOp::Set(
                StatPointValue::new(next_unspent, 1023).map_err(|e| e.to_string())?,
            ));
            Ok(())
        })
    }

    fn apply_sync_stat_points_to_rules(&mut self) -> Result<(), ActionRejection> {
        if self.is_noop_sync_stat_points_to_rules() {
            return Ok(());
        }
        let alpha = self.save_version == 105;
        let rule = crate::data::char_base_stats::class_base_rule(self.char_class_id);
        let lam_esen_bonus =
            crate::engine::character_sheet::count_lam_esen_bonuses(Some(&self.progression.quests));
        let lvl = i32::from(self.char_level.clamp(1, 99));
        let rule_cap = (lvl - 1) * crate::data::char_base_stats::STAT_POINTS_PER_LEVEL + lam_esen_bonus;
        let cur_str = self.attributes.actual_value(0, alpha).unwrap_or(rule.base_str);
        let cur_ene = self.attributes.actual_value(1, alpha).unwrap_or(rule.base_ene);
        let cur_dex = self.attributes.actual_value(2, alpha).unwrap_or(rule.base_dex);
        let cur_vit = self.attributes.actual_value(3, alpha).unwrap_or(rule.base_vit);
        let invested = (cur_str - rule.base_str).max(0)
            + (cur_ene - rule.base_ene).max(0)
            + (cur_dex - rule.base_dex).max(0)
            + (cur_vit - rule.base_vit).max(0);
        let next_unspent = (rule_cap - invested).clamp(0, 1023) as u32;
        self.apply_character_edit(|edits| {
            edits.stat_points = Some(NumericOp::Set(
                StatPointValue::new(next_unspent, 1023).map_err(|e| e.to_string())?,
            ));
            Ok(())
        })
    }

    fn validate_move_target(
        &self,
        item_index: i32,
        target_container: ContainerKind,
        x: i32,
        y: i32,
    ) -> Result<(usize, ItemContainer, Option<usize>), ActionRejection> {
        let _idx = self.validate_player_item_idx(item_index)?;
        if self
            .active_item_draft
            .as_ref()
            .is_some_and(|d| d.item_index == item_index)
        {
            return Err(ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "forge_draft_active_on_move_item",
                "Apply or discard the active Item Forge draft on this item before moving it.",
            )
            .with_target(format!("item_{item_index}"))
            .with_recovery(SuggestedRecovery::SuggestUndo));
        }
        let (idx, target, displaced_idx) =
            self.validate_move_target_inner(item_index, target_container, x, y)?;
        if let Some(disp) = displaced_idx {
            if self
                .active_item_draft
                .as_ref()
                .is_some_and(|d| d.item_index == disp as i32)
            {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "forge_draft_active_on_displaced_item",
                    "Apply or discard the active Item Forge draft on the target slot's item before displacing it.",
                )
                .with_target(format!("item_{disp}"))
                .with_recovery(SuggestedRecovery::SuggestUndo));
            }
        }
        Ok((idx, target, displaced_idx))
    }

    fn validate_move_target_inner(
        &self,
        item_index: i32,
        target_container: ContainerKind,
        x: i32,
        y: i32,
    ) -> Result<(usize, ItemContainer, Option<usize>), ActionRejection> {
        let idx = usize::try_from(item_index)
            .ok()
            .filter(|&i| i < self.player_items_with_container.len())
            .ok_or_else(|| {
                ActionRejection::new(
                    RejectionCode::RejectionUnknown,
                    "item_not_found",
                    format!("Item index {item_index} was not found in the player stream."),
                )
                .with_target(format!("item_{item_index}"))
            })?;

        let (item_code, width, height) = {
            let card = &self.item_cards[idx];
            (card.code.clone(), card.width.max(1), card.height.max(1))
        };

        let targets_waist = target_container == ContainerKind::Equipment && x == WAIST_SLOT;
        if self.item_dialect == "d2r-v3" && self.is_worn_belt(idx) && !targets_waist {
            self.validate_belt_rows_within_capacity(i32::from(DEFAULT_BELT_ROWS))?;
        }

        if target_container == ContainerKind::Equipment {
            let slot_name = equipment_slot_label(x)
                .filter(|_| y == 0)
                .ok_or_else(|| {
                    ActionRejection::new(
                        RejectionCode::RejectionInvalidPlacement,
                        "out_of_bounds",
                        format!("Equipment slot ({x}, {y}) is not a valid body slot (1..=12)."),
                    )
                    .with_target(format!("equip_{x}_{y}"))
                    .with_recovery(SuggestedRecovery::SuggestUndo)
                })?;
            if !item_fits_equipment_slot(&item_code, x) {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "invalid_equipment_slot",
                    format!(
                        "Item '{}' cannot be equipped in the {} slot.",
                        item_code.trim(),
                        slot_name
                    ),
                )
                .with_target(slot_name)
                .with_recovery(SuggestedRecovery::SuggestUndo));
            }
            if self.item_dialect == "d2r-v3" && targets_waist && !self.is_worn_belt(idx) {
                self.validate_belt_rows_within_capacity(belt_rows_for_code(&item_code))?;
            }
            let occupied: Vec<usize> = self
                .item_cards
                .iter()
                .enumerate()
                .filter(|&(other_idx, other)| {
                    other_idx != idx
                        && other.container == ContainerKind::Equipment
                        && other.slot_label.as_deref() == Some(slot_name)
                })
                .map(|(other_idx, _)| other_idx)
                .collect();
            return match occupied.as_slice() {
                [] => Ok((idx, ItemContainer::Equipment, None)),
                [disp] => Ok((idx, ItemContainer::Equipment, Some(*disp))),
                _ => Err(ActionRejection::new(
                    RejectionCode::RejectionSlotOccupied,
                    "container_slot_occupied",
                    format!("Equipment slot {slot_name} has multiple overlapping items."),
                )
                .with_target(slot_name)
                .with_recovery(SuggestedRecovery::SuggestUndo)),
            };
        }

        if matches!(
            target_container,
            ContainerKind::MercEquipment | ContainerKind::MercReplaced
        ) {
            let is_replaced = target_container == ContainerKind::MercReplaced;
            let has_replaced_items = self
                .item_cards
                .iter()
                .any(|c| c.container == ContainerKind::MercReplaced);
            if is_replaced && self.dismissed_merc.is_none() && !has_replaced_items {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "no_replaced_merc",
                    "Replaced mercenary staging is not active.",
                )
                .with_target("merc_replaced")
                .with_recovery(SuggestedRecovery::SuggestUndo));
            }
            if !is_replaced && !self.merc_hired {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "merc_not_hired",
                    "Hire or select a mercenary Act before equipping mercenary items.",
                )
                .with_target("merc_equipment")
                .with_recovery(SuggestedRecovery::SuggestUndo));
            }
            let Some(slot_name) = merc::merc_slot_label(x) else {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "invalid_merc_slot",
                    format!("Unknown mercenary slot body_loc={x}."),
                )
                .with_target(target_container.as_label())
                .with_recovery(SuggestedRecovery::SuggestUndo));
            };
            let (target_act, target_state) = self
                .dismissed_merc
                .as_ref()
                .filter(|_| is_replaced)
                .map(|(state, _, act)| (*act, state))
                .unwrap_or_else(|| (self.active_merc_act(), &self.merc_state));
            if let Err(err_code) =
                merc::item_fits_merc_slot(&item_code, x, target_act, target_state.d2r_v3_subtype())
            {
                let message = if err_code == merc::FRENZY_WEAPON_REJECTION {
                    format!("Frenzy can equip only one-handed swords. '{}' cannot be equipped.", item_code.trim())
                } else {
                    format!("Item '{}' cannot be equipped in mercenary {slot_name} slot (Act {target_act}).", item_code.trim())
                };
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    err_code,
                    message,
                )
                .with_target(slot_name)
                .with_recovery(SuggestedRecovery::SuggestUndo));
            }
            let occupied: Vec<usize> = self
                .item_cards
                .iter()
                .enumerate()
                .filter(|&(other_idx, other)| {
                    other_idx != idx && other.container == target_container && other.x == x
                })
                .map(|(other_idx, _)| other_idx)
                .collect();
            let storage_container = if is_replaced {
                ItemContainer::Unknown
            } else {
                ItemContainer::Equipment
            };
            return match occupied.as_slice() {
                [] => Ok((idx, storage_container, None)),
                [disp] => Ok((idx, storage_container, Some(*disp))),
                _ => Err(ActionRejection::new(
                    RejectionCode::RejectionSlotOccupied,
                    "container_slot_occupied",
                    format!("Mercenary slot {slot_name} has multiple overlapping items."),
                )
                .with_target(slot_name)
                .with_recovery(SuggestedRecovery::SuggestUndo)),
            };
        }

        let (target, max_w, max_h, target_kind) = match target_container {
            ContainerKind::Inventory => (ItemContainer::Inventory, 10i32, 4i32, ContainerKind::Inventory),
            ContainerKind::Stash => (ItemContainer::Stash, 10i32, 10i32, ContainerKind::Stash),
            ContainerKind::Cube => (ItemContainer::Cube, 3i32, 4i32, ContainerKind::Cube),
            ContainerKind::Belt => (
                ItemContainer::Belt,
                4i32,
                self.belt_grid_rows(),
                ContainerKind::Belt,
            ),
            ContainerKind::TempInventory => (ItemContainer::Unknown, 9i32, 4i32, ContainerKind::TempInventory),
            other => {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "invalid_target_container",
                    format!(
                        "Items cannot be moved to '{}'. Allowed targets: inventory, stash, cube, belt, temp_inventory, equipment, shop.",
                        other.as_label()
                    ),
                )
                .with_target(other.as_label())
                .with_recovery(SuggestedRecovery::SuggestUndo));
            }
        };

        if target == ItemContainer::Belt
            && (!is_belt_consumable(&item_code) || width != 1 || height != 1)
        {
            return Err(ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "belt_consumable_only",
                format!(
                    "Only 1x1 belt consumables (potions/scrolls) can be placed in the belt ('{}' is not allowed).",
                    item_code.trim()
                ),
            )
            .with_target("belt")
            .with_recovery(SuggestedRecovery::SuggestUndo));
        }

        if x < 0 || y < 0 || x + width > max_w || y + height > max_h {
            return Err(ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "out_of_bounds",
                format!(
                    "Placement ({x}, {y}) with size {width}x{height} exceeds {} bounds ({max_w}x{max_h}).",
                    target_container.as_label()
                ),
            )
            .with_target(target_container.as_label())
            .with_recovery(SuggestedRecovery::SuggestUndo));
        }

        // Floating upper belt cells within `0..belt_grid_rows()` are intentionally allowed:
        // in-game D2R only shifts upper rows downward when a potion is consumed, not on manual edits.
        let mut overlaps = Vec::new();
        for (other_idx, other) in self.item_cards.iter().enumerate() {
            if other_idx == idx || other.container != target_kind {
                continue;
            }
            let ow = other.width.max(1);
            let oh = other.height.max(1);
            if x < other.x + ow && x + width > other.x && y < other.y + oh && y + height > other.y {
                overlaps.push(other_idx);
            }
        }

        match overlaps.as_slice() {
            [] => Ok((idx, target, None)),
            [disp] => Ok((idx, target, Some(*disp))),
            _ => Err(ActionRejection::new(
                RejectionCode::RejectionSlotOccupied,
                "container_slot_occupied",
                format!(
                    "Target slot ({x}, {y}) in {} overlaps with {} items and cannot swap.",
                    target_container.as_label(),
                    overlaps.len()
                ),
            )
            .with_target(target_container.as_label())
            .with_recovery(SuggestedRecovery::SuggestUndo)),
        }
    }

    fn shared_stash_item_footprint(&self, item_index: i32) -> Option<(i32, i32)> {
        if let Some((page_idx, local_idx)) = decode_shared_stash_item_index(item_index) {
            let item = self.shared_stash.as_ref()?.tab_items(page_idx)?.get(local_idx)?;
            let (w, h) = crate::domain::stash::item_footprint(&item.code);
            return Some((i32::from(w.max(1)), i32::from(h.max(1))));
        }
        let idx = usize::try_from(item_index).ok()?;
        let card = self.item_cards.get(idx)?;
        Some((card.width.max(1), card.height.max(1)))
    }

    fn validate_shared_stash_target(
        &self,
        item_index: i32,
        dst_page: usize,
        x: i32,
        y: i32,
    ) -> Result<Option<usize>, ActionRejection> {
        let stash = self.shared_stash.as_ref().ok_or_else(|| {
            ActionRejection::new(
                RejectionCode::RejectionUnknown,
                "no_shared_stash",
                "No shared stash is currently loaded.",
            )
            .with_target("shared_stash")
        })?;
        let items = stash.tab_items(dst_page).ok_or_else(|| {
            ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "invalid_shared_page",
                format!("Shared stash page {dst_page} is not available."),
            )
            .with_target("shared_stash")
        })?;
        let (width, height) = self.shared_stash_item_footprint(item_index).ok_or_else(|| {
            ActionRejection::new(
                RejectionCode::RejectionUnknown,
                "item_not_found",
                format!("Item index {item_index} was not found."),
            )
            .with_target(format!("item_{item_index}"))
        })?;
        if x < 0 || y < 0 || x + width > 10 || y + height > 10 {
            return Err(ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "out_of_bounds",
                format!(
                    "Placement ({x}, {y}) with size {width}x{height} exceeds shared stash bounds (10x10)."
                ),
            )
            .with_target("shared_stash")
            .with_recovery(SuggestedRecovery::SuggestUndo));
        }
        let src_shared = decode_shared_stash_item_index(item_index);
        let mut overlaps = Vec::new();
        for (other_idx, other) in items.iter().enumerate() {
            if src_shared == Some((dst_page, other_idx)) {
                continue;
            }
            let (ow, oh) = crate::domain::stash::item_footprint(&other.code);
            let ox = i32::from(other.header.x);
            let oy = i32::from(other.header.y);
            let ow = i32::from(ow.max(1));
            let oh = i32::from(oh.max(1));
            if x < ox + ow && x + width > ox && y < oy + oh && y + height > oy {
                overlaps.push(other_idx);
            }
        }
        match overlaps.as_slice() {
            [] => Ok(None),
            [disp] => Ok(Some(*disp)),
            _ => Err(ActionRejection::new(
                RejectionCode::RejectionSlotOccupied,
                "container_slot_occupied",
                format!(
                    "Target slot ({x}, {y}) in shared stash tab {} overlaps with {} items and cannot swap.",
                    dst_page + 1,
                    overlaps.len()
                ),
            )
            .with_target("shared_stash")
            .with_recovery(SuggestedRecovery::SuggestUndo)),
        }
    }

    fn validate_shared_item_to_character_target(
        &self,
        src_page: usize,
        src_idx: usize,
        target_container: ContainerKind,
        x: i32,
        y: i32,
    ) -> Result<(ItemContainer, Option<usize>), ActionRejection> {
        let item = self
            .shared_stash
            .as_ref()
            .and_then(|s| s.tab_items(src_page))
            .and_then(|items| items.get(src_idx))
            .ok_or_else(|| {
                ActionRejection::new(
                    RejectionCode::RejectionUnknown,
                    "item_not_found",
                    format!("Shared stash item ({src_page}, {src_idx}) was not found."),
                )
            })?;
        let item_code = item.code.trim().to_string();
        let (fw, fh) = crate::domain::stash::item_footprint(&item_code);
        let width = i32::from(fw.max(1));
        let height = i32::from(fh.max(1));

        if target_container == ContainerKind::Equipment {
            let slot_name = equipment_slot_label(x)
                .filter(|_| y == 0)
                .ok_or_else(|| {
                    ActionRejection::new(
                        RejectionCode::RejectionInvalidPlacement,
                        "out_of_bounds",
                        format!("Equipment slot ({x}, {y}) is not a valid body slot (1..=12)."),
                    )
                    .with_target(format!("equip_{x}_{y}"))
                })?;
            if !item_fits_equipment_slot(&item_code, x) {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "invalid_equipment_slot",
                    format!("Item '{item_code}' cannot be equipped in the {slot_name} slot."),
                )
                .with_target(slot_name));
            }
            if self.item_dialect == "d2r-v3" && x == WAIST_SLOT {
                self.validate_belt_rows_within_capacity(belt_rows_for_code(&item_code))?;
            }
            let occupied: Vec<usize> = self
                .item_cards
                .iter()
                .enumerate()
                .filter(|(_, other)| {
                    other.container == ContainerKind::Equipment
                        && other.slot_label.as_deref() == Some(slot_name)
                })
                .map(|(other_idx, _)| other_idx)
                .collect();
            return match occupied.as_slice() {
                [] => Ok((ItemContainer::Equipment, None)),
                [disp] => Ok((ItemContainer::Equipment, Some(*disp))),
                _ => Err(ActionRejection::new(
                    RejectionCode::RejectionSlotOccupied,
                    "container_slot_occupied",
                    format!("Equipment slot {slot_name} has multiple overlapping items."),
                )
                .with_target(slot_name)),
            };
        }

        if matches!(
            target_container,
            ContainerKind::MercEquipment | ContainerKind::MercReplaced
        ) {
            let is_replaced = target_container == ContainerKind::MercReplaced;
            let has_replaced_items = self
                .item_cards
                .iter()
                .any(|c| c.container == ContainerKind::MercReplaced);
            if is_replaced && self.dismissed_merc.is_none() && !has_replaced_items {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "no_replaced_merc",
                    "Replaced mercenary staging is not active.",
                ));
            }
            if !is_replaced && !self.merc_hired {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "merc_not_hired",
                    "Hire or select a mercenary Act before equipping mercenary items.",
                ));
            }
            let slot_name = merc::merc_slot_label(x).ok_or_else(|| {
                ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "invalid_merc_slot",
                    format!("Unknown mercenary slot body_loc={x}."),
                )
            })?;
            let (target_act, target_state) = self
                .dismissed_merc
                .as_ref()
                .filter(|_| is_replaced)
                .map(|(state, _, act)| (*act, state))
                .unwrap_or_else(|| (self.active_merc_act(), &self.merc_state));
            if let Err(err_code) =
                merc::item_fits_merc_slot(&item_code, x, target_act, target_state.d2r_v3_subtype())
            {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    err_code,
                    format!(
                        "Item '{item_code}' cannot be equipped in mercenary {slot_name} slot (Act {target_act})."
                    ),
                )
                .with_target(slot_name));
            }
            let occupied: Vec<usize> = self
                .item_cards
                .iter()
                .enumerate()
                .filter(|(_, other)| other.container == target_container && other.x == x)
                .map(|(other_idx, _)| other_idx)
                .collect();
            let storage = if is_replaced {
                ItemContainer::Unknown
            } else {
                ItemContainer::Equipment
            };
            return match occupied.as_slice() {
                [] => Ok((storage, None)),
                [disp] => Ok((storage, Some(*disp))),
                _ => Err(ActionRejection::new(
                    RejectionCode::RejectionSlotOccupied,
                    "container_slot_occupied",
                    format!("Mercenary slot {slot_name} has multiple overlapping items."),
                )),
            };
        }

        let (target, max_w, max_h, target_kind) = match target_container {
            ContainerKind::Inventory => (ItemContainer::Inventory, 10i32, 4i32, ContainerKind::Inventory),
            ContainerKind::Stash => (ItemContainer::Stash, 10i32, 10i32, ContainerKind::Stash),
            ContainerKind::Cube => (ItemContainer::Cube, 3i32, 4i32, ContainerKind::Cube),
            ContainerKind::Belt => (
                ItemContainer::Belt,
                4i32,
                self.belt_grid_rows(),
                ContainerKind::Belt,
            ),
            ContainerKind::TempInventory => (ItemContainer::Unknown, 9i32, 4i32, ContainerKind::TempInventory),
            other => {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "invalid_target_container",
                    format!("Items cannot be moved to '{}'.", other.as_label()),
                ));
            }
        };
        if target == ItemContainer::Belt
            && (!is_belt_consumable(&item_code) || width != 1 || height != 1)
        {
            return Err(ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "belt_consumable_only",
                format!(
                    "Only 1x1 belt consumables (potions/scrolls) can be placed in the belt ('{item_code}' is not allowed)."
                ),
            )
            .with_target("belt"));
        }
        if x < 0 || y < 0 || x + width > max_w || y + height > max_h {
            return Err(ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "out_of_bounds",
                format!(
                    "Placement ({x}, {y}) with size {width}x{height} exceeds {} bounds ({max_w}x{max_h}).",
                    target_container.as_label()
                ),
            )
            .with_target(target_container.as_label()));
        }
        let mut overlaps = Vec::new();
        for (other_idx, other) in self.item_cards.iter().enumerate() {
            if other.container != target_kind {
                continue;
            }
            let ow = other.width.max(1);
            let oh = other.height.max(1);
            if x < other.x + ow && x + width > other.x && y < other.y + oh && y + height > other.y {
                overlaps.push(other_idx);
            }
        }
        match overlaps.as_slice() {
            [] => Ok((target, None)),
            [disp] => Ok((target, Some(*disp))),
            _ => Err(ActionRejection::new(
                RejectionCode::RejectionSlotOccupied,
                "container_slot_occupied",
                format!(
                    "Target slot ({x}, {y}) in {} overlaps with {} items and cannot swap.",
                    target_container.as_label(),
                    overlaps.len()
                ),
            )
            .with_target(target_container.as_label())),
        }
    }

    fn can_move_item_to(&self, item_index: i32, target_container: ContainerKind, x: i32, y: i32) -> bool {
        if let Some(dst_page) = shared_stash_page_index(target_container) {
            return self.validate_shared_stash_target(item_index, dst_page, x, y).is_ok();
        }
        if let Some((src_page, src_idx)) = decode_shared_stash_item_index(item_index) {
            return self
                .validate_shared_item_to_character_target(src_page, src_idx, target_container, x, y)
                .is_ok();
        }
        self.validate_move_target(item_index, target_container, x, y).is_ok()
    }

    fn project_allowed_move_targets(&self) -> (Vec<AllowedMoveTargetView>, Option<String>) {
        let Some(item_index) = self.selected_move_item_index else {
            return (Vec::new(), None);
        };
        let mut targets = Vec::new();
        for (container, max_w, max_h) in [
            (ContainerKind::Inventory, 10i32, 4i32),
            (ContainerKind::Stash, 10i32, 10i32),
            (ContainerKind::Cube, 3i32, 4i32),
            (ContainerKind::Belt, 4i32, self.belt_grid_rows()),
            (ContainerKind::TempInventory, 9i32, 4i32),
        ] {
            for y in 0..max_h {
                for x in 0..max_w {
                    if self.can_move_item_to(item_index, container, x, y) {
                        targets.push(AllowedMoveTargetView { container, x, y });
                    }
                }
            }
        }
        if let Some(stash) = self.shared_stash.as_ref() {
            for (page_idx, page) in stash.pages.iter().enumerate() {
                if page.header.page_type != crate::domain::stash::SharedStashPageType::Normal {
                    continue;
                }
                let Some(kind) = container_kind_for_shared_page(page_idx) else {
                    continue;
                };
                for y in 0..10i32 {
                    for x in 0..10i32 {
                        if self.can_move_item_to(item_index, kind, x, y) {
                            targets.push(AllowedMoveTargetView {
                                container: kind,
                                x,
                                y,
                            });
                        }
                    }
                }
            }
        }
        for body_loc in 1..=12 {
            if self.can_move_item_to(item_index, ContainerKind::Equipment, body_loc, 0) {
                targets.push(AllowedMoveTargetView {
                    container: ContainerKind::Equipment,
                    x: body_loc,
                    y: 0,
                });
            }
        }
        for merc_container in [ContainerKind::MercEquipment, ContainerKind::MercReplaced] {
            for merc_loc in [1, 3, 4, 5] {
                if self.can_move_item_to(item_index, merc_container, merc_loc, 0) {
                    targets.push(AllowedMoveTargetView {
                        container: merc_container,
                        x: merc_loc,
                        y: 0,
                    });
                }
            }
        }
        let belt_err = if let Some((src_page, src_idx)) = decode_shared_stash_item_index(item_index)
        {
            self.validate_shared_item_to_character_target(
                src_page,
                src_idx,
                ContainerKind::Belt,
                0,
                0,
            )
            .err()
        } else {
            self.validate_move_target(item_index, ContainerKind::Belt, 0, 0)
                .err()
        };
        let belt_restricted_reason = match belt_err {
            Some(rej) if rej.raw_code == "belt_consumable_only" => Some(rej.message),
            _ => None,
        };
        (targets, belt_restricted_reason)
    }

    fn placement_fields_for_target(
        &self,
        target_container: ContainerKind,
        target: ItemContainer,
        x: i32,
        y: i32,
    ) -> (u8, u8, u8, u8, u8, Option<u8>, Option<String>, i32, i32) {
        let v3 = self.item_dialect == "d2r-v3";
        if matches!(
            target_container,
            ContainerKind::MercEquipment | ContainerKind::MercReplaced
        ) {
            (
                x as u8,
                0u8,
                0u8,
                if v3 { x as u8 } else { 1 },
                1u8,
                v3.then_some(0),
                merc::merc_slot_label(x).map(str::to_string),
                x,
                0,
            )
        } else {
            match target {
                ItemContainer::Inventory => (x as u8, y as u8, 0u8, 0u8, 0u8, Some(1u8), None, x, y),
                ItemContainer::Cube => (x as u8, y as u8, 3u8, 0u8, 0u8, Some(4u8), None, x, y),
                ItemContainer::Stash => (x as u8, y as u8, 4u8, 0u8, 0u8, Some(5u8), None, x, y),
                ItemContainer::Belt => (
                    (y * 4 + x) as u8,
                    0u8,
                    0u8,
                    0u8,
                    2u8,
                    v3.then_some(0),
                    None,
                    x,
                    y,
                ),
                ItemContainer::Equipment => (
                    if v3 { x as u8 } else { 0 },
                    0u8,
                    0u8,
                    x as u8,
                    1u8,
                    v3.then_some(0),
                    equipment_slot_label(x).map(str::to_string),
                    0,
                    0,
                ),
                ItemContainer::Unknown => (x as u8, y as u8, 0u8, 0u8, 0u8, None, None, x, y),
            }
        }
    }

    fn push_cursor_item(&mut self, item: Item) -> i32 {
        let cursor_idx = self.item_cards.len() as i32;
        let card = build_item_card(
            cursor_idx,
            &item,
            self.char_level,
            &[],
            ContainerKind::Cursor,
            None,
            0,
            0,
        );
        self.player_items_with_container
            .push((item, ItemContainer::Inventory));
        self.item_cards.push(card);
        self.selected_move_item_index = Some(cursor_idx);
        cursor_idx
    }

    fn apply_move_item(
        &mut self,
        item_index: i32,
        target_container: ContainerKind,
        x: i32,
        y: i32,
    ) -> Result<(), ActionRejection> {
        if self.is_noop_same_cell_move(item_index, target_container, x, y) {
            if self.selected_move_item_index == Some(item_index) {
                self.selected_move_item_index = None;
            }
            return Ok(());
        }

        let src_shared = decode_shared_stash_item_index(item_index);
        let dst_shared = shared_stash_page_index(target_container);

        // Case 1: Shared Stash -> Shared Stash (same or cross tab, with 1-for-1 swap to Cursor).
        if let (Some((src_page, src_idx)), Some(dst_page)) = (src_shared, dst_shared) {
            if self
                .active_item_draft
                .as_ref()
                .is_some_and(|d| d.item_index == item_index)
            {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "forge_draft_active_on_move_item",
                    "Apply or discard the active Item Forge draft on this item before moving it.",
                )
                .with_target(format!("item_{item_index}"))
                .with_recovery(SuggestedRecovery::SuggestUndo));
            }
            let maybe_disp = self.validate_shared_stash_target(item_index, dst_page, x, y)?;
            let stash = self.shared_stash.as_mut().ok_or_else(|| {
                ActionRejection::new(
                    RejectionCode::RejectionUnknown,
                    "no_shared_stash",
                    "No shared stash is currently loaded.",
                )
            })?;
            let src_item = stash.remove_item(src_page, src_idx).map_err(|msg| {
                ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "shared_remove_failed",
                    msg,
                )
            })?;
            let displaced_item = if let Some(raw_disp_idx) = maybe_disp {
                let adj_disp = if src_page == dst_page && raw_disp_idx > src_idx {
                    raw_disp_idx - 1
                } else {
                    raw_disp_idx
                };
                Some(stash.remove_item(dst_page, adj_disp).map_err(|msg| {
                    ActionRejection::new(
                        RejectionCode::RejectionInvalidPlacement,
                        "shared_swap_remove_failed",
                        msg,
                    )
                })?)
            } else {
                None
            };
            stash
                .insert_item(dst_page, src_item, Some((x as u8, y as u8)))
                .map_err(|msg| {
                    ActionRejection::new(
                        RejectionCode::RejectionInvalidPlacement,
                        "shared_insert_failed",
                        msg,
                    )
                })?;
            self.shared_stash_dirty = true;
            if let Some(disp) = displaced_item {
                self.push_cursor_item(disp);
                self.has_item_edits = true;
                self.dirty = true;
            } else {
                self.selected_move_item_index = None;
            }
            return Ok(());
        }

        // Case 2: Character -> Shared Stash (with 1-for-1 swap to Cursor).
        if let Some(dst_page) = dst_shared {
            let idx = self.validate_player_item_idx(item_index)?;
            if self
                .active_item_draft
                .as_ref()
                .is_some_and(|d| d.item_index == item_index)
            {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "forge_draft_active_on_move_item",
                    "Apply or discard the active Item Forge draft on this item before moving it.",
                )
                .with_target(format!("item_{item_index}"))
                .with_recovery(SuggestedRecovery::SuggestUndo));
            }
            if self.item_dialect == "d2r-v3" && self.is_worn_belt(idx) {
                self.validate_belt_rows_within_capacity(i32::from(DEFAULT_BELT_ROWS))?;
            }
            let maybe_disp = self.validate_shared_stash_target(item_index, dst_page, x, y)?;
            let src_item = self.player_items_with_container[idx].0.clone();
            let stash = self.shared_stash.as_mut().ok_or_else(|| {
                ActionRejection::new(
                    RejectionCode::RejectionUnknown,
                    "no_shared_stash",
                    "No shared stash is currently loaded.",
                )
            })?;
            let displaced_item = if let Some(disp_idx) = maybe_disp {
                Some(stash.remove_item(dst_page, disp_idx).map_err(|msg| {
                    ActionRejection::new(
                        RejectionCode::RejectionInvalidPlacement,
                        "shared_swap_remove_failed",
                        msg,
                    )
                })?)
            } else {
                None
            };
            if let Err(msg) = stash.insert_item(dst_page, src_item, Some((x as u8, y as u8))) {
                if let Some(disp) = displaced_item {
                    let _ = stash.insert_item(dst_page, disp, None);
                }
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "shared_insert_failed",
                    msg,
                ));
            }
            self.remove_player_items(|card| card.index == item_index);
            if let Some(disp) = displaced_item {
                self.push_cursor_item(disp);
            } else {
                self.selected_move_item_index = None;
            }
            self.has_item_edits = true;
            self.dirty = true;
            self.shared_stash_dirty = true;
            return Ok(());
        }

        // Case 3: Shared Stash -> Character container (with 1-for-1 swap to Cursor).
        if let Some((src_page, src_idx)) = src_shared {
            if target_container == ContainerKind::Shop {
                return self.dispose_item_by_index(item_index);
            }
            if self
                .active_item_draft
                .as_ref()
                .is_some_and(|d| d.item_index == item_index)
            {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "forge_draft_active_on_move_item",
                    "Apply or discard the active Item Forge draft on this item before moving it.",
                )
                .with_target(format!("item_{item_index}"))
                .with_recovery(SuggestedRecovery::SuggestUndo));
            }
            let (target, displaced_idx) = self.validate_shared_item_to_character_target(
                src_page,
                src_idx,
                target_container,
                x,
                y,
            )?;
            if let Some(disp) = displaced_idx {
                if self
                    .active_item_draft
                    .as_ref()
                    .is_some_and(|d| d.item_index == disp as i32)
                {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionInvalidPlacement,
                        "forge_draft_active_on_displaced_item",
                        "Apply or discard the active Item Forge draft on the target slot's item before displacing it.",
                    )
                    .with_target(format!("item_{disp}"))
                    .with_recovery(SuggestedRecovery::SuggestUndo));
                }
            }
            let stash = self.shared_stash.as_mut().ok_or_else(|| {
                ActionRejection::new(
                    RejectionCode::RejectionUnknown,
                    "no_shared_stash",
                    "No shared stash is currently loaded.",
                )
            })?;
            let mut src_item = stash.remove_item(src_page, src_idx).map_err(|msg| {
                ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "shared_remove_failed",
                    msg,
                )
            })?;
            let target_kind = if matches!(
                target_container,
                ContainerKind::TempInventory
                    | ContainerKind::MercEquipment
                    | ContainerKind::MercReplaced
            ) {
                target_container
            } else {
                ContainerKind::from_item_container(target)
            };
            let (raw_x, raw_y, page, location, mode, stored_in, new_slot_label, card_x, card_y) =
                self.placement_fields_for_target(target_container, target, x, y);
            set_item_placement(&mut src_item, raw_x, raw_y, page, location, mode, stored_in);
            let new_idx = self.item_cards.len() as i32;
            let card = build_item_card(
                new_idx,
                &src_item,
                self.char_level,
                &[],
                target_kind,
                new_slot_label,
                card_x,
                card_y,
            );
            self.player_items_with_container.push((src_item, target));
            self.item_cards.push(card);
            self.has_item_edits = true;
            self.dirty = true;
            self.shared_stash_dirty = true;
            if let Some(disp) = displaced_idx {
                self.item_cards[disp].container = ContainerKind::Cursor;
                self.item_cards[disp].slot_label = None;
                self.selected_move_item_index = Some(disp as i32);
            } else {
                self.selected_move_item_index = None;
            }
            return Ok(());
        }

        // Case 4: Character -> Character (existing behavior).
        if target_container == ContainerKind::Shop {
            return self.dispose_item_by_index(item_index);
        }
        let (idx, target, displaced_idx) =
            self.validate_move_target(item_index, target_container, x, y)?;
        let target_kind = if matches!(
            target_container,
            ContainerKind::TempInventory
                | ContainerKind::MercEquipment
                | ContainerKind::MercReplaced
        ) {
            target_container
        } else {
            ContainerKind::from_item_container(target)
        };

        let (raw_x, raw_y, page, location, mode, stored_in, new_slot_label, card_x, card_y) =
            self.placement_fields_for_target(target_container, target, x, y);

        let (item, container_slot) = &mut self.player_items_with_container[idx];
        set_item_placement(item, raw_x, raw_y, page, location, mode, stored_in);
        *container_slot = target;

        let card = &mut self.item_cards[idx];
        card.container = target_kind;
        card.slot_label = new_slot_label;
        card.x = card_x;
        card.y = card_y;

        self.has_item_edits = true;
        self.dirty = true;
        if let Some(disp) = displaced_idx {
            self.item_cards[disp].container = ContainerKind::Cursor;
            self.item_cards[disp].slot_label = None;
            self.selected_move_item_index = Some(disp as i32);
        } else {
            self.selected_move_item_index = None;
        }
        Ok(())
    }

    fn is_worn_belt(&self, index: usize) -> bool {
        self.item_cards[index].container == ContainerKind::Equipment
            && i32::from(self.player_items_with_container[index].0.location) == WAIST_SLOT
    }

    fn belt_grid_rows(&self) -> i32 {
        if self.item_dialect != "d2r-v3" {
            return 4;
        }
        self.item_cards
            .iter()
            .enumerate()
            .find(|(index, _)| self.is_worn_belt(*index))
            .map_or(i32::from(DEFAULT_BELT_ROWS), |(_, card)| belt_rows_for_code(&card.code))
    }

    /// Enforces only that occupied belt rows stay within `0..max_rows` (`y < max_rows`)
    /// when removing or replacing the equipped waist belt.
    ///
    /// Does NOT enforce bottom-filled columns or auto-compact upper rows on manual
    /// move/delete: in-game D2R allows floating belt consumables (`y > 0` with empty
    /// lower rows) and shifts upper rows downward only when a potion is consumed/used.
    fn validate_belt_rows_within_capacity(&self, max_rows: i32) -> Result<(), ActionRejection> {
        if self
            .item_cards
            .iter()
            .any(|card| card.container == ContainerKind::Belt && card.y >= max_rows)
        {
            return Err(ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "belt_capacity_occupied",
                format!("Clear occupied cells above the first {max_rows} belt rows before changing the equipped belt."),
            )
            .with_target("belt")
            .with_recovery(SuggestedRecovery::SuggestClearSlot));
        }
        Ok(())
    }

    fn container_grid_dims(&self, container_kind: ContainerKind) -> Option<(i32, i32)> {
        match container_kind {
            ContainerKind::Inventory => Some((10, 4)),
            ContainerKind::Stash => Some((10, 10)),
            ContainerKind::SharedStash1
            | ContainerKind::SharedStash2
            | ContainerKind::SharedStash3
            | ContainerKind::SharedStash4
            | ContainerKind::SharedStash5 => Some((10, 10)),
            ContainerKind::Cube => Some((3, 4)),
            ContainerKind::TempInventory => Some((9, 4)),
            ContainerKind::Belt => Some((4, self.belt_grid_rows())),
            _ => None,
        }
    }

    fn find_compatible_slot(
        &self,
        item_index: i32,
        container: ContainerKind,
        slots: &[i32],
        fallback_code: &str,
        fallback_message: &str,
    ) -> Result<(i32, i32), ActionRejection> {
        let mut first_empty = None;
        let mut first_swap = None;
        let mut last_err = None;
        for &slot_loc in slots {
            let res = if let Some((src_page, src_idx)) = decode_shared_stash_item_index(item_index) {
                self.validate_shared_item_to_character_target(
                    src_page,
                    src_idx,
                    container,
                    slot_loc,
                    0,
                )
            } else {
                self.validate_move_target(item_index, container, slot_loc, 0)
                    .map(|(_, t, d)| (t, d))
            };
            match res {
                Ok((_, None)) => {
                    first_empty = Some((slot_loc, 0));
                    break;
                }
                Ok((_, Some(_))) if first_swap.is_none() => {
                    first_swap = Some((slot_loc, 0));
                }
                Err(e) => {
                    if last_err.is_none() || e.raw_code == merc::FRENZY_WEAPON_REJECTION {
                        last_err = Some(e);
                    }
                }
                _ => {}
            }
        }
        first_empty.or(first_swap).ok_or_else(|| {
            last_err.unwrap_or_else(|| {
                ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    fallback_code,
                    fallback_message,
                )
            })
        })
    }

    fn apply_quick_move_item(
        &mut self,
        item_index: i32,
        target_container: ContainerKind,
    ) -> Result<(), ActionRejection> {
        let (width, height, src_container) =
            if let Some((src_page, src_idx)) = decode_shared_stash_item_index(item_index) {
                if self
                    .active_item_draft
                    .as_ref()
                    .is_some_and(|d| d.item_index == item_index)
                {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionInvalidPlacement,
                        "forge_draft_active_on_move_item",
                        "Apply or discard the active Item Forge draft on this item before moving it.",
                    )
                    .with_target(format!("item_{item_index}"))
                    .with_recovery(SuggestedRecovery::SuggestUndo));
                }
                let item = self
                    .shared_stash
                    .as_ref()
                    .and_then(|s| s.tab_items(src_page))
                    .and_then(|items| items.get(src_idx))
                    .ok_or_else(|| {
                        ActionRejection::new(
                            RejectionCode::RejectionUnknown,
                            "item_not_found",
                            format!("Shared stash item index {item_index} was not found."),
                        )
                        .with_target(format!("item_{item_index}"))
                    })?;
                let (w, h) = crate::domain::stash::item_footprint(&item.code);
                let kind = container_kind_for_shared_page(src_page).unwrap_or(ContainerKind::Stash);
                (i32::from(w.max(1)), i32::from(h.max(1)), kind)
            } else {
                let idx = usize::try_from(item_index)
                    .ok()
                    .filter(|&i| i < self.player_items_with_container.len())
                    .ok_or_else(|| {
                        ActionRejection::new(
                            RejectionCode::RejectionUnknown,
                            "item_not_found",
                            format!("Item index {item_index} was not found in the player stream."),
                        )
                        .with_target(format!("item_{item_index}"))
                    })?;
                if self
                    .active_item_draft
                    .as_ref()
                    .is_some_and(|d| d.item_index == item_index)
                {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionInvalidPlacement,
                        "forge_draft_active_on_move_item",
                        "Apply or discard the active Item Forge draft on this item before moving it.",
                    )
                    .with_target(format!("item_{item_index}"))
                    .with_recovery(SuggestedRecovery::SuggestUndo));
                }
                let card = &self.item_cards[idx];
                (card.width.max(1), card.height.max(1), card.container)
            };

        if src_container == target_container && self.selected_move_item_index == Some(item_index) {
            self.selected_move_item_index = None;
            return Ok(());
        }

        let (x, y) = if let Some(dst_page) = shared_stash_page_index(target_container) {
            let stash = self.shared_stash.as_ref().ok_or_else(|| {
                ActionRejection::new(
                    RejectionCode::RejectionUnknown,
                    "no_shared_stash",
                    "No shared stash is currently loaded.",
                )
            })?;
            let (fx, fy) = stash
                .find_free_slot(dst_page, width as u8, height as u8)
                .map_err(|msg| {
                    ActionRejection::new(
                        RejectionCode::RejectionInvalidPlacement,
                        "invalid_shared_page",
                        msg,
                    )
                })?
                .ok_or_else(|| {
                    ActionRejection::new(
                        RejectionCode::RejectionInventoryFull,
                        "no_free_slot",
                        format!(
                            "Shared stash tab {} (10x10) has no free space for this item.",
                            dst_page + 1
                        ),
                    )
                    .with_target(target_container.as_label())
                    .with_recovery(SuggestedRecovery::SuggestClearSlot)
                })?;
            (i32::from(fx), i32::from(fy))
        } else {
            match target_container {
                ContainerKind::Equipment => {
                    const EQUIP_SLOTS: [i32; 12] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
                    self.find_compatible_slot(
                        item_index,
                        ContainerKind::Equipment,
                        &EQUIP_SLOTS,
                        "invalid_equipment_slot",
                        "No compatible equipment slot found for this item.",
                    )?
                }
                ContainerKind::MercEquipment => {
                    const MERC_SLOTS: [i32; 4] = [1, 3, 4, 5];
                    self.find_compatible_slot(
                        item_index,
                        ContainerKind::MercEquipment,
                        &MERC_SLOTS,
                        "merc_weapon_incompatible_with_act",
                        "No compatible mercenary slot found for this item.",
                    )?
                }
                ContainerKind::Inventory
                | ContainerKind::Stash
                | ContainerKind::Cube
                | ContainerKind::TempInventory
                | ContainerKind::Belt => {
                    let (max_w, max_h) = self.container_grid_dims(target_container).unwrap_or((10, 4));
                    let (req_w, req_h) = if target_container == ContainerKind::Belt {
                        if let Some((sp, si)) = decode_shared_stash_item_index(item_index) {
                            self.validate_shared_item_to_character_target(
                                sp,
                                si,
                                ContainerKind::Belt,
                                0,
                                0,
                            )?;
                        } else {
                            self.validate_move_target(item_index, ContainerKind::Belt, 0, 0)?;
                        }
                        (1, 1)
                    } else {
                        (width, height)
                    };
                    self.find_free_grid_slot(target_container, max_w, max_h, req_w, req_h)
                        .ok_or_else(|| {
                            ActionRejection::new(
                                RejectionCode::RejectionInventoryFull,
                                "no_free_slot",
                                format!(
                                    "{} ({}x{}) has no free space for this item.",
                                    target_container.as_label(),
                                    max_w,
                                    max_h
                                ),
                            )
                            .with_target(target_container.as_label())
                            .with_recovery(SuggestedRecovery::SuggestClearSlot)
                        })?
                }
                other => {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionInvalidPlacement,
                        "invalid_target_container",
                        format!("Quick move to '{}' is not supported.", other.as_label()),
                    )
                    .with_target(other.as_label()));
                }
            }
        };

        self.apply_move_item(item_index, target_container, x, y)
    }

    fn apply_duplicate_item(&mut self, item_index: i32) -> Result<(), ActionRejection> {
        if self.selected_move_item_index.is_some() {
            return Err(ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "already_holding_item",
                "Place or release the currently held item before duplicating.",
            )
            .with_target("cursor"));
        }
        if self
            .active_item_draft
            .as_ref()
            .is_some_and(|draft| draft.item_index == item_index)
        {
            return Err(ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "forge_draft_active_on_duplicate_item",
                "Save or discard the active Item Forge draft before duplicating this item.",
            )
            .with_target(format!("item_{item_index}"))
            .with_recovery(SuggestedRecovery::SuggestUndo));
        }
        if let Some((src_page, src_idx)) = decode_shared_stash_item_index(item_index) {
            let mut occupied_ids = if self.item_dialect == "d2r-v3" {
                self.occupied_saved_item_ids()
            } else {
                BTreeSet::new()
            };
            let stash = self.shared_stash.as_mut().ok_or_else(|| {
                ActionRejection::new(
                    RejectionCode::RejectionUnknown,
                    "no_shared_stash",
                    "No shared stash is currently loaded.",
                )
            })?;
            let mut cloned_item = stash
                .tab_items(src_page)
                .and_then(|items| items.get(src_idx))
                .cloned()
                .ok_or_else(|| {
                    ActionRejection::new(
                        RejectionCode::RejectionUnknown,
                        "item_not_found",
                        format!("Shared stash item index {item_index} was not found."),
                    )
                    .with_target(format!("item_{item_index}"))
                })?;
            let (w, h) = crate::domain::stash::item_footprint(&cloned_item.code);
            let free_slot = stash
                .find_free_slot(src_page, w.max(1), h.max(1))
                .map_err(|msg| {
                    ActionRejection::new(
                        RejectionCode::RejectionInvalidPlacement,
                        "invalid_shared_page",
                        msg,
                    )
                })?;
            let Some((fx, fy)) = free_slot else {
                let target_label = container_kind_for_shared_page(src_page)
                    .unwrap_or(ContainerKind::Stash)
                    .as_label();
                return Err(ActionRejection::new(
                    RejectionCode::RejectionInventoryFull,
                    "no_free_slot",
                    format!(
                        "No free space in Shared {} to duplicate this item.",
                        src_page + 1
                    ),
                )
                .with_target(target_label)
                .with_recovery(SuggestedRecovery::SuggestClearSlot));
            };
            if self.item_dialect == "d2r-v3" {
                assign_free_saved_item_tree_ids(&mut cloned_item, &mut occupied_ids);
            }
            stash
                .insert_item(src_page, cloned_item, Some((fx, fy)))
                .map_err(|msg| {
                    ActionRejection::new(
                        RejectionCode::RejectionInvalidPlacement,
                        "shared_insert_failed",
                        msg,
                    )
                })?;
            self.shared_stash_dirty = true;
            return Ok(());
        }
        let idx = usize::try_from(item_index)
            .ok()
            .filter(|&i| i < self.player_items_with_container.len())
            .ok_or_else(|| {
                ActionRejection::new(
                    RejectionCode::RejectionUnknown,
                    "item_not_found",
                    format!("Item index {item_index} was not found in the player stream."),
                )
                .with_target(format!("item_{item_index}"))
            })?;
        let source_container =
            self.effective_container_kind(idx, self.player_items_with_container[idx].1);
        if matches!(
            source_container,
            ContainerKind::Cursor | ContainerKind::MercReplaced
        ) {
            return Err(ActionRejection::new(
                RejectionCode::RejectionInvalidPlacement,
                "invalid_duplicate_source_container",
                "Items in Cursor or Replaced Mercenary Staging cannot be duplicated directly.",
            )
            .with_target(format!("item_{item_index}")));
        }
        let (width, height) = {
            let card = &self.item_cards[idx];
            (card.width.max(1), card.height.max(1))
        };

        let candidates = [
            (ContainerKind::Inventory, ItemContainer::Inventory, 0u8, Some(1u8)),
            (ContainerKind::Stash, ItemContainer::Stash, 4u8, Some(5u8)),
            (ContainerKind::TempInventory, ItemContainer::Unknown, 0u8, None),
        ];
        let placement = candidates.into_iter().find_map(|(kind, enum_val, page, stored_in)| {
            let (mw, mh) = self.container_grid_dims(kind)?;
            self.find_free_grid_slot(kind, mw, mh, width, height)
                .map(|(x, y)| (kind, enum_val, page, stored_in, x, y))
        });

        let Some((dest_kind, dest_enum, page, stored_in, x, y)) = placement else {
            return Err(ActionRejection::new(
                RejectionCode::RejectionInventoryFull,
                "no_free_slot",
                "No free space in Inventory, Stash, or Temp Inventory to duplicate this item.",
            )
            .with_target("inventory")
            .with_recovery(SuggestedRecovery::SuggestClearSlot));
        };

        let (mut cloned_item, _) = self.player_items_with_container[idx].clone();
        if self.item_dialect == "d2r-v3" {
            assign_free_saved_item_tree_ids(&mut cloned_item, &mut self.occupied_saved_item_ids());
        }
        set_item_placement(&mut cloned_item, x as u8, y as u8, page, 0, 0, stored_in);

        let mut cloned_card = self.item_cards[idx].clone();
        cloned_card.index = self.item_cards.len() as i32;
        cloned_card.container = dest_kind;
        cloned_card.slot_label = None;
        cloned_card.x = x;
        cloned_card.y = y;

        let cloned_idx = cloned_card.index;
        self.player_items_with_container.push((cloned_item, dest_enum));
        self.item_cards.push(cloned_card);
        self.has_item_edits = true;
        self.dirty = true;
        self.selected_move_item_index = Some(cloned_idx);
        Ok(())
    }

    fn find_free_grid_slot(
        &self,
        container_kind: ContainerKind,
        max_w: i32,
        max_h: i32,
        w: i32,
        h: i32,
    ) -> Option<(i32, i32)> {
        for y in 0..=(max_h - h).max(-1) {
            for x in 0..=(max_w - w).max(-1) {
                let overlaps = self.item_cards.iter().any(|other| {
                    if other.container != container_kind {
                        return false;
                    }
                    let ow = other.width.max(1);
                    let oh = other.height.max(1);
                    x < other.x + ow && x + w > other.x && y < other.y + oh && y + h > other.y
                });
                if !overlaps {
                    return Some((x, y));
                }
            }
        }
        None
    }

    fn apply_spawn_shop_item(
        &mut self,
        catalog_id: &str,
        target_container: ShopSpawnTarget,
    ) -> Result<(), ActionRejection> {
        let alpha = self.item_dialect == "alpha";
        let item = if self.item_dialect == "d2r-v3" {
            manufacture::build_v3_shop_item_by_id(catalog_id)?
        } else {
            build_shop_item_by_id(catalog_id, alpha).ok_or_else(|| {
                ActionRejection::new(
                    RejectionCode::RejectionShopSpawnFailed,
                    "shop_item_not_found",
                    format!("Shop catalog item '{catalog_id}' was not found."),
                )
                .with_target(catalog_id)
            })?
        };
        self.insert_spawned_item(item, target_container, catalog_id)
    }

    fn next_reroll_seed(&mut self) -> u64 {
        self.shop_reroll_counter = self.shop_reroll_counter.wrapping_add(1);
        0x2026_1126_0000_u64
            .wrapping_add(self.shop_reroll_counter.wrapping_mul(0x9E37_79B9_7F4A_7C15))
    }

    fn spawn_prefetch_for_quality(&mut self, quality: ItemQualityKind, min_lvl: i32, max_lvl: i32) {
        let should_spawn = self
            .shop_reroll_prefetch
            .lock()
            .map(|mut map| {
                map.retain(|&(q, lo, hi), _| q != quality || (lo == min_lvl && hi == max_lvl));
                map.get(&(quality, min_lvl, max_lvl))
                    .map_or(0, VecDeque::len)
                    < 2
            })
            .unwrap_or(false);
        if !should_spawn {
            return;
        }
        let prefetch_seed = self.next_reroll_seed();
        let cache = Arc::clone(&self.shop_reroll_prefetch);
        std::thread::spawn(move || {
            let batch = manufacture::roll_shop_offers_for_quality(
                prefetch_seed,
                min_lvl,
                max_lvl,
                quality,
            );
            if let Ok(mut map) = cache.lock() {
                let q = map.entry((quality, min_lvl, max_lvl)).or_default();
                if q.len() < 2 {
                    q.push_back(batch);
                }
            }
        });
    }

    fn take_or_roll_shop_quality(
        &mut self,
        quality: ItemQualityKind,
        min_lvl: i32,
        max_lvl: i32,
    ) -> Vec<(ShopRolledOfferView, Item)> {
        let cached = self
            .shop_reroll_prefetch
            .lock()
            .ok()
            .and_then(|mut map| map.get_mut(&(quality, min_lvl, max_lvl)).and_then(VecDeque::pop_front));
        let batch = match cached {
            Some(ready) => ready,
            None => {
                let seed = self.next_reroll_seed();
                manufacture::roll_shop_offers_for_quality(seed, min_lvl, max_lvl, quality)
            }
        };
        self.spawn_prefetch_for_quality(quality, min_lvl, max_lvl);
        batch
    }

    fn apply_reroll_shop(
        &mut self,
        ilvl_min: i32,
        ilvl_max: i32,
        quality: Option<ItemQualityKind>,
    ) -> Result<(), ActionRejection> {
        if self.item_dialect != "d2r-v3" {
            return Err(ActionRejection::new(
                RejectionCode::RejectionShopSpawnFailed,
                "shop_reroll_requires_v3",
                format!(
                    "Shop reroll requires a d2r-v3 session (active dialect '{}').",
                    self.item_dialect
                ),
            )
            .with_target("shop"));
        }
        let min_lvl = ilvl_min.clamp(1, 99);
        let max_lvl = ilvl_max.clamp(min_lvl, 99);
        self.shop_ilvl_min = min_lvl;
        self.shop_ilvl_max = max_lvl;

        match quality {
            Some(q) => {
                if !ItemQualityKind::SHOP_ROLL_QUALITIES.contains(&q) {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionShopSpawnFailed,
                        "shop_reroll_quality_unsupported",
                        "Reroll is only supported for Magic, Rare, Crafted, and Unique tabs.",
                    )
                    .with_target("shop"));
                }
                let next_batch = self.take_or_roll_shop_quality(q, min_lvl, max_lvl);
                self.shop_rolled_offers.retain(|(o, _)| o.quality != q);
                self.shop_rolled_offers.extend(next_batch);
            }
            None => {
                let mut all = Vec::new();
                for q in ItemQualityKind::SHOP_ROLL_QUALITIES {
                    all.extend(self.take_or_roll_shop_quality(q, min_lvl, max_lvl));
                }
                self.shop_rolled_offers = all;
            }
        }
        Ok(())
    }

    fn apply_buy_rolled_shop_item(
        &mut self,
        offer_id: &str,
        target_container: ShopSpawnTarget,
    ) -> Result<(), ActionRejection> {
        let (offer, item) = self
            .shop_rolled_offers
            .iter()
            .find(|(o, _)| o.offer_id == offer_id)
            .cloned()
            .ok_or_else(|| {
                ActionRejection::new(
                    RejectionCode::RejectionShopSpawnFailed,
                    "shop_offer_not_found",
                    format!("Rolled shop offer '{offer_id}' was not found."),
                )
                .with_target(offer_id)
            })?;
        self.insert_spawned_item(item, target_container, &offer.code)
    }

    fn apply_manufacture_item(
        &mut self,
        spec: &ManufactureItemSpec,
        target_container: ShopSpawnTarget,
    ) -> Result<(), ActionRejection> {
        let target = if spec.code.trim().is_empty() {
            "manufacture"
        } else {
            spec.code.trim()
        };
        if self.item_dialect != "d2r-v3" {
            return Err(ActionRejection::new(
                RejectionCode::RejectionShopSpawnFailed,
                "manufacture_requires_v3",
                format!(
                    "Source-free item manufacturing requires a d2r-v3 session (active dialect '{}').",
                    self.item_dialect
                ),
            )
            .with_target(target));
        }
        let seed = 0x2026_0000u32.wrapping_add(self.item_cards.len() as u32);
        let item = manufacture::manufacture_v3_item(spec, seed)?;
        self.insert_spawned_item(item, target_container, target)
    }

    fn occupied_saved_item_ids(&self) -> BTreeSet<u32> {
        let mut occupied = BTreeSet::new();
        for (item, _) in &self.player_items_with_container {
            collect_saved_item_ids(item, &mut occupied);
        }
        occupied
    }

    fn insert_spawned_item(
        &mut self,
        mut item: Item,
        target_container: ShopSpawnTarget,
        target_label: &str,
    ) -> Result<(), ActionRejection> {
        let alpha = self.item_dialect == "alpha";
        let (w, h) = get_item_size(item.code.trim());
        let width = i32::from(w.max(1));
        let height = i32::from(h.max(1));

        let (dest_kind, dest_enum, raw_page, x, y) = match target_container {
            ShopSpawnTarget::SpawnInventory => {
                let (x, y) = self
                    .find_free_grid_slot(ContainerKind::Inventory, 10, 4, width, height)
                    .ok_or_else(|| {
                        ActionRejection::new(
                            RejectionCode::RejectionInventoryFull,
                            "no_free_slot",
                            "Inventory (10x4) has no free space for this item.",
                        )
                        .with_target("inventory")
                        .with_recovery(SuggestedRecovery::SuggestClearSlot)
                    })?;
                (ContainerKind::Inventory, ItemContainer::Inventory, 0u8, x as u8, y as u8)
            }
            ShopSpawnTarget::SpawnTempInventory => {
                let (x, y) = self
                    .find_free_grid_slot(ContainerKind::TempInventory, 9, 4, width, height)
                    .ok_or_else(|| {
                        ActionRejection::new(
                            RejectionCode::RejectionInventoryFull,
                            "no_free_slot",
                            "Temp Inventory (9x4) has no free space for this item.",
                        )
                        .with_target("temp_inventory")
                        .with_recovery(SuggestedRecovery::SuggestClearSlot)
                    })?;
                (ContainerKind::TempInventory, ItemContainer::Unknown, 0u8, x as u8, y as u8)
            }
            ShopSpawnTarget::SpawnAuto => {
                if let Some((x, y)) =
                    self.find_free_grid_slot(ContainerKind::Inventory, 10, 4, width, height)
                {
                    (ContainerKind::Inventory, ItemContainer::Inventory, 0u8, x as u8, y as u8)
                } else if let Some((x, y)) =
                    self.find_free_grid_slot(ContainerKind::TempInventory, 9, 4, width, height)
                {
                    (ContainerKind::TempInventory, ItemContainer::Unknown, 0u8, x as u8, y as u8)
                } else {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionInventoryFull,
                        "no_free_slot",
                        "Both Inventory (10x4) and Temp Inventory (9x4) are full.",
                    )
                    .with_target("all_inventory")
                    .with_recovery(SuggestedRecovery::SuggestClearSlot));
                }
            }
        };

        let is_v3 = self.item_dialect == "d2r-v3";
        if is_v3 {
            if item.header.id.is_some() {
                let mut occupied_ids = self.occupied_saved_item_ids();
                for child in &item.socketed_items {
                    collect_saved_item_ids(child, &mut occupied_ids);
                }
                assign_free_saved_item_id(&mut item, &mut occupied_ids);
            }
            let aux = item
                .body
                .d2r_v3_auxiliary
                .get_or_insert_with(Default::default);
            aux.save_version = self.save_version.max(0) as u32;
            aux.stored_in = Some(1);
            aux.alignment_padding = None;
        }
        set_item_placement(&mut item, x, y, raw_page, 0, 0, is_v3.then_some(1));
        sync_item_legacy_mirrors(&mut item);

        let huffman = HuffmanTree::new();
        let mut canonical = if is_v3 {
            item.to_bits_d2r_v3(&huffman).map_err(|e| {
                ActionRejection::new(
                    RejectionCode::RejectionShopSpawnFailed,
                    "shop_serialize_failed",
                    format!(
                        "Failed to serialize spawned d2r-v3 item '{target_label}': {e}"
                    ),
                )
                .with_target(target_label)
            })?;
            item
        } else {
            let bytes = item.to_bytes(0, &huffman, alpha).map_err(|e| {
                ActionRejection::new(
                    RejectionCode::RejectionShopSpawnFailed,
                    "shop_serialize_failed",
                    format!("Failed to serialize spawned item '{target_label}': {e}"),
                )
                .with_target(target_label)
            })?;
            Item::from_bytes_with_hint(&bytes, &huffman, alpha, Some(item.code.trim())).map_err(
                |e| {
                    ActionRejection::new(
                        RejectionCode::RejectionShopSpawnFailed,
                        "shop_roundtrip_failed",
                        format!("Failed to roundtrip spawned item '{target_label}': {e}"),
                    )
                    .with_target(target_label)
                },
            )?
        };
        set_item_placement(&mut canonical, x, y, raw_page, 0, 0, is_v3.then_some(1));
        sync_item_legacy_mirrors(&mut canonical);

        let new_idx = self.item_cards.len();
        let card = build_item_card(
            new_idx as i32,
            &canonical,
            self.char_level,
            &[],
            dest_kind,
            None,
            i32::from(canonical.x),
            i32::from(canonical.y),
        );

        self.player_items_with_container.push((canonical, dest_enum));
        self.item_cards.push(card);
        self.selected_move_item_index = None;
        self.has_item_edits = true;
        self.dirty = true;
        Ok(())
    }

    /// Places a reconstructed external item (e.g., from an `ortho://` deep-link)
    /// into Temp Inventory (`9x4`), recording an undo snapshot on success.
    pub fn stage_item_into_temp_inventory(&mut self, mut item: Item) -> Result<(), ActionRejection> {
        let (w, h) = get_item_size(item.code.trim());
        let width = i32::from(w.max(1));
        let height = i32::from(h.max(1));

        let (x, y) = self
            .find_free_grid_slot(ContainerKind::TempInventory, 9, 4, width, height)
            .ok_or_else(|| {
                ActionRejection::new(
                    RejectionCode::RejectionInventoryFull,
                    "no_free_slot",
                    "Temp Inventory (9x4) has no free space for this item.",
                )
                .with_target("temp_inventory")
                .with_recovery(SuggestedRecovery::SuggestClearSlot)
            })?;

        let pre_snapshot = self.capture_snapshot();

        let is_v3 = self.item_dialect == "d2r-v3";
        if is_v3 {
            if item.header.id.is_some() {
                let mut occupied_ids = self.occupied_saved_item_ids();
                for child in &item.socketed_items {
                    collect_saved_item_ids(child, &mut occupied_ids);
                }
                assign_free_saved_item_id(&mut item, &mut occupied_ids);
            }
            let aux = item
                .body
                .d2r_v3_auxiliary
                .get_or_insert_with(Default::default);
            aux.save_version = self.save_version.max(0) as u32;
            aux.stored_in = Some(1);
            aux.alignment_padding = None;
        }
        set_item_placement(&mut item, x as u8, y as u8, 0u8, 0, 0, is_v3.then_some(1));
        sync_item_legacy_mirrors(&mut item);

        let new_idx = self.item_cards.len();
        let card = build_item_card(
            new_idx as i32,
            &item,
            self.char_level,
            &[],
            ContainerKind::TempInventory,
            None,
            i32::from(item.x),
            i32::from(item.y),
        );

        self.player_items_with_container
            .push((item, ItemContainer::Unknown));
        self.item_cards.push(card);
        self.selected_move_item_index = None;
        self.has_item_edits = true;
        self.dirty = true;
        self.undo_stack.push(pre_snapshot);
        self.redo_stack.clear();
        self.revision = self.revision.saturating_add(1);
        Ok(())
    }

    fn apply_character_edit(
        &mut self,
        patch: impl FnOnce(&mut CharacterMutationContract) -> Result<(), String>,
    ) -> Result<(), ActionRejection> {
        let mut next_edits = self.char_edits.clone();
        patch(&mut next_edits).map_err(|message| {
            ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "invalid_character_mutation",
                message,
            )
            .with_target("character_field")
            .with_recovery(SuggestedRecovery::SuggestAdjustValue)
        })?;
        let alpha = self.save_version == 105;
        let snapshot = crate::domain::contracts::CharacterSnapshot {
            level: self.attributes.actual_value(12, alpha).unwrap_or(1).clamp(1, 99) as u8,
            experience: self.attributes.raw_value(13).unwrap_or(0),
            strength: self.attributes.actual_value(0, alpha).unwrap_or(1).max(0) as u32,
            energy: self.attributes.actual_value(1, alpha).unwrap_or(1).max(0) as u32,
            dexterity: self.attributes.actual_value(2, alpha).unwrap_or(1).max(0) as u32,
            vitality: self.attributes.actual_value(3, alpha).unwrap_or(1).max(0) as u32,
            stat_points: self.attributes.actual_value(4, alpha).unwrap_or(0).max(0) as u32,
            gold_character: self.attributes.actual_value(14, alpha).unwrap_or(0).max(0) as u32,
            gold_stash: self.attributes.actual_value(15, alpha).unwrap_or(0).max(0) as u32,
        };
        let evaluated =
            crate::domain::contracts::CharacterBoundaryValidator::validate_mutation(&snapshot, &next_edits)
                .map_err(|e| {
                    ActionRejection::new(
                        RejectionCode::RejectionStatOutOfRange,
                        "invalid_character_mutation",
                        e.to_string(),
                    )
                    .with_target("character_field")
                    .with_recovery(SuggestedRecovery::SuggestAdjustValue)
                })?;

        use crate::domain::stats::attribute::char_stat_save_add;
        if next_edits.level.is_some() {
            self.attributes
                .set_value(12, i32::from(evaluated.level), char_stat_save_add(12, alpha));
            self.char_level = evaluated.level;
        }
        if next_edits.strength.is_some() {
            self.attributes
                .set_value(0, evaluated.strength as i32, char_stat_save_add(0, alpha));
        }
        if next_edits.energy.is_some() {
            self.attributes
                .set_value(1, evaluated.energy as i32, char_stat_save_add(1, alpha));
        }
        if next_edits.dexterity.is_some() {
            self.attributes
                .set_value(2, evaluated.dexterity as i32, char_stat_save_add(2, alpha));
        }
        if next_edits.vitality.is_some() {
            self.attributes
                .set_value(3, evaluated.vitality as i32, char_stat_save_add(3, alpha));
        }
        if next_edits.stat_points.is_some() {
            self.attributes
                .set_value(4, evaluated.stat_points as i32, char_stat_save_add(4, alpha));
        }
        if next_edits.experience.is_some() {
            self.attributes
                .set_value(13, evaluated.experience as i32, char_stat_save_add(13, alpha));
            self.experience = evaluated.experience;
        }
        if next_edits.gold_character.is_some() {
            self.attributes
                .set_value(14, evaluated.gold_character as i32, char_stat_save_add(14, alpha));
        }
        if next_edits.gold_stash.is_some() {
            self.attributes
                .set_value(15, evaluated.gold_stash as i32, char_stat_save_add(15, alpha));
        }
        if let Some(ref name) = next_edits.name {
            self.char_name = name.clone();
        }
        self.char_edits = next_edits;
        self.has_char_edits = true;
        self.dirty = true;
        Ok(())
    }

    fn staged_item_export_reason(&self) -> Option<&'static str> {
        [
            (
                ContainerKind::Cursor,
                "Cannot export .d2s while a swapped item is held on the cursor. Place it in a slot or click Undo.",
            ),
            (
                ContainerKind::TempInventory,
                "Cannot export .d2s while items remain in Temp Inventory (9x4). Move them to a permanent container or clear Temp Inventory.",
            ),
            (
                ContainerKind::MercReplaced,
                "Cannot export .d2s while items remain in Replaced Mercenary Staging. Reclaim, restore, or clear them first.",
            ),
        ]
        .into_iter()
        .find_map(|(container, reason)| {
            self.item_cards
                .iter()
                .any(|card| card.container == container)
                .then_some(reason)
        })
    }
}

const WAIST_SLOT: i32 = 8;

fn belt_rows_for_code(code: &str) -> i32 {
    i32::from(get_equipped_belt_rows(code.trim()).unwrap_or(DEFAULT_BELT_ROWS))
}

fn equipment_slot_label(body_loc: i32) -> Option<&'static str> {
    match body_loc {
        1 => Some("Head"),
        2 => Some("Amulet"),
        3 => Some("Armor"),
        4 => Some("Weapon1"),
        5 => Some("Weapon2"),
        6 => Some("Ring1"),
        7 => Some("Ring2"),
        WAIST_SLOT => Some("Belt"),
        9 => Some("Boots"),
        10 => Some("Gloves"),
        11 => Some("Weapon1Swap"),
        12 => Some("Weapon2Swap"),
        _ => None,
    }
}

fn item_fits_equipment_slot(item_code: &str, body_loc: i32) -> bool {
    let types = crate::engine::validation::get_all_item_types(item_code);
    let has_any = |candidates: &[&str]| types.iter().any(|t| candidates.contains(t));
    match body_loc {
        1 => has_any(&["helm", "circ", "pelt", "phlm"]),
        2 => has_any(&["amul"]),
        3 => has_any(&["tors"]),
        4 | 11 => has_any(&["weap"]),
        5 | 12 => has_any(&["shld", "ashd", "head", "bowq", "xboq", "weap"]),
        6 | 7 => has_any(&["ring"]),
        8 => has_any(&["belt"]),
        9 => has_any(&["boot"]),
        10 => has_any(&["glov"]),
        _ => false,
    }
}

fn container_label(container: ItemContainer) -> &'static str {
    match container {
        ItemContainer::Equipment => "equipment",
        ItemContainer::Inventory => "inventory",
        ItemContainer::Belt => "belt",
        ItemContainer::Stash => "stash",
        ItemContainer::Cube => "cube",
        ItemContainer::Unknown => "unknown",
    }
}

fn quality_label(quality: Option<ItemQuality>, is_runeword: bool) -> &'static str {
    if is_runeword {
        return "Runeword";
    }
    match quality {
        Some(ItemQuality::Low) => "Low",
        Some(ItemQuality::Normal) => "Normal",
        Some(ItemQuality::High) => "Superior",
        Some(ItemQuality::Magic) => "Magic",
        Some(ItemQuality::Set) => "Set",
        Some(ItemQuality::Rare) => "Rare",
        Some(ItemQuality::Unique) => "Unique",
        Some(ItemQuality::Crafted) => "Crafted",
        None => "Unknown",
    }
}

#[derive(Debug, Deserialize)]
struct VectorAssetRecord {
    file: String,
}

#[derive(Debug, Deserialize)]
struct VectorAssetCatalog {
    assets: BTreeMap<String, VectorAssetRecord>,
}

struct ProjectionImageCatalogs {
    images: Option<ItemImageCatalog>,
    vectors: Option<VectorAssetCatalog>,
}

fn d2r_data_assets_root() -> PathBuf {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let data = std::env::var_os("D2R_DATA_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| manifest_dir.join("../d2r-data"));
    let root = if data.is_absolute() {
        data
    } else {
        manifest_dir.join(data)
    };
    root.join("assets")
}

fn projection_image_catalogs() -> &'static ProjectionImageCatalogs {
    static CATALOGS: OnceLock<ProjectionImageCatalogs> = OnceLock::new();
    CATALOGS.get_or_init(|| {
        let assets = d2r_data_assets_root();
        let images = match std::fs::read(assets.join("item-images/catalog.json")) {
            Ok(bytes) => match serde_json::from_slice::<ItemImageCatalog>(&bytes) {
                Ok(v) => Some(v),
                Err(e) => {
                    eprintln!("[projection_image_catalogs] failed to parse item-images/catalog.json at {}: {e}", assets.display());
                    None
                }
            },
            Err(e) => {
                eprintln!("[projection_image_catalogs] failed to read item-images/catalog.json at {}: {e}", assets.display());
                None
            }
        };
        let vectors = match std::fs::read(assets.join("item-vectors/catalog.json")) {
            Ok(bytes) => match serde_json::from_slice::<VectorAssetCatalog>(&bytes) {
                Ok(v) => Some(v),
                Err(e) => {
                    eprintln!("[projection_image_catalogs] failed to parse item-vectors/catalog.json at {}: {e}", assets.display());
                    None
                }
            },
            Err(e) => {
                eprintln!("[projection_image_catalogs] failed to read item-vectors/catalog.json at {}: {e}", assets.display());
                None
            }
        };
        ProjectionImageCatalogs { images, vectors }
    })
}

fn resolve_item_image_url_by_code(code: &str) -> Option<String> {
    let mut item = Item::default();
    item.code = code.to_string();
    item.body.code = code.to_string();
    resolve_item_image_url(&item)
}

fn resolve_item_image_url(item: &Item) -> Option<String> {
    let catalogs = projection_image_catalogs();
    let key = ItemImageKey::from(item);
    let binding = resolve_item_image(&key, catalogs.images.as_ref());
    let image_ref = binding.image()?;
    if let Some(rec) = catalogs
        .vectors
        .as_ref()
        .and_then(|vc| vc.assets.get(&image_ref.asset_key))
    {
        return Some(format!("/item-vectors/{}", rec.file));
    }
    catalogs
        .images
        .as_ref()
        .and_then(|ic| ic.assets.get(&image_ref.asset_key))
        .map(|file| format!("/item-images/{}", file.file))
}

fn compute_item_affix_level(code: &str, ilvl: i32) -> i32 {
    let trimmed = code.trim();
    if trimmed.is_empty() || ilvl <= 0 {
        return 0;
    }
    let qlvl = crate::data::item_specs::get_base_item_spec(trimmed)
        .map(|spec| spec.qlvl)
        .unwrap_or(0);
    let mut magic_lvl = 0u8;
    for type_code in crate::engine::validation::get_all_item_types(trimmed) {
        if let Some(it) = crate::data::item_types::ITEM_TYPES
            .iter()
            .find(|it| it.code == type_code)
        {
            if it.magic_lvl > magic_lvl {
                magic_lvl = it.magic_lvl;
            }
        }
    }
    let clamped_ilvl = ilvl.clamp(1, 99) as u8;
    i32::from(crate::data::legitimacy::calc_alvl(
        clamped_ilvl,
        qlvl,
        magic_lvl,
    ))
}

#[allow(clippy::too_many_arguments)]
fn build_item_card(
    index: i32,
    item: &Item,
    level: u8,
    active_set_members: &[u16],
    container: ContainerKind,
    slot_label: Option<String>,
    x: i32,
    y: i32,
) -> ItemCardView {
    let en = format_item_with_set_members(item, "en", active_set_members, level);
    let ko = format_item_with_set_members(item, "ko", active_set_members, level);
    let (w, h) = get_item_size(&item.code);
    let socket_count = item
        .sockets
        .map(i32::from)
        .unwrap_or_else(|| item.socketed_items.len() as i32);
    let mut socketed_names = Vec::with_capacity(item.socketed_items.len());
    let mut socketed_items = Vec::with_capacity(item.socketed_items.len());
    for child in &item.socketed_items {
        let child_en = format_item(child, "en", 0, level);
        let child_ko = format_item(child, "ko", 0, level);
        socketed_names.push(child_en.name.clone());
        socketed_items.push(SocketedItemView {
            code: child.code.trim().to_string(),
            name_en: child_en.name,
            name_ko: child_ko.name,
            quality: ItemQualityKind::from_item(child.header.quality, child.header.is_runeword),
            image_url: resolve_item_image_url(child),
            properties: child_en.properties,
            properties_ko: child_ko.properties,
        });
    }
    let map_bonuses = |en_bonuses: Vec<crate::engine::formatter::FormattedSetBonus>,
                       ko_bonuses: Vec<crate::engine::formatter::FormattedSetBonus>|
     -> Vec<SetBonusView> {
        let mut ko_iter = ko_bonuses.into_iter();
        en_bonuses
            .into_iter()
            .map(|b| {
                let lines_ko = ko_iter.next().map(|kb| kb.lines).unwrap_or_default();
                SetBonusView {
                    active: b.active,
                    required_count: i32::from(b.required_count),
                    lines: b.lines,
                    lines_ko,
                }
            })
            .collect()
    };
    let prop_source = if !item.properties.is_empty() {
        &item.properties
    } else {
        &item.stats.properties
    };
    let detailed_properties = prop_source
        .iter()
        .filter(|p| p.stat_id != 511)
        .map(|p| {
            let (min_value, max_value, _) = stat_value_bounds(p.stat_id).unwrap_or((0, 0, 0));
            let param_bits = crate::data::stat_costs::STAT_COSTS
                .iter()
                .find(|s| s.id == p.stat_id)
                .map(|s| s.save_param_bits as i32)
                .unwrap_or(0);
            let (value_label, param_label, kind_tag) =
                crate::engine::stat_catalog::describe_stat_input_labels(p.stat_id);
            let param_preview =
                crate::engine::stat_catalog::describe_stat_param_value(p.stat_id, p.param, "en");
            let param_preview_ko =
                crate::engine::stat_catalog::describe_stat_param_value(p.stat_id, p.param, "ko")
                    .and_then(|ko| {
                        let trimmed = ko.trim().to_string();
                        if trimmed.is_empty()
                            || param_preview.as_deref() == Some(trimmed.as_str())
                        {
                            None
                        } else {
                            Some(trimmed)
                        }
                    });
            let (charge_skill_id, charge_level, charge_current, charge_max) =
                if p.stat_id == crate::domain::stats::semantics::CHARGED_SKILL_STAT_ID {
                    let (skill_id, skill_level) =
                        crate::domain::stats::semantics::decode_skill_param(p.param);
                    let (cur, max) =
                        crate::domain::stats::semantics::decode_skill_charges_value(p.value);
                    (
                        Some(skill_id as i32),
                        Some(skill_level as i32),
                        Some(cur as i32),
                        Some(max as i32),
                    )
                } else {
                    (None, None, None, None)
                };
            let (affix_source, affix_min_value, affix_max_value) =
                match manufacture::resolve_property_affix_info(item, p.stat_id, p.param) {
                    Some((src, a_min, a_max)) => (
                        Some(src),
                        Some(a_min.max(min_value)),
                        Some(a_max.min(max_value)),
                    ),
                    None => (None, None, None),
                };
            ItemPropertyView {
                stat_id: p.stat_id as i32,
                name: p.name.clone(),
                label_ko: stat_label_ko(p.stat_id),
                value: p.value,
                param: p.param as i32,
                param_bits,
                min_value,
                max_value,
                value_label: value_label.to_string(),
                param_label: param_label.to_string(),
                param_kind: StatParamKind::from_tag(kind_tag),
                param_preview,
                param_preview_ko,
                charge_skill_id,
                charge_level,
                charge_current,
                charge_max,
                affix_source,
                affix_min_value,
                affix_max_value,
                affix_range_strict: affix_min_value.is_some(),
            }
        })
        .collect();

    let affix_level = compute_item_affix_level(&item.code, i32::from(en.level));
    let is_socketable_insert = manufacture::is_socketable_insert_item(item);
    let matched_runeword = manufacture::match_runeword_recipe_for_item(item);
    let is_runeword_active = item.header.is_runeword;
    let is_runeword_unapplied = !is_runeword_active && matched_runeword.is_some();
    let (matched_runeword_id, matched_runeword_name_en, matched_runeword_name_ko) =
        match matched_runeword {
            Some((id, name_en, name_ko)) => (Some(id as i32), Some(name_en), Some(name_ko)),
            None => (None, None, None),
        };

    ItemCardView {
        index,
        code: item.code.trim().to_string(),
        name_en: en.name,
        name_ko: ko.name,
        quality: ItemQualityKind::from_item(item.header.quality, item.header.is_runeword),
        container,
        slot_label,
        x,
        y,
        width: i32::from(w),
        height: i32::from(h),
        item_level: i32::from(en.level),
        affix_level,
        base_attributes: en.base_attributes,
        base_attributes_ko: ko.base_attributes,
        properties: en.properties,
        properties_ko: ko.properties,
        detailed_properties,
        defense: item.defense.map(|d| d as i32),
        current_durability: item.current_durability.map(|d| d as i32),
        max_durability: item.max_durability.map(|d| d as i32),
        quantity: item.quantity.map(|q| q as i32),
        max_quantity: item.quantity.map(|_| {
            crate::engine::quantity::capacity_for_v3_edit(item)
                .or_else(|| {
                    crate::data::DataRepository::get_item_template(item.code.trim())
                        .and_then(|t| t.max_stack)
                })
                .unwrap_or(511) as i32
        }),
        is_ethereal: item.header.is_ethereal,
        set_name: en.set_name,
        set_name_ko: ko.set_name,
        set_pieces: en.set_pieces,
        set_pieces_ko: ko.set_pieces,
        piece_set_bonuses: map_bonuses(en.piece_set_bonuses, ko.piece_set_bonuses),
        set_bonuses: map_bonuses(en.set_bonuses, ko.set_bonuses),
        socket_count,
        socketed_names,
        socketed_items,
        image_url: resolve_item_image_url(item),
        is_belt_consumable: is_belt_consumable(&item.code),
        is_identified: item.header.is_identified || item.header.is_compact,
        max_sockets: compute_item_max_sockets(item),
        item_types: crate::domain::item::type_hierarchy::get_all_item_types(item.code.trim())
            .into_iter()
            .map(str::to_string)
            .collect(),
        affix_slots: manufacture::build_item_affix_slots(item),
        unique_version: if item.header.quality == Some(ItemQuality::Unique) && item.unique_id.is_some() {
            Some(manufacture::resolve_unique_template_version(item))
        } else {
            None
        },
        unique_effects: manufacture::build_item_unique_effects(item),
        rare_name_1: item.rare_name_1.map(i32::from),
        rare_name_2: item.rare_name_2.map(i32::from),
        edit_policy: item_edit_policy(item),
        allowed_quality_targets: manufacture::allowed_white_quality_targets(
            item,
            item_edit_policy(item),
        ),
        allowed_free_quality_targets: manufacture::allowed_free_quality_targets(
            item,
            item_edit_policy(item),
        ),
        is_socketable_insert,
        matched_runeword_id,
        matched_runeword_name_en,
        matched_runeword_name_ko,
        is_runeword_unapplied,
    }
}

fn item_edit_policy(item: &Item) -> ItemEditPolicy {
    if item.header.is_compact {
        return ItemEditPolicy::ImmutableCompact;
    }
    let types = crate::domain::item::type_hierarchy::get_all_item_types(item.code.trim());
    if types.iter().any(|t| *t == "ques") {
        return ItemEditPolicy::ImmutableQuest;
    }
    if types
        .iter()
        .any(|t| matches!(*t, "book" | "key" | "tpot" | "bowq" | "xboq"))
    {
        return ItemEditPolicy::QuantityOnly;
    }
    ItemEditPolicy::Editable
}

fn ensure_item_editable(
    item: &Item,
    item_index: i32,
    allow_quantity_only: bool,
) -> Result<(), ActionRejection> {
    match item_edit_policy(item) {
        ItemEditPolicy::Editable => Ok(()),
        ItemEditPolicy::QuantityOnly => {
            if allow_quantity_only {
                Ok(())
            } else {
                Err(ActionRejection::new(
                    RejectionCode::RejectionInvalidPlacement,
                    "quantity_only_item_immutable",
                    "Only quantity can be edited on consumable/stackable items.",
                )
                .with_target(format!("item_{item_index}")))
            }
        }
        ItemEditPolicy::ImmutableCompact => Err(ActionRejection::new(
            RejectionCode::RejectionInvalidPlacement,
            "compact_item_immutable",
            "Compact items (potions, scrolls, runes, gems) cannot be edited.",
        )
        .with_target(format!("item_{item_index}"))),
        ItemEditPolicy::ImmutableQuest => Err(ActionRejection::new(
            RejectionCode::RejectionInvalidPlacement,
            "quest_item_immutable",
            "Quest items cannot be edited to preserve quest progression integrity.",
        )
        .with_target(format!("item_{item_index}"))),
    }
}

fn quest_key(act: u8, index: u8) -> String {
    format!("a{act}q{}", index + 1)
}

fn build_quest_catalog(is_expansion: bool) -> Vec<QuestCatalogEntryView> {
    let max_act = if is_expansion { 5 } else { 4 };
    crate::data::quests::V105_QUESTS
        .iter()
        .filter(|entry| entry.difficulty == 0 && entry.act <= max_act)
        .map(|entry| QuestCatalogEntryView {
            key: quest_key(entry.act, entry.index),
            act: i32::from(entry.act),
            index: i32::from(entry.index),
            name: get_loc(entry.loc_key, "en").to_string(),
            name_ko: get_loc(entry.loc_key, "ko").to_string(),
            desc_en: get_loc(entry.desc_loc_key, "en").to_string(),
            desc_ko: get_loc(entry.desc_loc_key, "ko").to_string(),
        })
        .collect()
}

fn collect_quest_states(
    progression: &Progression,
    difficulty: u8,
    is_expansion: bool,
) -> Vec<QuestStateEntryView> {
    let max_act = if is_expansion { 5 } else { 4 };
    progression
        .quests
        .quests()
        .iter()
        .filter(|q| q.difficulty() == difficulty && q.act() <= max_act)
        .map(|q| {
            let status = match q.semantic_status() {
                crate::domain::progression::quest::QuestSemanticStatus::Unstarted => {
                    QuestSemanticStatusView::QuestUnstarted
                }
                crate::domain::progression::quest::QuestSemanticStatus::InProgress => {
                    QuestSemanticStatusView::QuestInProgress
                }
                crate::domain::progression::quest::QuestSemanticStatus::RewardPending => {
                    QuestSemanticStatusView::QuestRewardPending
                }
                crate::domain::progression::quest::QuestSemanticStatus::Completed => {
                    QuestSemanticStatusView::QuestCompleted
                }
            };
            QuestStateEntryView {
                key: quest_key(q.act(), q.index()),
                status,
                raw_state: i32::from(q.state()),
            }
        })
        .collect()
}

fn build_waypoint_catalog(is_expansion: bool) -> Vec<WaypointCatalogEntryView> {
    let max_act = if is_expansion { 5 } else { 4 };
    crate::data::waypoints::WAYPOINTS
        .iter()
        .filter(|entry| entry.act <= max_act)
        .map(|entry| WaypointCatalogEntryView {
            bit: i32::from(entry.ws_bit),
            act: i32::from(entry.act),
            index: i32::from(entry.index),
            name: get_loc(entry.loc_key, "en").to_string(),
            name_ko: get_loc(entry.loc_key, "ko").to_string(),
        })
        .collect()
}

fn completed_quest_keys(
    progression: &Progression,
    difficulty: u8,
    is_expansion: bool,
) -> Vec<String> {
    let max_act = if is_expansion { 5 } else { 4 };
    progression
        .quests
        .quests()
        .iter()
        .filter(|q| q.difficulty() == difficulty && q.act() <= max_act && q.is_completed())
        .map(|q| quest_key(q.act(), q.index()))
        .collect()
}

fn active_waypoint_bits(set: &WaypointSet, is_expansion: bool) -> Vec<i32> {
    let max_act = if is_expansion { 5u8 } else { 4u8 };
    set.waypoints()
        .iter()
        .filter(|wp| wp.act() <= max_act && wp.is_active())
        .map(|wp| i32::from(wp.ws_bit()))
        .collect()
}

fn project_mercenary(
    state: &MercenaryState,
    level: i32,
    act_override: Option<i32>,
    hired: bool,
    merc_items: &[&Item],
    merc_cards: &[ItemCardView],
    dismissed: &Option<(MercenaryState, i32, i32)>,
    merc_replaced_cards: &[ItemCardView],
    difficulty: DifficultyMode,
) -> MercSummaryView {
    let inferred_act = merc::inferred_merc_act(state, !merc_cards.is_empty());
    let act_index = act_override.unwrap_or(inferred_act);
    let resolved_class_name = match act_index {
        1 => "Rogue Scout (Act 1)".to_string(),
        2 => "Desert Mercenary (Act 2)".to_string(),
        3 => "Iron Wolf (Act 3)".to_string(),
        5 => "Barbarian (Act 5)".to_string(),
        _ => state.class_name(),
    };

    let resolved_subtype = if hired && act_index != 0 {
        if state.d2r_v3_identity.is_some() {
            state.d2r_v3_subtype()
        } else {
            crate::data::merc_subtypes::resolve_merc_subtype(act_index, state.subtype_id)
        }
    } else {
        None
    };

    let (base_str, base_dex, base_life, base_def, base_res, default_aura) = match act_index {
        1 => (
            35 + level * 2,
            52 + level * 2,
            40 + level * 8,
            10 + level * 6,
            40 + (level * 3) / 4,
            "Inner Sight / Cold or Fire Arrow".to_string(),
        ),
        2 => (
            48 + (level * 3) / 2,
            38 + (level * 3) / 2,
            50 + level * 10,
            18 + level * 7,
            42 + (level * 3) / 4,
            "Paladin Aura (Act 2)".to_string(),
        ),
        3 => (
            40 + level,
            42 + level,
            45 + level * 8,
            14 + level * 6,
            48 + (level * 3) / 4,
            format!("Iron Wolf ({})", state.subtype_name()),
        ),
        5 => (
            58 + level * 2,
            34 + level,
            60 + level * 12,
            24 + level * 8,
            40 + (level * 3) / 4,
            "Bash / Stun / Battle Cry".to_string(),
        ),
        _ => (0, 0, 0, 0, 0, "None".to_string()),
    };
    let innate_aura = resolved_subtype
        .map(|s| s.skill_en.to_string())
        .unwrap_or(default_aura);

    let mut bonus_str = 0;
    let mut bonus_dex = 0;
    let mut bonus_life = 0;
    let mut bonus_def = 0;
    let mut bonus_fire = 0;
    let mut bonus_cold = 0;
    let mut bonus_light = 0;
    let mut bonus_poison = 0;
    let mut equipment_auras = Vec::new();

    for item in merc_items.iter().copied() {
        bonus_def += item.defense.unwrap_or(0) as i32;
        for prop in item
            .properties
            .iter()
            .chain(item.runeword_attributes.iter())
            .chain(item.set_attributes.iter().flatten())
        {
            match prop.stat_id {
                0 => bonus_str += prop.value,
                2 => bonus_dex += prop.value,
                7 => bonus_life += prop.value / 256,
                39 => bonus_fire += prop.value,
                41 => bonus_light += prop.value,
                43 => bonus_cold += prop.value,
                45 => bonus_poison += prop.value,
                151 => {
                    let aura_name = format!("Aura #{} Lv.{}", prop.param, prop.value);
                    if !equipment_auras.contains(&aura_name) {
                        equipment_auras.push(aura_name);
                    }
                }
                _ => {}
            }
        }
    }

    let penalty = difficulty.to_sheet_difficulty().penalty();
    let calc_res = |bonus: i32| (base_res + bonus - penalty).clamp(-100, 75);

    let dismissed_view = dismissed.as_ref().map(|(d_state, d_lvl, d_act)| {
        let d_class = match *d_act {
            1 => "Rogue Scout (Act 1)".to_string(),
            2 => "Desert Mercenary (Act 2)".to_string(),
            3 => "Iron Wolf (Act 3)".to_string(),
            5 => "Barbarian (Act 5)".to_string(),
            _ => d_state.class_name(),
        };
        DismissedMercView {
            act_index: *d_act,
            class_name: d_class,
            subtype_name: d_state.subtype_name(),
            level: *d_lvl,
            remaining_items: merc_replaced_cards.len() as i32,
        }
    });

    let (resolved_name_id, resolved_name, resolved_name_ko, available_names) = if hired && act_index != 0 {
        let entries = crate::data::merc_names::merc_names_for_act(act_index);
        let active_entry = if state.d2r_v3_identity.is_some() {
            entries.iter().find(|entry| entry.id == state.name_id)
        } else {
            crate::data::merc_names::resolve_merc_name(act_index, state.name_id)
        };
        let (nid, nen, nko) = match active_entry {
            Some(e) => (i32::from(e.id), e.en.to_string(), e.ko.to_string()),
            None => (i32::from(state.name_id), String::new(), String::new()),
        };
        let opts = entries
            .iter()
            .map(|e| MercNameOptionView {
                id: i32::from(e.id),
                name: e.en.to_string(),
                name_ko: e.ko.to_string(),
            })
            .collect();
        (nid, nen, nko, opts)
    } else {
        let name_id = if hired { i32::from(state.name_id) } else { 0 };
        (name_id, String::new(), String::new(), Vec::new())
    };

    let (resolved_subtype_id, resolved_subtype_name, available_subtypes) = if hired && act_index != 0 {
        let sid = i32::from(state.wire_subtype_id());
        let sname = resolved_subtype
            .map(|s| s.label_en.to_string())
            .unwrap_or_else(|| state.subtype_name());
        let opts = crate::data::merc_subtypes::merc_subtypes_for_act(act_index)
            .iter()
            .map(|s| MercSubtypeOptionView {
                subtype_id: if resolved_subtype == Some(s) {
                    sid
                } else {
                    i32::from(s.subtype_id)
                },
                label: s.label_en.to_string(),
                label_ko: s.label_ko.to_string(),
                skill: s.skill_en.to_string(),
                skill_ko: s.skill_ko.to_string(),
            })
            .collect();
        (sid, sname, opts)
    } else {
        let subtype_id = if hired { i32::from(state.wire_subtype_id()) } else { 0 };
        (subtype_id, state.subtype_name(), Vec::new())
    };

    MercSummaryView {
        hired,
        act_index,
        class_name: resolved_class_name,
        subtype_id: resolved_subtype_id,
        subtype_name: resolved_subtype_name,
        available_subtypes,
        name_id: resolved_name_id,
        name: resolved_name,
        name_ko: resolved_name_ko,
        available_names,
        experience: state.experience as i32,
        stats: MercStatsView {
            level,
            base_str,
            bonus_str,
            base_dex,
            bonus_dex,
            base_life,
            bonus_life,
            base_def,
            bonus_def,
            fire_res: calc_res(bonus_fire),
            cold_res: calc_res(bonus_cold),
            light_res: calc_res(bonus_light),
            poison_res: calc_res(bonus_poison),
            innate_aura,
            equipment_auras,
        },
        equipped_count: merc_cards.len() as i32,
        persistence_supported: true,
        preview_only_reason: None,
        dismissed: dismissed_view,
    }
}

fn export_unsupported_reason(save_version: i32) -> Option<String> {
    if save_version == 105 {
        None
    } else {
        Some(format!(
            "Binary .d2s export supports v105 saves only (loaded v{save_version})."
        ))
    }
}

fn shop_category_for_code(code: &str) -> &'static str {
    let trimmed = code.trim();
    let types = crate::domain::item::type_hierarchy::get_all_item_types(trimmed);
    if types.iter().any(|t| matches!(*t, "rune" | "gem")) {
        "runes_gems"
    } else if is_belt_consumable(trimmed)
        || types
            .iter()
            .any(|t| matches!(*t, "poti" | "scro" | "herb" | "book" | "key" | "bowq" | "xboq" | "tpot"))
    {
        "consumables"
    } else if types
        .iter()
        .any(|t| matches!(*t, "ring" | "amul" | "char" | "jewl"))
    {
        "jewelry_charms"
    } else if types.contains(&"weap") {
        "weapons"
    } else {
        "armor"
    }
}

fn shop_is_compact_code(code: &str) -> bool {
    let trimmed = code.trim();
    if crate::data::DataRepository::get_item_template(trimmed).is_some_and(|t| t.is_stackable) {
        return false;
    }
    if is_belt_consumable(trimmed) {
        return true;
    }
    crate::domain::item::type_hierarchy::get_all_item_types(trimmed)
        .iter()
        .any(|t| matches!(*t, "rune" | "gem" | "poti" | "scro" | "herb"))
}

fn shop_make_property(stat_id: u32, raw_val: i32, param: u32) -> Option<ItemProperty> {
    let sc = crate::data::stat_costs::STAT_COSTS.iter().find(|s| s.id == stat_id)?;
    let bits = sc.save_bits;
    if bits == 0 || (sc.save_param_bits > 0 && param == 0 && stat_id == 204) {
        return None;
    }
    let raw_value = raw_val + sc.save_add;
    if raw_value < 0 {
        return None;
    }
    Some(ItemProperty::new(
        stat_id,
        sc.name.to_string(),
        param,
        raw_value,
        raw_val,
        ItemBitRange { start: 0, end: 0 },
    ))
}

fn shop_build_base_item(
    code: &str,
    quality: ItemQuality,
    is_compact: bool,
    alpha: bool,
    magic_prefix: Option<u16>,
    magic_suffix: Option<u16>,
    unique_id: Option<u16>,
    set_id: Option<u16>,
    stats: &[crate::data::item_specs::ItemStatRange],
) -> Item {
    let padded = format!("{code:<4}");
    let mut header = crate::domain::item::ItemHeader::default();
    header.flags = 0x0010; // Identified
    if is_compact {
        header.flags |= 1 << 21;
    }
    header.is_identified = true;
    header.version = if alpha { 5 } else { 2 };
    header.is_compact = is_compact;
    header.save_is_alpha = alpha;
    if !is_compact {
        header.quality = Some(quality);
        header.level = Some(85);
        header.id = Some(0x12345678);
    }
    if alpha {
        header.alpha_quality_raw = Some(quality as u8);
    }

    let mut props: Vec<ItemProperty> = if is_compact {
        Vec::new()
    } else {
        let mut list: Vec<ItemProperty> = stats
            .iter()
            .filter_map(|sr| {
                let val = if sr.max >= sr.min { sr.max } else { sr.min };
                shop_make_property(sr.stat_id, val, sr.param)
            })
            .collect();
        if !alpha {
            list.push(ItemProperty::new(
                511,
                "end".to_string(),
                0,
                0,
                0,
                ItemBitRange { start: 0, end: 0 },
            ));
        }
        list
    };

    let mut builder = ItemBuilder::new().header(header).code(padded);
    if !is_compact {
        builder = builder
            .quality(quality)
            .magic_affixes(magic_prefix, magic_suffix)
            .properties(props)
            .properties_complete(true);
    }
    let mut item = builder.build();
    item.is_compact = is_compact;
    if is_compact {
        item.quality = None;
        item.header.quality = None;
        item.level = None;
        item.header.level = None;
        item.id = None;
        item.header.id = None;
    } else {
        item.level = Some(85);
        item.header.level = Some(85);
        item.id = Some(0x12345678);
        item.header.id = Some(0x12345678);
        item.unique_id = unique_id.or(set_id);
        let template = crate::data::repository::legacy_item_template(code.trim());
        if template.is_some_and(|t| t.is_armor) {
            item.defense = Some(100);
            item.body.defense = Some(100);
        }
        if template.is_some_and(|t| t.has_durability) {
            item.max_durability = Some(30);
            item.body.max_durability = Some(30);
            item.current_durability = Some(30);
            item.body.current_durability = Some(30);
        }
        if quality == ItemQuality::Magic {
            if item.magic_prefix.is_none() {
                item.magic_prefix = Some(0);
            }
            if item.magic_suffix.is_none() {
                item.magic_suffix = Some(0);
            }
        }
        if quality == ItemQuality::Rare {
            item.rare_name_1 = Some(1);
            item.rare_name_2 = Some(2);
        }
    }
    if !alpha {
        item.body.d2r_v3_auxiliary = Some(crate::domain::item::entity::D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(1),
            ..Default::default()
        });
    }
    item
}

fn shop_catalog_entries_spec() -> Vec<(&'static str, ItemQuality, &'static str)> {
    vec![
        // Normal: Runes, Gems, Consumables, Bases
        ("base:r33", ItemQuality::Normal, "r33"),
        ("base:r31", ItemQuality::Normal, "r31"),
        ("base:r30", ItemQuality::Normal, "r30"),
        ("base:r29", ItemQuality::Normal, "r29"),
        ("base:r28", ItemQuality::Normal, "r28"),
        ("base:r27", ItemQuality::Normal, "r27"),
        ("base:r26", ItemQuality::Normal, "r26"),
        ("base:r24", ItemQuality::Normal, "r24"),
        ("base:hp5", ItemQuality::Normal, "hp5"),
        ("base:mp5", ItemQuality::Normal, "mp5"),
        ("base:rvl", ItemQuality::Normal, "rvl"),
        ("base:tsc", ItemQuality::Normal, "tsc"),
        ("base:isc", ItemQuality::Normal, "isc"),
        ("base:gpv", ItemQuality::Normal, "gpv"),
        ("base:gpw", ItemQuality::Normal, "gpw"),
        ("base:xtp", ItemQuality::Normal, "xtp"),
        ("base:uap", ItemQuality::Normal, "uap"),
        ("base:ci3", ItemQuality::Normal, "ci3"),
        // Magic
        ("magic:cm1", ItemQuality::Magic, "cm1"),
        ("magic:cm3", ItemQuality::Magic, "cm3"),
        ("magic:rin", ItemQuality::Magic, "rin"),
        ("magic:amu", ItemQuality::Magic, "amu"),
        ("magic:ci3", ItemQuality::Magic, "ci3"),
        ("magic:jew", ItemQuality::Magic, "jew"),
        // Rare
        ("rare:rin", ItemQuality::Rare, "rin"),
        ("rare:amu", ItemQuality::Rare, "amu"),
        ("rare:ci3", ItemQuality::Rare, "ci3"),
        ("rare:ulb", ItemQuality::Rare, "ulb"),
        ("rare:tbt", ItemQuality::Rare, "tbt"),
    ]
}

fn build_shop_item_by_id(catalog_id: &str, alpha: bool) -> Option<Item> {
    if let Some(id_str) = catalog_id.strip_prefix("uniq:") {
        let id: u32 = id_str.parse().ok()?;
        let entry = crate::data::unique_items::UNIQUE_ITEMS.iter().find(|u| u.id == id)?;
        return Some(shop_build_base_item(
            entry.code,
            ItemQuality::Unique,
            false,
            alpha,
            None,
            None,
            Some(entry.id as u16),
            None,
            entry.stats,
        ));
    }
    if let Some(id_str) = catalog_id.strip_prefix("set:") {
        let id: u32 = id_str.parse().ok()?;
        let entry = crate::data::set_items::SET_ITEMS.iter().find(|s| s.id == id)?;
        return Some(shop_build_base_item(
            entry.code,
            ItemQuality::Set,
            false,
            alpha,
            None,
            None,
            None,
            Some(entry.id as u16),
            entry.stats,
        ));
    }
    let (_, quality, code) = shop_catalog_entries_spec()
        .into_iter()
        .find(|(cid, _, _)| *cid == catalog_id)?;
    let (prefix, suffix) = match quality {
        ItemQuality::Magic => (Some(12), Some(34)),
        ItemQuality::Rare => (Some(10), Some(15)),
        _ => (None, None),
    };
    Some(shop_build_base_item(
        code,
        quality,
        shop_is_compact_code(code),
        alpha,
        prefix,
        suffix,
        None,
        None,
        &[],
    ))
}

fn cached_shop_catalog() -> &'static [ShopCatalogItemView] {
    static CATALOG: OnceLock<Vec<ShopCatalogItemView>> = OnceLock::new();
    CATALOG.get_or_init(manufacture::build_verified_shop_catalog)
}

fn validate_stat_param(
    stat_name: &str,
    save_param_bits: u8,
    stat_id: i32,
    param: i32,
) -> Result<u32, ActionRejection> {
    if save_param_bits == 0 {
        return Ok(0);
    }
    if save_param_bits > 31 {
        return Err(ActionRejection::new(
            RejectionCode::RejectionStatOutOfRange,
            "stat_param_unsupported",
            format!(
                "Stat '{stat_name}' (#{stat_id}) parameter bit width ({save_param_bits}) exceeds 31 bits."
            ),
        )
        .with_target(format!("stat_{stat_id}")));
    }
    let max_param = ((1i64 << save_param_bits) - 1) as i32;
    if param < 0 || param > max_param {
        return Err(ActionRejection::new(
            RejectionCode::RejectionStatOutOfRange,
            "stat_param_out_of_range",
            format!(
                "Stat '{stat_name}' (#{stat_id}) param {param} is outside allowed bounds 0..={max_param}."
            ),
        )
        .with_target(format!("stat_{stat_id}"))
        .with_recovery(SuggestedRecovery::SuggestAdjustValue));
    }
    Ok(param as u32)
}

fn insert_property_before_terminator(
    list: &mut Vec<crate::domain::stats::ItemProperty>,
    prop: crate::domain::stats::ItemProperty,
) {
    if let Some(last) = list.last() {
        if last.stat_id == 511 {
            let pos = list.len() - 1;
            list.insert(pos, prop);
            return;
        }
    }
    list.push(prop);
}

const STAT_TERMINATOR_ID: u32 = 511;

fn clean_stat_template(raw: &str) -> String {
    let stripped = crate::localization::strip_d2_color_codes(raw);
    let cleaned = stripped
        .replace("%+d", "")
        .replace("%+i", "")
        .replace("%+u", "")
        .replace("%d", "")
        .replace("%i", "")
        .replace("%u", "")
        .replace("%s", "")
        .replace("%%", "%");
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn stat_label_ko(stat_id: u32) -> String {
    let Some(cost) = crate::data::stat_costs::STAT_COSTS
        .iter()
        .find(|s| s.id == stat_id)
    else {
        return String::new();
    };
    let Some(desc_key) = cost.descstrpos else {
        return String::new();
    };
    let Some(ko_raw) = crate::localization::get_loc_optional(desc_key, "ko") else {
        return String::new();
    };
    let ko_clean = clean_stat_template(ko_raw);
    if ko_clean.is_empty() || !ko_clean.chars().any(|c| !c.is_ascii()) {
        return String::new();
    }
    let en_clean = crate::localization::get_loc_optional(desc_key, "en")
        .map(clean_stat_template)
        .unwrap_or_default();
    if ko_clean == en_clean {
        String::new()
    } else {
        ko_clean
    }
}

fn cached_stat_catalog() -> &'static [StatCatalogEntryView] {
    static STAT_CATALOG: OnceLock<Vec<StatCatalogEntryView>> = OnceLock::new();
    STAT_CATALOG.get_or_init(|| {
        let mut entries: Vec<StatCatalogEntryView> = crate::data::stat_costs::STAT_COSTS
            .iter()
            .filter(|s| s.id != STAT_TERMINATOR_ID && s.save_bits > 0 && s.save_param_bits <= 31)
            .filter_map(|s| {
                let (min_value, max_value, _) = stat_value_bounds(s.id)?;
                let (value_label, param_label, kind_tag) =
                    crate::engine::stat_catalog::describe_stat_input_labels(s.id);
                Some(StatCatalogEntryView {
                    stat_id: s.id as i32,
                    name: s.name.to_string(),
                    label_ko: stat_label_ko(s.id),
                    min_value,
                    max_value,
                    param_bits: s.save_param_bits as i32,
                    value_label: value_label.to_string(),
                    param_label: param_label.to_string(),
                    param_kind: StatParamKind::from_tag(kind_tag),
                })
            })
            .collect();
        entries.sort_by_key(|e| e.stat_id);
        entries
    })
}

fn cached_param_catalog() -> &'static ParamCatalogView {
    static PARAM_CATALOG: OnceLock<ParamCatalogView> = OnceLock::new();
    PARAM_CATALOG.get_or_init(|| {
        let (classes_en, elements_en, skill_tabs_en, skills_en) =
            crate::engine::stat_catalog::list_param_choices("en");
        let (classes_ko, elements_ko, skill_tabs_ko, skills_ko) =
            crate::engine::stat_catalog::list_param_choices("ko");
        let monster_types_en = crate::engine::stat_catalog::list_monster_type_choices("en");
        let monster_types_ko = crate::engine::stat_catalog::list_monster_type_choices("ko");
        let to_opts =
            |en_items: Vec<(i32, String)>, ko_items: Vec<(i32, String)>| -> Vec<ParamOptionView> {
                let ko_map: std::collections::HashMap<i32, String> =
                    ko_items.into_iter().collect();
                en_items
                    .into_iter()
                    .map(|(value, label)| {
                        let label_ko = ko_map
                            .get(&value)
                            .filter(|ko| ko.as_str() != label.as_str())
                            .cloned()
                            .unwrap_or_default();
                        ParamOptionView {
                            value,
                            label,
                            label_ko,
                        }
                    })
                    .collect()
            };
        ParamCatalogView {
            classes: to_opts(classes_en, classes_ko),
            elements: to_opts(elements_en, elements_ko),
            skill_tabs: to_opts(skill_tabs_en, skill_tabs_ko),
            skills: to_opts(skills_en, skills_ko),
            monster_types: to_opts(monster_types_en, monster_types_ko),
            packed_skill: PackedSkillSpecView::default(),
        }
    })
}

fn cached_affix_catalog() -> &'static [AffixCatalogEntryView] {
    static AFFIX_CATALOG: OnceLock<Vec<AffixCatalogEntryView>> = OnceLock::new();
    AFFIX_CATALOG.get_or_init(manufacture::build_affix_catalog)
}

fn cached_rare_name_catalog() -> &'static [RareNameCatalogEntryView] {
    static RARE_NAME_CATALOG: OnceLock<Vec<RareNameCatalogEntryView>> = OnceLock::new();
    RARE_NAME_CATALOG.get_or_init(manufacture::build_rare_name_catalog)
}

fn cached_rune_catalog() -> &'static [RuneCatalogEntryView] {
    static RUNE_CATALOG: OnceLock<Vec<RuneCatalogEntryView>> = OnceLock::new();
    RUNE_CATALOG.get_or_init(manufacture::build_rune_catalog)
}

fn cached_unique_catalog() -> &'static [UniqueCatalogEntryView] {
    static UNIQUE_CATALOG: OnceLock<Vec<UniqueCatalogEntryView>> = OnceLock::new();
    UNIQUE_CATALOG.get_or_init(manufacture::build_unique_catalog)
}

fn cached_runeword_catalog() -> &'static [RunewordCatalogEntryView] {
    static RUNEWORD_CATALOG: OnceLock<Vec<RunewordCatalogEntryView>> = OnceLock::new();
    RUNEWORD_CATALOG.get_or_init(manufacture::build_runeword_catalog)
}

fn collect_saved_item_ids(item: &Item, occupied_ids: &mut BTreeSet<u32>) {
    occupied_ids.extend(item.header.id);
    for child in &item.socketed_items {
        collect_saved_item_ids(child, occupied_ids);
    }
}

fn assign_free_saved_item_id(item: &mut Item, occupied_ids: &mut BTreeSet<u32>) {
    let Some(preferred_id) = item.header.id else {
        return;
    };
    let mut id = preferred_id;
    while !occupied_ids.insert(id) {
        id = id.wrapping_add(1);
    }
    if id != preferred_id {
        item.set_id(Some(id));
        item.id = Some(id);
    }
}

fn assign_free_saved_item_tree_ids(item: &mut Item, occupied_ids: &mut BTreeSet<u32>) {
    assign_free_saved_item_id(item, occupied_ids);
    for child in &mut item.socketed_items {
        assign_free_saved_item_tree_ids(child, occupied_ids);
    }
}

fn char_stat_max_value(stat_id: u32, is_alpha: bool) -> i32 {
    let bits = crate::domain::stats::attribute::char_stat_save_bits(stat_id, is_alpha);
    if bits == 0 {
        0
    } else {
        ((1u64 << bits.min(30)) - 1) as i32
    }
}

fn set_item_placement(
    item: &mut crate::item::Item,
    x: u8,
    y: u8,
    page: u8,
    location: u8,
    mode: u8,
    stored_in: Option<u8>,
) {
    item.x = x;
    item.y = y;
    item.page = page;
    item.location = location;
    item.mode = mode;
    item.header.x = x;
    item.header.y = y;
    item.header.page = page;
    item.header.location = location;
    item.header.mode = mode;
    item.body.x = x;
    item.body.y = y;
    item.body.page = page;
    item.body.location = location;
    item.body.mode = mode;
    if let Some(aux) = item.body.d2r_v3_auxiliary.as_mut() {
        aux.stored_in = stored_in;
        aux.alignment_padding = None;
    }
    item.bits.clear();
}

fn char_xp_range_for_level(level: u8) -> (u32, u32) {
    crate::data::experience::xp_range_for_level(level)
}

fn char_level_for_experience(xp: u32) -> u8 {
    crate::data::experience::level_for_xp(xp)
}

/// Exports the Elm `Generated.Protocol` module source string via `elm_rs::export!`.
pub fn generate_elm_protocol_module() -> Result<String, String> {
    let mut target = Vec::<u8>::new();
    elm_rs::export!("Generated.Protocol", &mut target, {
        encoders: [
            DifficultyMode,
            EditMode,
            CharacterField,
            ContainerKind,
            ItemQualityKind,
            ItemEditPolicy,
            ShopSpawnTarget,
            QuestSemanticStatusView,
            ManufactureAffixRoll,
            ManufactureRollPolicy,
            ManufactureStaffmodView,
            ManufactureKind,
            ManufactureItemSpec,
            ItemPropertyEdit,
            UiIntent,
        ],
        decoders: [
            DifficultyMode,
            EditMode,
            ContainerKind,
            ItemQualityKind,
            ItemEditPolicy,
            ShopSpawnTarget,
            ChronicleSummaryView,
            SharedStashTabView,
            AdvancedStashSlotView,
            SharedStashView,
            ResistanceCardView,
            CharacterSchemaView,
            CharacterStatsView,
            ContainerCountsView,
            MercStatsView,
            MercNameOptionView,
            MercSubtypeOptionView,
            DismissedMercView,
            MercSummaryView,
            QuestCatalogEntryView,
            QuestSemanticStatusView,
            QuestStateEntryView,
            WaypointCatalogEntryView,
            ProgressionSummaryView,
            SetBonusView,
            ItemPropertyView,
            SocketedItemView,
            ItemAffixSlotView,
            AffixCatalogEntryView,
            RareNameCatalogEntryView,
            RuneCatalogEntryView,
            UniqueCatalogEntryView,
            RunewordCatalogEntryView,
            ItemUniqueEffectView,
            ItemCardView,
            AllowedMoveTargetView,
            SkillDamageView,
            SkillNodeView,
            ShopCatalogItemView,
            ShopGridSpecView,
            ShopRolledOfferView,
            StatParamKind,
            ParamOptionView,
            PackedSkillSpecView,
            ParamCatalogView,
            ItemForgeDraftView,
            StatCatalogEntryView,
            SessionView,
            RejectionCode,
            SuggestedRecovery,
            ActionRejection,
            SessionEnvelope,
        ],
    })
    .map_err(|e| format!("elm_rs export failed: {e}"))?;

    let mut out = String::from_utf8(target).map_err(|e| format!("Invalid UTF-8 from elm_rs: {e}"))?;
    out = out.replace(
        "Json.Decode.field \"is_hardcore\" (Json.Decode.bool)",
        "Json.Decode.oneOf [ Json.Decode.field \"is_hardcore\" (Json.Decode.bool), Json.Decode.succeed False ]",
    );
    out = out.replace(
        "Json.Decode.field \"shared_stash\" (Json.Decode.nullable (sharedStashViewDecoder))",
        "Json.Decode.oneOf [ Json.Decode.field \"shared_stash\" (Json.Decode.nullable (sharedStashViewDecoder)), Json.Decode.succeed Nothing ]",
    );
    if !out.ends_with('\n') {
        out.push('\n');
    }
    Ok(out)
}

/// Returns the canonical v105 shared stash filename for Softcore or Hardcore mode.
pub fn standard_shared_stash_filename(is_hardcore: bool) -> &'static str {
    if is_hardcore {
        "ModernSharedStashHardCoreV2.d2i"
    } else {
        "ModernSharedStashSoftCoreV2.d2i"
    }
}

fn classify_advanced_stash_category(item_type: Option<&str>) -> &'static str {
    match item_type {
        Some("rune") => "runes",
        Some(t) if t.starts_with("gem") => "gems",
        _ => "materials",
    }
}

fn evaluate_shared_stash_standard_status(
    save_path: Option<&str>,
    stash_path: Option<&str>,
    stash_label: &str,
    is_hardcore: bool,
) -> (bool, Option<String>) {
    let expected_name = standard_shared_stash_filename(is_hardcore);
    let actual_name = stash_path
        .and_then(|p| Path::new(p).file_name().and_then(|n| n.to_str()))
        .unwrap_or(stash_label);
    let name_matches = actual_name.eq_ignore_ascii_case(expected_name);

    let dir_matches = match (save_path, stash_path) {
        (Some(sp), Some(dp)) => {
            let sp_dir = Path::new(sp).parent();
            let dp_dir = Path::new(dp).parent();
            match (sp_dir, dp_dir) {
                (Some(a), Some(b)) => {
                    let ca = std::fs::canonicalize(a).unwrap_or_else(|_| a.to_path_buf());
                    let cb = std::fs::canonicalize(b).unwrap_or_else(|_| b.to_path_buf());
                    ca == cb
                }
                _ => false,
            }
        }
        (None, _) => name_matches,
        (Some(_), None) => false,
    };

    if name_matches && dir_matches {
        (true, None)
    } else {
        let mode_label = if is_hardcore { "Hardcore" } else { "Softcore" };
        (
            false,
            Some(format!(
                "Non-standard shared stash ({actual_name}): expected {mode_label} standard '{expected_name}' in the active save folder."
            )),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load_test_session() -> EditorSession {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/savegames/original/amazon_10_scrolls.d2s");
        let bytes = std::fs::read(&path)
            .unwrap_or_else(|e| panic!("Failed to read fixture {}: {e}", path.display()));
        EditorSession::from_bytes(&bytes, "amazon_10_scrolls.d2s")
            .expect("fixture should parse into EditorSession")
    }

    #[test]
    fn export_staging_guards_keep_surface_precedence() {
        let mut session = load_test_session();
        let saved = session.to_save_bytes().expect("export initial fixture");
        let priorities = [
            (
                2,
                ContainerKind::Cursor,
                "Cannot export .d2s while a swapped item is held on the cursor. Place it in a slot or click Undo.",
            ),
            (
                1,
                ContainerKind::TempInventory,
                "Cannot export .d2s while items remain in Temp Inventory (9x4). Move them to a permanent container or clear Temp Inventory.",
            ),
            (
                0,
                ContainerKind::MercReplaced,
                "Cannot export .d2s while items remain in Replaced Mercenary Staging. Reclaim, restore, or clear them first.",
            ),
        ];
        let original_containers = priorities.map(|(index, _, _)| session.item_cards[index].container);
        for (index, container, _) in priorities {
            session.item_cards[index].container = container;
        }

        let version = session.save_version;
        session.save_version += 1;
        let unsupported = format!(
            "Binary .d2s export supports v105 saves only (loaded v{}).",
            session.save_version
        );
        let view = session.project_after_intent();
        assert!(!view.export_supported);
        assert_eq!(view.export_unsupported_reason.as_deref(), Some(unsupported.as_str()));
        assert_eq!(session.to_save_bytes().unwrap_err(), priorities[0].2);
        session.save_version = version;

        for ((index, _, reason), original) in priorities.into_iter().zip(original_containers) {
            let view = session.project_after_intent();
            assert!(!view.export_supported);
            assert_eq!(view.export_unsupported_reason.as_deref(), Some(reason));
            assert_eq!(session.to_save_bytes().unwrap_err(), reason);
            session.item_cards[index].container = original;
        }
        assert!(session.project_after_intent().export_supported);
        assert_eq!(session.to_save_bytes().unwrap(), saved);
    }

    #[test]
    fn snapshot_queue_evicts_oldest_fifo_when_capacity_reached() {
        let session = load_test_session();
        let base_snap = session.capture_snapshot();
        let mut queue = SnapshotQueue::new(3);

        for marker in 1..=5 {
            let mut snap = base_snap.clone();
            snap.active_weapon_set = marker;
            queue.push(snap);
        }

        assert_eq!(queue.len(), 3);
        assert_eq!(queue.pop().map(|s| s.active_weapon_set), Some(5));
        assert_eq!(queue.pop().map(|s| s.active_weapon_set), Some(4));
        assert_eq!(queue.pop().map(|s| s.active_weapon_set), Some(3));
        assert!(queue.pop().is_none());
        assert!(queue.is_empty());
    }

    #[test]
    fn snapshot_queue_zero_capacity_retains_nothing() {
        let session = load_test_session();
        let mut queue = SnapshotQueue::new(0);
        queue.push(session.capture_snapshot());
        assert_eq!(queue.len(), 0);
        assert!(queue.is_empty());
        assert!(queue.pop().is_none());
    }

    #[test]
    fn editor_session_caps_undo_history_with_fifo_gc() {
        let mut session = load_test_session();
        let total_edits = DEFAULT_MAX_HISTORY_SNAPSHOTS + 5;

        for step in 0..total_edits {
            let env = session.apply_intent(UiIntent::SetCharacterField {
                field: CharacterField::Level,
                value: ((step % 90) + 1) as i32,
            });
            assert!(env.ok, "edit step {step} should succeed: {:?}", env.rejection);
        }

        assert_eq!(session.undo_stack.len(), DEFAULT_MAX_HISTORY_SNAPSHOTS);

        for _ in 0..DEFAULT_MAX_HISTORY_SNAPSHOTS {
            let env = session.apply_intent(UiIntent::Undo);
            assert!(env.ok, "undo within capacity should succeed");
        }

        assert!(session.undo_stack.is_empty());
        let overflow_undo = session.apply_intent(UiIntent::Undo);
        assert!(!overflow_undo.ok);
        assert_eq!(
            overflow_undo.rejection.map(|r| r.code),
            Some(RejectionCode::RejectionNothingToUndo)
        );
    }

    #[test]
    fn sorceress_fireball_damage_includes_synergy_mastery_elem_skill_and_elem_pct() {
        let mut skill_bytes = [0u8; SKILL_SECTION_LEN];
        // Sorceress base_id = 36: Fire Bolt (36 -> slot 0), Fire Ball (47 -> slot 11), Fire Mastery (61 -> slot 25)
        skill_bytes[0] = 20;
        skill_bytes[11] = 20;
        skill_bytes[25] = 10;

        let mut bonuses = SkillBonusAggregate::default();
        bonuses.all_skills = 2;
        bonuses.elem_skills.insert("fire", 3);
        bonuses.elem_dmg_pct.insert("fire", 15);

        let fb_meta = crate::data::skill_tree_meta::skill_tree_meta(47).expect("Fire Ball meta");
        let bonus_level = bonuses.all_skills + 3;
        let dmg = super::skills::compute_skill_damage(
            fb_meta, 20, bonus_level, 3, 36, &skill_bytes, &bonuses,
        )
            .expect("Fire Ball damage");

        assert_eq!(dmg.elem_type, "Fire");
        assert_eq!(dmg.item_elem_skill_bonus, 3);
        assert_eq!(dmg.item_elem_dmg_pct, 15);
        // Fire Mastery eff_lvl = 10 + 2 (all) + 3 (fire skills) = 15 -> 23 + 7 * 15 = 128%
        assert_eq!(dmg.mastery_pct, 128);
        assert!(dmg.synergy_pct > 0);
        assert!(dmg.mastery_bonus_min > 0 && dmg.mastery_bonus_max >= dmg.mastery_bonus_min);
        assert!(dmg.item_elem_dmg_bonus_min > 0 && dmg.item_elem_dmg_bonus_max >= dmg.item_elem_dmg_bonus_min);
        assert_eq!(
            dmg.total_min,
            dmg.pure_min + dmg.synergy_bonus_min + dmg.gear_bonus_min + dmg.mastery_bonus_min + dmg.item_elem_dmg_bonus_min
        );
    }

    #[test]
    fn classic_mode_rejects_act5_quest_mutations_and_filters_completed_keys() {
        let mut session = load_test_session();
        session.is_expansion = false;

        // Pre-mark Normal a5q3 completed in raw progression to verify UI projection filtering.
        session
            .progression
            .quests
            .quests_mut()
            .iter_mut()
            .find(|q| q.difficulty() == 0 && q.act() == 5 && q.index() == 2)
            .expect("Normal a5q3 must exist")
            .set_completed(true);
        let filtered = session.project();
        assert!(
            !filtered
                .progression
                .normal_quests_completed
                .iter()
                .any(|k| k == "a5q3")
        );
        assert_eq!(filtered.progression.normal_quest_states.len(), 21);
        assert!(
            !filtered
                .progression
                .normal_quest_states
                .iter()
                .any(|q| q.key.starts_with("a5"))
        );

        // Reset a5q3 unstarted and verify all Act 5 mutation intents reject atomically.
        session
            .progression
            .quests
            .quests_mut()
            .iter_mut()
            .find(|q| q.difficulty() == 0 && q.act() == 5 && q.index() == 2)
            .expect("Normal a5q3 must exist")
            .set_completed(false);
        let before = session.to_save_bytes().expect("baseline bytes");
        for (intent, expected_code) in [
            (
                UiIntent::ToggleQuest {
                    difficulty: DifficultyMode::Normal,
                    key: "a5q3".to_string(),
                },
                "unknown_quest_key",
            ),
            (
                UiIntent::SetQuestSemanticStatus {
                    difficulty: DifficultyMode::Normal,
                    key: "a5q3".to_string(),
                    status: QuestSemanticStatusView::QuestCompleted,
                },
                "unknown_quest_key",
            ),
            (
                UiIntent::SetQuestsBatch {
                    difficulty: DifficultyMode::Normal,
                    keys: vec!["a1q1".to_string(), "a5q3".to_string()],
                    completed: true,
                },
                "unknown_quest_batch",
            ),
        ] {
            let res = session.apply_intent(intent);
            assert!(!res.ok, "expected rejection for {expected_code}");
            assert_eq!(
                res.rejection.as_ref().map(|r| r.raw_code.as_str()),
                Some(expected_code)
            );
            assert_eq!(session.to_save_bytes().expect("bytes after reject"), before);
            assert!(!session.project().dirty);
            assert!(!session.project().can_undo);
        }

        // Valid Classic quest mutation (a1q1) must still succeed and reflect in projection.
        let prev_completed = session
            .project()
            .progression
            .normal_quests_completed
            .iter()
            .any(|k| k == "a1q1");
        let ok_res = session.apply_intent(UiIntent::ToggleQuest {
            difficulty: DifficultyMode::Normal,
            key: "a1q1".to_string(),
        });
        assert!(ok_res.ok, "{:?}", ok_res.rejection);
        assert_eq!(
            session
                .project()
                .progression
                .normal_quests_completed
                .iter()
                .any(|k| k == "a1q1"),
            !prev_completed
        );
    }

    #[test]
    fn socket_held_item_rejects_cursor_belt_and_merc_replaced_containers() {
        let mut session = load_test_session();
        assert!(session.item_cards.len() >= 2);
        let orig_count = session.player_items_with_container.len();
        let orig_src = session.item_cards[0].container;
        let orig_tgt = session.item_cards[1].container;

        // Replaced Mercenary Staging source must be rejected.
        session.item_cards[0].container = ContainerKind::MercReplaced;
        let src_err = session.apply_intent(UiIntent::SocketHeldItemInto {
            source_item_index: 0,
            target_item_index: 1,
            apply_runeword: false,
            runeword_version: None,
        });
        assert!(!src_err.ok);
        assert_eq!(
            src_err.rejection.as_ref().map(|r| r.raw_code.as_str()),
            Some("invalid_socket_source_container")
        );
        session.item_cards[0].container = orig_src;

        // Cursor, MercReplaced, and Belt targets must all be rejected.
        for bad_tgt in [
            ContainerKind::Cursor,
            ContainerKind::MercReplaced,
            ContainerKind::Belt,
        ] {
            session.item_cards[1].container = bad_tgt;
            let tgt_err = session.apply_intent(UiIntent::SocketHeldItemInto {
                source_item_index: 0,
                target_item_index: 1,
                apply_runeword: false,
                runeword_version: None,
            });
            assert!(!tgt_err.ok, "expected rejection for target {bad_tgt:?}");
            assert_eq!(
                tgt_err.rejection.as_ref().map(|r| r.raw_code.as_str()),
                Some("invalid_socket_target_container")
            );
        }
        session.item_cards[1].container = orig_tgt;
        assert_eq!(session.player_items_with_container.len(), orig_count);
        assert!(!session.project().dirty);
    }

    #[test]
    fn classic_mode_rejects_act5_merc_act_and_subtype() {
        let mut session = load_test_session();
        session.is_expansion = false;

        let act5_err = session.apply_intent(UiIntent::SelectMercAct { act_index: 5 });
        assert!(!act5_err.ok);
        assert_eq!(
            act5_err.rejection.as_ref().map(|r| r.raw_code.as_str()),
            Some("expansion_merc_on_classic")
        );

        let act5_sub = crate::data::merc_subtypes::merc_subtypes_for_act(5)
            .first()
            .expect("Act 5 subtype entry")
            .subtype_id;
        let sub_err = session.apply_intent(UiIntent::SelectMercSubtype {
            act_index: 5,
            subtype_id: i32::from(act5_sub),
        });
        assert!(!sub_err.ok);
        assert_eq!(
            sub_err.rejection.as_ref().map(|r| r.raw_code.as_str()),
            Some("expansion_merc_on_classic")
        );
        assert!(!session.project().dirty);
        assert!(!session.project().can_undo);

        let act2_ok = session.apply_intent(UiIntent::SelectMercAct { act_index: 2 });
        assert!(act2_ok.ok, "{:?}", act2_ok.rejection);
        assert_eq!(act2_ok.session.unwrap().merc.act_index, 2);
    }

    #[test]
    fn duplicate_item_rejects_merc_replaced_and_cursor_containers() {
        let mut session = load_test_session();
        assert!(!session.item_cards.is_empty());
        let orig_container = session.item_cards[0].container;
        let orig_len = session.player_items_with_container.len();

        for bad in [ContainerKind::MercReplaced, ContainerKind::Cursor] {
            session.item_cards[0].container = bad;
            let err = session.apply_intent(UiIntent::DuplicateItem { item_index: 0 });
            assert!(!err.ok, "expected rejection for container {bad:?}");
            assert_eq!(
                err.rejection.as_ref().map(|r| r.raw_code.as_str()),
                Some("invalid_duplicate_source_container")
            );
            assert_eq!(session.player_items_with_container.len(), orig_len);
            assert!(!session.project().dirty);
        }
        session.item_cards[0].container = orig_container;
    }

    #[test]
    fn legit_skill_refund_overflow_rejects_and_preserves_roundtrip_symmetry() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(
            "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s",
        );
        let bytes = std::fs::read(&path)
            .unwrap_or_else(|e| panic!("Failed to read fixture {}: {e}", path.display()));
        let mut session = EditorSession::from_bytes(&bytes, "TESTDRUID_Quest3_AnyaRescued.d2s")
            .expect("open TESTDRUID_Quest3_AnyaRescued");

        let alpha = session.save_version == 105;
        let max_unspent = char_stat_max_value(5, alpha);
        assert_eq!(max_unspent, 255);

        assert!(
            session
                .apply_intent(UiIntent::SelectSkillMode {
                    mode: EditMode::Free,
                })
                .ok
        );
        assert!(session.apply_intent(UiIntent::ResetSkills).ok);
        let root_skill = session
            .project()
            .skills
            .into_iter()
            .find(|sk| sk.prereq_ids.is_empty() && sk.req_level <= session.char_level as i32)
            .expect("root class skill within char_level");

        assert!(
            session
                .apply_intent(UiIntent::AdjustSkillRank {
                    skill_id: root_skill.skill_id,
                    delta: 2,
                })
                .ok
        );
        let save_add = crate::domain::stats::attribute::char_stat_save_add(5, alpha);
        session.attributes.set_value(5, max_unspent - 1, save_add);

        assert!(
            session
                .apply_intent(UiIntent::SelectSkillMode {
                    mode: EditMode::Legit,
                })
                .ok
        );
        let baseline_bytes = session.to_save_bytes().expect("baseline bytes");

        // Refunding 2 points when unspent is 254 would exceed 255 and must reject atomically.
        let overflow_env = session.apply_intent(UiIntent::AdjustSkillRank {
            skill_id: root_skill.skill_id,
            delta: -2,
        });
        assert!(!overflow_env.ok);
        assert_eq!(
            overflow_env.rejection.as_ref().map(|r| r.raw_code.as_str()),
            Some("skill_points_overflow")
        );
        assert_eq!(
            session
                .to_save_bytes()
                .expect("bytes after adjust overflow"),
            baseline_bytes
        );

        // ResetSkills in Legit mode must also reject atomically when total_spent + unspent > 255.
        let reset_overflow = session.apply_intent(UiIntent::ResetSkills);
        assert!(!reset_overflow.ok);
        assert_eq!(
            reset_overflow
                .rejection
                .as_ref()
                .map(|r| r.raw_code.as_str()),
            Some("skill_points_overflow")
        );
        assert_eq!(
            session.to_save_bytes().expect("bytes after reset overflow"),
            baseline_bytes
        );

        // Exact boundary refund (254 -> 255) succeeds, reparses cleanly, and reverses to 0-diff.
        let at_cap = session.apply_intent(UiIntent::AdjustSkillRank {
            skill_id: root_skill.skill_id,
            delta: -1,
        });
        assert!(at_cap.ok, "boundary refund failed: {:?}", at_cap.rejection);
        let live_cap = at_cap.session.unwrap();
        assert_eq!(live_cap.stats.unspent_skill_points, max_unspent);

        let cap_bytes = session.to_save_bytes().expect("save at skill cap");
        let reparsed_cap = EditorSession::from_bytes(&cap_bytes, "reparse-skill-cap.d2s")
            .expect("reparse at skill cap")
            .project();
        assert_eq!(reparsed_cap.stats.unspent_skill_points, max_unspent);

        if let Some(dir) = std::env::var_os("ORTHO_CYCLE178_PROOF_DIR") {
            std::fs::create_dir_all(&dir).expect("create proof dir");
            std::fs::write(
                std::path::Path::new(&dir).join("01_legit_skill_symmetry.d2s"),
                &cap_bytes,
            )
            .expect("write skill symmetry witness");
        }

        let reversed = session.apply_intent(UiIntent::AdjustSkillRank {
            skill_id: root_skill.skill_id,
            delta: 1,
        });
        assert!(reversed.ok, "reverse failed: {:?}", reversed.rejection);
        assert_eq!(
            reversed.session.unwrap().stats.unspent_skill_points,
            max_unspent - 1
        );
        assert_eq!(
            session.to_save_bytes().expect("reversed bytes"),
            baseline_bytes
        );
    }

    #[test]
    fn classic_mode_rejects_act5_waypoints_and_filters_active_bits() {
        let mut session = load_test_session();
        session.is_expansion = false;
        session.waypoint_mode = EditMode::Free;

        let toggle_err = session.apply_intent(UiIntent::ToggleWaypoint {
            difficulty: DifficultyMode::Normal,
            bit: 30,
        });
        assert!(!toggle_err.ok);
        assert_eq!(
            toggle_err.rejection.as_ref().map(|r| r.raw_code.as_str()),
            Some("waypoint_bit_out_of_range")
        );

        let batch_err = session.apply_intent(UiIntent::SetWaypointsBatch {
            difficulty: DifficultyMode::Normal,
            bits: vec![0, 30],
            active: true,
        });
        assert!(!batch_err.ok);
        assert_eq!(
            batch_err.rejection.as_ref().map(|r| r.raw_code.as_str()),
            Some("waypoint_bit_out_of_range")
        );
        assert!(!session.project().dirty);
        assert!(!session.project().can_undo);

        let all_on = session.apply_intent(UiIntent::SetAllDiffWaypoints { active: true });
        assert!(all_on.ok, "{:?}", all_on.rejection);
        let normal_wps = session.waypoints_by_diff[0].waypoints();
        assert!(normal_wps[29].is_active(), "Act 4 waypoint 29 should activate");
        assert!(
            !normal_wps[30].is_active(),
            "Act 5 waypoint 30 must remain untouched in Classic mode"
        );
        let projected_active = all_on.session.unwrap().progression.normal_waypoints_active;
        assert!(projected_active.contains(&29));
        assert!(
            projected_active.iter().all(|&bit| bit < 30),
            "projected Classic waypoints must exclude Act 5 bits: {projected_active:?}"
        );
    }

    #[test]
    fn forge_draft_and_item_mutations_reject_cursor_and_merc_replaced_containers() {
        let mut session = load_test_session();
        let idx = session
            .player_items_with_container
            .iter()
            .position(|(item, _)| !item.is_compact && !item.header.is_compact)
            .expect("at least one non-compact item");
        let item_index = idx as i32;
        let orig_container = session.item_cards[idx].container;

        for bad in [ContainerKind::Cursor, ContainerKind::MercReplaced] {
            session.item_cards[idx].container = bad;
            let open_err = session.apply_intent(UiIntent::OpenItemForgeDraft { item_index });
            assert!(!open_err.ok, "expected OpenItemForgeDraft reject for {bad:?}");
            assert_eq!(
                open_err.rejection.as_ref().map(|r| r.raw_code.as_str()),
                Some("invalid_forge_item_container")
            );
            assert!(session.active_item_draft.is_none());
            assert!(!session.project().dirty);
            assert!(!session.project().can_undo);

            let sock_err = session.apply_intent(UiIntent::SetItemSockets {
                item_index,
                sockets: 1,
            });
            assert!(!sock_err.ok, "expected SetItemSockets reject for {bad:?}");
            assert_eq!(
                sock_err.rejection.as_ref().map(|r| r.raw_code.as_str()),
                Some("invalid_forge_item_container")
            );
            assert!(!session.project().dirty);
            assert!(!session.project().can_undo);
        }
        session.item_cards[idx].container = orig_container;
    }

    #[test]
    fn stat_catalog_has_unique_ids_and_separates_passive_mastery_212_and_213() {
        for (idx, s) in crate::data::stat_costs::STAT_COSTS.iter().enumerate() {
            assert_eq!(
                s.id, idx as u32,
                "STAT_COSTS[{idx}] ({}) has mismatched id {}",
                s.name, s.id
            );
        }

        let catalog = cached_stat_catalog();
        let mut seen = std::collections::HashSet::new();
        for entry in catalog {
            assert!(
                seen.insert(entry.stat_id),
                "duplicate stat_id {} in cached_stat_catalog ({})",
                entry.stat_id,
                entry.name
            );
        }

        let s212 = catalog
            .iter()
            .find(|e| e.stat_id == 212)
            .expect("stat 212 must be present");
        let s213 = catalog
            .iter()
            .find(|e| e.stat_id == 213)
            .expect("stat 213 must be present");
        assert_eq!(s212.name, "passive_mastery_gethit_rate");
        assert_eq!(s213.name, "passive_mastery_attack_speed");

        let mut session = load_test_session();
        let item_index = session
            .player_items_with_container
            .iter()
            .enumerate()
            .find(|(idx, (item, _))| {
                !item.is_compact
                    && !item.header.is_compact
                    && !session.item_cards[*idx]
                        .detailed_properties
                        .iter()
                        .any(|p| p.stat_id == 212 || p.stat_id == 213)
            })
            .map(|(idx, _)| idx as i32)
            .expect("need a non-compact item without stats 212 or 213");

        for (stat_id, value) in [(212, 7), (213, 13)] {
            let env = session.apply_intent(UiIntent::AddItemProperty {
                item_index,
                stat_id,
                value,
                param: 0,
            });
            assert!(env.ok, "AddItemProperty {stat_id} failed: {:?}", env.rejection);
        }

        let view = session.project();
        let item = view
            .items
            .iter()
            .find(|it| it.index == item_index)
            .expect("item must exist in projected view");
        let prop_212 = item
            .detailed_properties
            .iter()
            .find(|p| p.stat_id == 212)
            .expect("stat 212 property must be projected");
        let prop_213 = item
            .detailed_properties
            .iter()
            .find(|p| p.stat_id == 213)
            .expect("stat 213 property must be projected");
        assert_eq!(prop_212.value, 7);
        assert_eq!(prop_213.value, 13);
    }

    #[test]
    fn shared_stash_projection_standard_warning_and_intent_mutations() {
        let mut session = load_test_session();
        session.set_save_source_path(Some(
            r"C:\Users\Player\Saved Games\Diablo II Resurrected\Amazon.d2s".to_string(),
        ));
        assert!(!session.is_hardcore());

        let stash_path = Path::new(env!("CARGO_MANIFEST_DIR")).join(
            "tests/fixtures/savegames/gameplay/shared_stash/ModernSharedStashSoftCoreV2.d2i",
        );
        let stash_bytes = std::fs::read(&stash_path).expect("ModernSharedStashSoftCoreV2.d2i must exist");

        // Load from a different folder -> non-standard warning must be surfaced.
        session
            .load_shared_stash_bytes(
                &stash_bytes,
                "ModernSharedStashSoftCoreV2.d2i",
                Some(stash_path.to_string_lossy().into_owned()),
            )
            .expect("shared stash must load cleanly");

        let view = session.project();
        let stash_view = view.shared_stash.as_ref().expect("shared_stash projected");
        assert!(!stash_view.is_standard_location);
        assert!(stash_view.non_standard_warning.is_some());
        assert_eq!(stash_view.normal_tabs.len(), 5);
        assert_eq!(stash_view.advanced_slots.len(), 91);
        assert_eq!(
            stash_view.advanced_slots.iter().filter(|s| s.category == "gems").count(),
            35
        );
        assert_eq!(
            stash_view.advanced_slots.iter().filter(|s| s.category == "materials").count(),
            23
        );
        assert_eq!(
            stash_view.advanced_slots.iter().filter(|s| s.category == "runes").count(),
            33
        );
        assert_eq!(
            stash_view.advanced_slots.iter().filter(|s| s.present).count(),
            61
        );
        let chronicle = stash_view.chronicle_summary.as_ref().expect("chronicle summary");
        assert_eq!(chronicle.total_records, 121);

        // Load from the exact save folder with canonical filename -> standard location, no warning.
        session
            .load_shared_stash_bytes(
                &stash_bytes,
                "ModernSharedStashSoftCoreV2.d2i",
                Some(r"C:\Users\Player\Saved Games\Diablo II Resurrected\ModernSharedStashSoftCoreV2.d2i".to_string()),
            )
            .expect("standard shared stash load");
        let std_view = session.project();
        let std_stash = std_view.shared_stash.as_ref().unwrap();
        assert!(std_stash.is_standard_location);
        assert!(std_stash.non_standard_warning.is_none());

        // Mutate tab gold and advanced stack quantity via UiIntent.
        let gold_env = session.apply_intent(UiIntent::SetSharedStashGold {
            page_index: 0,
            gold: 123_456,
        });
        assert!(gold_env.ok);
        let qty_env = session.apply_intent(UiIntent::SetSharedAdvancedQuantity {
            code: "r01".to_string(),
            quantity: 77,
        });
        assert!(qty_env.ok);
        let mutated_view = qty_env.session.unwrap();
        let mutated_stash = mutated_view.shared_stash.unwrap();
        assert!(mutated_stash.dirty);
        assert_eq!(mutated_stash.normal_tabs[0].gold, 123_456);
        assert_eq!(
            mutated_stash
                .advanced_slots
                .iter()
                .find(|s| s.code == "r01")
                .unwrap()
                .quantity,
            77
        );

        // Unload shared stash clears projection cleanly.
        let unload_env = session.apply_intent(UiIntent::UnloadSharedStash);
        assert!(unload_env.ok);
        assert!(unload_env.session.unwrap().shared_stash.is_none());
    }

    #[test]
    fn hardcore_detection_uses_char_status_offset_not_progress_flag() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/savegames/original/amazon_10_scrolls.d2s");
        let mut sc_bytes = std::fs::read(&path).expect("read fixture");
        sc_bytes[crate::domain::header::axiom::CHAR_STATUS_OFFSET] = 0x08;
        sc_bytes[crate::domain::header::axiom::PROGRESS_FLAG_OFFSET] = 0x87;
        let sc_session = EditorSession::from_bytes(&sc_bytes, "sc.d2s").expect("sc session");
        assert!(!sc_session.is_hardcore(), "progress_flag bit 0x04 must not trigger Hardcore");

        let mut hc_bytes = sc_bytes;
        hc_bytes[crate::domain::header::axiom::CHAR_STATUS_OFFSET] = 0x04;
        hc_bytes[crate::domain::header::axiom::PROGRESS_FLAG_OFFSET] = 0x00;
        let hc_session = EditorSession::from_bytes(&hc_bytes, "hc.d2s").expect("hc session");
        assert!(hc_session.is_hardcore(), "CHAR_STATUS_OFFSET bit 0x04 must detect Hardcore");
    }

    #[test]
    fn shared_stash_slice1_move_store_swap_and_atomic_undo_redo() {
        let mut session = load_test_session();
        let stash_path = Path::new(env!("CARGO_MANIFEST_DIR")).join(
            "tests/fixtures/savegames/gameplay/shared_stash/ModernSharedStashSoftCoreV2.d2i",
        );
        let stash_bytes = std::fs::read(&stash_path).expect("read shared stash fixture");
        session
            .load_shared_stash_bytes(
                &stash_bytes,
                "ModernSharedStashSoftCoreV2.d2i",
                Some(stash_path.to_string_lossy().into_owned()),
            )
            .expect("load shared stash");

        // 1. Virtual item indices start at SHARED_STASH_INDEX_BASE and use SharedStash1..5.
        let v0 = session.project();
        let s0 = v0.shared_stash.as_ref().expect("shared stash view");
        let initial_player_count = v0.items.len();
        let initial_tab0_count = s0.normal_tabs[0].items.len();
        let initial_tab1_count = s0.normal_tabs[1].items.len();
        assert!(initial_tab0_count > 0, "tab 0 should have items");
        assert_eq!(s0.normal_tabs[0].items[0].index, SHARED_STASH_INDEX_BASE);
        assert_eq!(s0.normal_tabs[0].items[0].container, ContainerKind::SharedStash1);

        // 2. Move a player inventory item into SharedStash2 via QuickMoveItem (Store).
        let player_inv_idx = v0
            .items
            .iter()
            .find(|c| c.container == ContainerKind::Inventory)
            .expect("at least one inventory item")
            .index;
        let stored_code = v0.items[player_inv_idx as usize].code.clone();
        let store_env = session.apply_intent(UiIntent::QuickMoveItem {
            item_index: player_inv_idx,
            target_container: ContainerKind::SharedStash2,
        });
        assert!(store_env.ok, "QuickMove to SharedStash2 failed: {:?}", store_env.rejection);
        let v1 = store_env.session.unwrap();
        let s1 = v1.shared_stash.as_ref().unwrap();
        assert_eq!(v1.items.len(), initial_player_count - 1);
        assert_eq!(s1.normal_tabs[1].items.len(), initial_tab1_count + 1);
        assert!(v1.dirty);
        assert!(s1.dirty);
        let moved_shared_idx = s1.normal_tabs[1]
            .items
            .last()
            .expect("newly stored item")
            .index;
        assert_eq!(
            s1.normal_tabs[1].items.last().unwrap().code,
            stored_code
        );

        // 3. Atomic Undo restores BOTH .d2s and .d2i.
        let undo_env = session.apply_intent(UiIntent::Undo);
        assert!(undo_env.ok, "Undo failed: {:?}", undo_env.rejection);
        let v_undone = undo_env.session.unwrap();
        let s_undone = v_undone.shared_stash.as_ref().unwrap();
        assert_eq!(v_undone.items.len(), initial_player_count);
        assert_eq!(s_undone.normal_tabs[1].items.len(), initial_tab1_count);
        assert!(!v_undone.dirty);
        assert!(!s_undone.dirty);

        // 4. Atomic Redo reapplies BOTH .d2s and .d2i.
        let redo_env = session.apply_intent(UiIntent::Redo);
        assert!(redo_env.ok, "Redo failed: {:?}", redo_env.rejection);
        let v_redone = redo_env.session.unwrap();
        let s_redone = v_redone.shared_stash.as_ref().unwrap();
        assert_eq!(v_redone.items.len(), initial_player_count - 1);
        assert_eq!(s_redone.normal_tabs[1].items.len(), initial_tab1_count + 1);
        assert!(v_redone.dirty);
        assert!(s_redone.dirty);

        // 5. Cross-tab move inside SharedStash: SharedStash2 -> SharedStash1 via QuickMoveItem.
        let xtab_env = session.apply_intent(UiIntent::QuickMoveItem {
            item_index: moved_shared_idx,
            target_container: ContainerKind::SharedStash1,
        });
        assert!(xtab_env.ok, "Cross-tab move failed: {:?}", xtab_env.rejection);
        let v_xtab = xtab_env.session.unwrap();
        let s_xtab = v_xtab.shared_stash.as_ref().unwrap();
        assert_eq!(s_xtab.normal_tabs[1].items.len(), initial_tab1_count);
        assert_eq!(s_xtab.normal_tabs[0].items.len(), initial_tab0_count + 1);

        // 6. Verify 1-for-1 swap from Inventory onto an occupied SharedStash1 slot places displaced item on Cursor.
        let occupied_item = s_xtab.normal_tabs[0].items[0].clone();
        let swap_src_idx = v_xtab
            .items
            .iter()
            .find(|c| c.container == ContainerKind::Inventory && c.width == 1 && c.height == 1)
            .expect("1x1 inventory item")
            .index;
        let swap_env = session.apply_intent(UiIntent::MoveItem {
            item_index: swap_src_idx,
            target_container: ContainerKind::SharedStash1,
            x: occupied_item.x,
            y: occupied_item.y,
        });
        assert!(swap_env.ok, "Swap onto SharedStash1 failed: {:?}", swap_env.rejection);
        let v_swapped = swap_env.session.unwrap();
        assert!(
            v_swapped.items.iter().any(|c| c.container == ContainerKind::Cursor && c.code == occupied_item.code),
            "displaced shared stash item must move to Cursor"
        );
        // Undo the swap to restore non-cursor state before semantic serialization test.
        let after_swap_undo = session.apply_intent(UiIntent::Undo);
        assert!(after_swap_undo.ok);

        // 7. Move item back from SharedStash1 -> Inventory.
        let back_shared_idx = after_swap_undo
            .session
            .as_ref()
            .unwrap()
            .shared_stash
            .as_ref()
            .unwrap()
            .normal_tabs[0]
            .items
            .last()
            .unwrap()
            .index;
        let back_env = session.apply_intent(UiIntent::QuickMoveItem {
            item_index: back_shared_idx,
            target_container: ContainerKind::Inventory,
        });
        assert!(back_env.ok, "QuickMove back to Inventory failed: {:?}", back_env.rejection);
        let v_back = back_env.session.unwrap();
        assert_eq!(v_back.items.len(), initial_player_count);
        assert_eq!(v_back.shared_stash.as_ref().unwrap().normal_tabs[0].items.len(), initial_tab0_count);

        // 8. Verify semantic .d2i serialization works cleanly on the mutated shared stash.
        let huffman = HuffmanTree::new();
        let bytes = session
            .shared_stash
            .as_ref()
            .unwrap()
            .to_bytes_semantic(&huffman)
            .expect("semantic .d2i serialize after roundtrip cross-transfer");
        let reparsed = crate::domain::stash::SharedStash::from_bytes(&bytes, &huffman)
            .expect("reparse semantic .d2i");
        assert_eq!(
            reparsed.to_bytes_semantic(&huffman).expect("idempotent reserialize"),
            bytes
        );
    }

    #[test]
    fn shared_stash_slice2_delete_duplicate_shop_dispose_and_undo_redo() {
        let mut session = load_test_session();
        let stash_path = Path::new(env!("CARGO_MANIFEST_DIR")).join(
            "tests/fixtures/savegames/gameplay/shared_stash/ModernSharedStashSoftCoreV2.d2i",
        );
        let stash_bytes = std::fs::read(&stash_path).expect("read shared stash fixture");
        session
            .load_shared_stash_bytes(
                &stash_bytes,
                "ModernSharedStashSoftCoreV2.d2i",
                Some(stash_path.to_string_lossy().into_owned()),
            )
            .expect("load shared stash");

        let v0 = session.project();
        let s0 = v0.shared_stash.as_ref().expect("shared stash view");
        let initial_tab0 = s0.normal_tabs[0].items.len();
        assert!(initial_tab0 > 0);
        let target_idx = s0.normal_tabs[0].items[0].index;

        // 1. Duplicate shared stash item into the same tab and verify Undo/Redo.
        let dup_env = session.apply_intent(UiIntent::DuplicateItem {
            item_index: target_idx,
        });
        assert!(dup_env.ok, "DuplicateItem failed: {:?}", dup_env.rejection);
        let v_dup = dup_env.session.unwrap();
        let s_dup = v_dup.shared_stash.as_ref().unwrap();
        assert_eq!(s_dup.normal_tabs[0].items.len(), initial_tab0 + 1);
        assert!(s_dup.dirty);

        let undo_dup = session.apply_intent(UiIntent::Undo);
        assert!(undo_dup.ok);
        assert_eq!(
            undo_dup
                .session
                .as_ref()
                .unwrap()
                .shared_stash
                .as_ref()
                .unwrap()
                .normal_tabs[0]
                .items
                .len(),
            initial_tab0
        );

        let redo_dup = session.apply_intent(UiIntent::Redo);
        assert!(redo_dup.ok);
        assert_eq!(
            redo_dup
                .session
                .as_ref()
                .unwrap()
                .shared_stash
                .as_ref()
                .unwrap()
                .normal_tabs[0]
                .items
                .len(),
            initial_tab0 + 1
        );

        // 2. DeleteItem on virtual index removes item and Undo/Redo restores/reapplies.
        let del_idx = redo_dup
            .session
            .as_ref()
            .unwrap()
            .shared_stash
            .as_ref()
            .unwrap()
            .normal_tabs[0]
            .items
            .last()
            .unwrap()
            .index;
        let del_env = session.apply_intent(UiIntent::DeleteItem {
            item_index: del_idx,
        });
        assert!(del_env.ok, "DeleteItem failed: {:?}", del_env.rejection);
        assert_eq!(
            del_env
                .session
                .as_ref()
                .unwrap()
                .shared_stash
                .as_ref()
                .unwrap()
                .normal_tabs[0]
                .items
                .len(),
            initial_tab0
        );
        let undo_del = session.apply_intent(UiIntent::Undo);
        assert!(undo_del.ok);
        assert_eq!(
            undo_del
                .session
                .as_ref()
                .unwrap()
                .shared_stash
                .as_ref()
                .unwrap()
                .normal_tabs[0]
                .items
                .len(),
            initial_tab0 + 1
        );

        // 3. MoveItem to Shop disposes the shared stash item and Undo restores it.
        let shop_env = session.apply_intent(UiIntent::MoveItem {
            item_index: del_idx,
            target_container: ContainerKind::Shop,
            x: 0,
            y: 0,
        });
        assert!(shop_env.ok, "Shop dispose failed: {:?}", shop_env.rejection);
        assert_eq!(
            shop_env
                .session
                .as_ref()
                .unwrap()
                .shared_stash
                .as_ref()
                .unwrap()
                .normal_tabs[0]
                .items
                .len(),
            initial_tab0
        );
        let undo_shop = session.apply_intent(UiIntent::Undo);
        assert!(undo_shop.ok);
        assert_eq!(
            undo_shop
                .session
                .as_ref()
                .unwrap()
                .shared_stash
                .as_ref()
                .unwrap()
                .normal_tabs[0]
                .items
                .len(),
            initial_tab0 + 1
        );

        // 4. Full tab rejects DuplicateItem with no_free_slot without mutating stash.
        let sample_item = session
            .shared_stash
            .as_ref()
            .unwrap()
            .tab_items(0)
            .unwrap()[0]
            .clone();
        while let Some((fx, fy)) = session
            .shared_stash
            .as_ref()
            .unwrap()
            .find_free_slot(0, 1, 1)
            .unwrap()
        {
            let mut filler = sample_item.clone();
            filler.code = "rin ".to_string();
            session
                .shared_stash
                .as_mut()
                .unwrap()
                .insert_item(0, filler, Some((fx, fy)))
                .unwrap();
        }
        let full_count = session
            .shared_stash
            .as_ref()
            .unwrap()
            .tab_items(0)
            .unwrap()
            .len();
        let full_dup = session.apply_intent(UiIntent::DuplicateItem {
            item_index: SHARED_STASH_INDEX_BASE,
        });
        assert!(!full_dup.ok);
        assert_eq!(
            full_dup.rejection.as_ref().map(|r| r.raw_code.as_str()),
            Some("no_free_slot")
        );
        assert_eq!(
            session
                .shared_stash
                .as_ref()
                .unwrap()
                .tab_items(0)
                .unwrap()
                .len(),
            full_count
        );

        // Undo back to the valid duplicated state and verify semantic roundtrip.
        let _ = session.apply_intent(UiIntent::Undo);
        let huffman = HuffmanTree::new();
        let bytes = session
            .shared_stash
            .as_ref()
            .unwrap()
            .to_bytes_semantic(&huffman)
            .expect("semantic serialize after slice 2 ops");
        let reparsed = crate::domain::stash::SharedStash::from_bytes(&bytes, &huffman)
            .expect("reparse semantic .d2i");
        assert_eq!(
            reparsed.to_bytes_semantic(&huffman).expect("idempotent reserialize"),
            bytes
        );
    }

    #[test]
    fn shared_stash_slice3_item_forge_draft_edit_discard_apply_undo_and_roundtrip() {
        let mut session = load_test_session();
        let stash_path = Path::new(env!("CARGO_MANIFEST_DIR")).join(
            "tests/fixtures/savegames/gameplay/shared_stash/ModernSharedStashSoftCoreV2.d2i",
        );
        let stash_bytes = std::fs::read(&stash_path).expect("read shared stash fixture");
        session
            .load_shared_stash_bytes(
                &stash_bytes,
                "ModernSharedStashSoftCoreV2.d2i",
                Some(stash_path.to_string_lossy().into_owned()),
            )
            .expect("load shared stash");

        let v0 = session.project();
        let s0 = v0.shared_stash.as_ref().expect("shared stash view");
        let (tab_idx, editable_card) = s0
            .normal_tabs
            .iter()
            .enumerate()
            .find_map(|(t_idx, tab)| {
                tab.items
                    .iter()
                    .find(|c| {
                        c.edit_policy == ItemEditPolicy::Editable
                            && c.is_identified
                            && c.defense.is_some_and(|d| d < 1000)
                    })
                    .cloned()
                    .map(|c| (t_idx, c))
            })
            .expect("editable identified item with defense in shared stash");
        let item_index = editable_card.index;
        let orig_def = editable_card.defense.expect("defense");
        let new_def = orig_def + 1;

        // 1. OpenItemForgeDraft succeeds for shared stash virtual item index.
        let open_env = session.apply_intent(UiIntent::OpenItemForgeDraft { item_index });
        assert!(open_env.ok, "OpenItemForgeDraft failed: {:?}", open_env.rejection);
        let v_open = open_env.session.unwrap();
        let draft_open = v_open.active_item_draft.as_ref().expect("active draft");
        assert_eq!(draft_open.item_index, item_index);
        assert_eq!(draft_open.card.index, item_index);
        assert!(!draft_open.dirty);

        // Moving the item while draft is active must be rejected.
        let blocked_move = session.apply_intent(UiIntent::QuickMoveItem {
            item_index,
            target_container: ContainerKind::Inventory,
        });
        assert!(!blocked_move.ok);
        assert_eq!(
            blocked_move.rejection.as_ref().map(|r| r.raw_code.as_str()),
            Some("forge_draft_active_on_move_item")
        );

        // 2. Edit draft (adjust defense) -> draft is dirty, backing shared stash item untouched.
        let edit_env = session.apply_intent(UiIntent::MutateItemBase {
            item_index,
            defense: Some(new_def),
            current_durability: None,
            max_durability: None,
            quantity: None,
            is_ethereal: None,
        });
        assert!(edit_env.ok, "MutateItemBase on draft failed: {:?}", edit_env.rejection);
        let v_edit = edit_env.session.unwrap();
        let draft_edit = v_edit.active_item_draft.as_ref().expect("active draft after edit");
        assert!(draft_edit.dirty);
        assert_eq!(draft_edit.card.defense, Some(new_def));
        assert!(!v_edit.shared_stash.as_ref().unwrap().dirty);
        assert_eq!(
            v_edit.shared_stash.as_ref().unwrap().normal_tabs[tab_idx]
                .items
                .iter()
                .find(|c| c.index == item_index)
                .unwrap()
                .defense,
            Some(orig_def)
        );

        // 3. DiscardItemForgeDraft preserves original shared stash cleanly.
        let discard_env = session.apply_intent(UiIntent::DiscardItemForgeDraft);
        assert!(discard_env.ok);
        let v_disc = discard_env.session.unwrap();
        assert!(v_disc.active_item_draft.is_none());
        assert!(!v_disc.shared_stash.as_ref().unwrap().dirty);

        // 4. Re-open, edit, and ApplyItemForgeDraft -> shared stash becomes dirty and updated.
        assert!(
            session
                .apply_intent(UiIntent::OpenItemForgeDraft { item_index })
                .ok
        );
        assert!(
            session
                .apply_intent(UiIntent::MutateItemBase {
                    item_index,
                    defense: Some(new_def),
                    current_durability: None,
                    max_durability: None,
                    quantity: None,
                    is_ethereal: None,
                })
                .ok
        );
        let apply_env = session.apply_intent(UiIntent::ApplyItemForgeDraft);
        assert!(apply_env.ok, "ApplyItemForgeDraft failed: {:?}", apply_env.rejection);
        let v_applied = apply_env.session.unwrap();
        assert!(v_applied.active_item_draft.is_none());
        assert!(v_applied.shared_stash.as_ref().unwrap().dirty);
        assert_eq!(
            v_applied.shared_stash.as_ref().unwrap().normal_tabs[tab_idx]
                .items
                .iter()
                .find(|c| c.index == item_index)
                .unwrap()
                .defense,
            Some(new_def)
        );

        // 5. Undo reverts the applied edit and dirty flag; Redo reapplies it.
        let undo_env = session.apply_intent(UiIntent::Undo);
        assert!(undo_env.ok);
        let v_undo = undo_env.session.unwrap();
        assert!(!v_undo.shared_stash.as_ref().unwrap().dirty);
        assert_eq!(
            v_undo.shared_stash.as_ref().unwrap().normal_tabs[tab_idx]
                .items
                .iter()
                .find(|c| c.index == item_index)
                .unwrap()
                .defense,
            Some(orig_def)
        );

        let redo_env = session.apply_intent(UiIntent::Redo);
        assert!(redo_env.ok);
        let v_redo = redo_env.session.unwrap();
        assert!(v_redo.shared_stash.as_ref().unwrap().dirty);
        assert_eq!(
            v_redo.shared_stash.as_ref().unwrap().normal_tabs[tab_idx]
                .items
                .iter()
                .find(|c| c.index == item_index)
                .unwrap()
                .defense,
            Some(new_def)
        );

        // 6. Semantic .d2i roundtrip after Item Forge apply is idempotent.
        let huffman = HuffmanTree::new();
        let bytes = session
            .shared_stash
            .as_ref()
            .unwrap()
            .to_bytes_semantic(&huffman)
            .expect("semantic serialize after slice 3 forge apply");
        let reparsed = crate::domain::stash::SharedStash::from_bytes(&bytes, &huffman)
            .expect("reparse semantic .d2i");
        assert_eq!(
            reparsed.to_bytes_semantic(&huffman).expect("idempotent reserialize"),
            bytes
        );
    }
}
