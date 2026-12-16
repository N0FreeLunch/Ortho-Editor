//! Explicit edit-symmetry contract registry and harness-conditioned fidelity calculator.

use std::collections::BTreeMap;

use d2r_macros::edit_symmetry_contract;
use serde::Serialize;

/// Static contract metadata emitted by `#[edit_symmetry_contract]` markers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct EditSymmetryContractRow {
    pub metric_version: &'static str,
    pub surface: &'static str,
    pub dialect: &'static str,
    pub symmetry_level: &'static str,
    pub epistemic_status: &'static str,
    pub game_confirmation: &'static str,
    pub owner: &'static str,
}

impl EditSymmetryContractRow {
    #[allow(clippy::too_many_arguments)]
    pub const fn new(
        metric_version: &'static str,
        surface: &'static str,
        dialect: &'static str,
        symmetry_level: &'static str,
        epistemic_status: &'static str,
        game_confirmation: &'static str,
        owner: &'static str,
    ) -> Self {
        Self {
            metric_version,
            surface,
            dialect,
            symmetry_level,
            epistemic_status,
            game_confirmation,
            owner,
        }
    }
}

/// Unique conversion (`ConvertItemToUnique`) and effect restore (`RestoreUniqueEffect`) symmetry surface.
#[edit_symmetry_contract(
    metric_version = "edit_symmetry_v1",
    surface = "unique_conversion",
    dialect = "d2r_v3",
    symmetry_level = "L4_multi_witness_symmetry",
    epistemic_status = "provisional",
    game_confirmation = "unobserved",
    owner = "unique_conversion_symmetry"
)]
pub struct UniqueConversionSymmetryContract;

/// Character XP (`SetCharacterExperience`/`RestoreOriginalExperience`) and stat/skill reset symmetry surface.
#[edit_symmetry_contract(
    metric_version = "edit_symmetry_v1",
    surface = "char_xp_and_skill_reset",
    dialect = "d2r_v3",
    symmetry_level = "L4_multi_witness_symmetry",
    epistemic_status = "provisional",
    game_confirmation = "unobserved",
    owner = "character_xp_and_skill_reset_symmetry"
)]
pub struct CharXpSkillResetSymmetryContract;

/// Socket rune insert/clear and all-difficulty quest/waypoint toggle symmetry surface.
#[edit_symmetry_contract(
    metric_version = "edit_symmetry_v1",
    surface = "socket_rune_and_all_diff",
    dialect = "d2r_v3",
    symmetry_level = "L4_multi_witness_symmetry",
    epistemic_status = "provisional",
    game_confirmation = "unobserved",
    owner = "socket_rune_and_all_diff_symmetry"
)]
pub struct SocketRuneAllDiffSymmetryContract;

/// Shop reroll/buy/spawn, temp dock quick-move/clear, and mercenary lifecycle symmetry surface.
#[edit_symmetry_contract(
    metric_version = "edit_symmetry_v1",
    surface = "shop_and_merc_lifecycle",
    dialect = "d2r_v3",
    symmetry_level = "L4_multi_witness_symmetry",
    epistemic_status = "provisional",
    game_confirmation = "unobserved",
    owner = "shop_and_merc_lifecycle_symmetry"
)]
pub struct ShopMercLifecycleSymmetryContract;

/// Explicit Runeword template manufacturing (`RollRuneword`) and saved-ID witness symmetry surface.
#[edit_symmetry_contract(
    metric_version = "edit_symmetry_v1",
    surface = "runeword_manufacture",
    dialect = "d2r_v3",
    symmetry_level = "L4_multi_witness_symmetry",
    epistemic_status = "provisional",
    game_confirmation = "unobserved",
    owner = "runeword_manufacture_symmetry"
)]
pub struct RunewordManufactureSymmetryContract;

/// Explicit Crafted recipe (`RollCrafted`) fixed-effect and affix symmetry surface.
#[edit_symmetry_contract(
    metric_version = "edit_symmetry_v1",
    surface = "crafted_manufacture",
    dialect = "d2r_v3",
    symmetry_level = "L4_multi_witness_symmetry",
    epistemic_status = "provisional",
    game_confirmation = "unobserved",
    owner = "crafted_manufacture_symmetry"
)]
pub struct CraftedManufactureSymmetryContract;

/// Explicit Superior subtype (`RollSuperior`) defense/durability/damage symmetry surface.
#[edit_symmetry_contract(
    metric_version = "edit_symmetry_v1",
    surface = "superior_manufacture",
    dialect = "d2r_v3",
    symmetry_level = "L4_multi_witness_symmetry",
    epistemic_status = "provisional",
    game_confirmation = "unobserved",
    owner = "superior_manufacture_symmetry"
)]
pub struct SuperiorManufactureSymmetryContract;

/// Base vs effective max durability (`MutateItemBase`, `ItemBoundaryValidator`, `repair_all`) symmetry surface.
#[edit_symmetry_contract(
    metric_version = "edit_symmetry_v1",
    surface = "item_base_and_effective_durability",
    dialect = "d2r_v3",
    symmetry_level = "L4_multi_witness_symmetry",
    epistemic_status = "provisional",
    game_confirmation = "unobserved",
    owner = "item_base_durability_symmetry"
)]
pub struct ItemBaseDurabilitySymmetryContract;

macro_rules! contract_row {
    ($marker:ty) => {
        EditSymmetryContractRow::new(
            <$marker>::SYMMETRY_METRIC_VERSION,
            <$marker>::SYMMETRY_SURFACE,
            <$marker>::SYMMETRY_DIALECT,
            <$marker>::SYMMETRY_LEVEL,
            <$marker>::SYMMETRY_EPISTEMIC_STATUS,
            <$marker>::SYMMETRY_GAME_CONFIRMATION,
            <$marker>::SYMMETRY_OWNER,
        )
    };
}

const EDIT_SYMMETRY_CONTRACTS: [EditSymmetryContractRow; 8] = [
    contract_row!(UniqueConversionSymmetryContract),
    contract_row!(CharXpSkillResetSymmetryContract),
    contract_row!(SocketRuneAllDiffSymmetryContract),
    contract_row!(ShopMercLifecycleSymmetryContract),
    contract_row!(RunewordManufactureSymmetryContract),
    contract_row!(CraftedManufactureSymmetryContract),
    contract_row!(SuperiorManufactureSymmetryContract),
    contract_row!(ItemBaseDurabilitySymmetryContract),
];

/// Returns the explicit registry of declared edit-symmetry contracts.
pub fn edit_symmetry_contracts() -> &'static [EditSymmetryContractRow] {
    &EDIT_SYMMETRY_CONTRACTS
}

/// Summary report separating declaration metadata from runtime invariant-gate status.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EditSymmetryFidelityReport {
    pub metric_version: &'static str,
    pub evidence_level: &'static str,
    pub invariant_gate_passed: bool,
    pub surface_count: usize,
    pub game_confirmed_count: usize,
    pub falsified_count: usize,
    pub level_counts: BTreeMap<String, usize>,
    pub epistemic_counts: BTreeMap<String, usize>,
    pub effective_fidelity_pct: f64,
}

fn score_contract_row(row: &EditSymmetryContractRow) -> f64 {
    if row.epistemic_status == "falsified" {
        return 0.0;
    }
    match row.symmetry_level {
        "L1_projection_state" => 20.0,
        "L2_save_roundtrip" => 40.0,
        "L3_single_bit_invariant" => 60.0,
        "L4_multi_witness_symmetry" => 80.0,
        "L5_structural_invariant" => {
            if row.epistemic_status == "near_truth" && row.game_confirmation == "confirmed" {
                100.0
            } else {
                95.0
            }
        }
        _ => 0.0,
    }
}

/// Computes tiered edit-symmetry fidelity conditioned on passing domain invariants.
pub fn compute_edit_symmetry_fidelity(
    contracts: &[EditSymmetryContractRow],
    invariant_gate_passed: bool,
) -> EditSymmetryFidelityReport {
    let mut level_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut epistemic_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut game_confirmed_count = 0usize;
    let mut falsified_count = 0usize;
    let mut score_sum = 0.0f64;

    for row in contracts {
        *level_counts
            .entry(row.symmetry_level.to_string())
            .or_insert(0) += 1;
        *epistemic_counts
            .entry(row.epistemic_status.to_string())
            .or_insert(0) += 1;
        if row.game_confirmation == "confirmed" {
            game_confirmed_count += 1;
        }
        if row.epistemic_status == "falsified" {
            falsified_count += 1;
        }
        score_sum += score_contract_row(row);
    }

    let surface_count = contracts.len();
    let effective_fidelity_pct = if !invariant_gate_passed || surface_count == 0 {
        0.0
    } else {
        score_sum / (surface_count as f64)
    };

    EditSymmetryFidelityReport {
        metric_version: "edit_symmetry_v1",
        evidence_level: "declaration-only",
        invariant_gate_passed,
        surface_count,
        game_confirmed_count,
        falsified_count,
        level_counts,
        epistemic_counts,
        effective_fidelity_pct,
    }
}
