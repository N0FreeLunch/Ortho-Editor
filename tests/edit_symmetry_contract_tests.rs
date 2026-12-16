use d2r_core::projection::symmetry_fidelity::UniqueConversionSymmetryContract;
use d2r_core::projection::{
    EditSymmetryContractRow, compute_edit_symmetry_fidelity, edit_symmetry_contracts,
};

#[test]
fn compile_fail() {
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/compile_fail/edit_symmetry_contract_invalid.rs");
}

#[test]
fn generated_constants_and_explicit_registry_match_declared_surfaces() {
    assert_eq!(
        UniqueConversionSymmetryContract::SYMMETRY_METRIC_VERSION,
        "edit_symmetry_v1"
    );
    assert_eq!(
        UniqueConversionSymmetryContract::SYMMETRY_LEVEL,
        "L4_multi_witness_symmetry"
    );
    assert_eq!(
        UniqueConversionSymmetryContract::SYMMETRY_EPISTEMIC_STATUS,
        "provisional"
    );
    assert_eq!(
        UniqueConversionSymmetryContract::SYMMETRY_GAME_CONFIRMATION,
        "unobserved"
    );

    let contracts = edit_symmetry_contracts();
    assert_eq!(contracts.len(), 8);
    assert_eq!(contracts[0].surface, "unique_conversion");
    assert_eq!(contracts[1].surface, "char_xp_and_skill_reset");
    assert_eq!(contracts[2].surface, "socket_rune_and_all_diff");
    assert_eq!(contracts[3].surface, "shop_and_merc_lifecycle");
    assert_eq!(contracts[4].surface, "runeword_manufacture");
    assert_eq!(contracts[5].surface, "crafted_manufacture");
    assert_eq!(contracts[6].surface, "superior_manufacture");
    assert_eq!(contracts[7].surface, "item_base_and_effective_durability");
    assert!(
        contracts
            .iter()
            .all(|row| row.symmetry_level == "L4_multi_witness_symmetry")
    );
}

#[test]
fn fidelity_scoring_enforces_tier_caps_falsified_zero_and_invariant_gate() {
    let contracts = edit_symmetry_contracts();

    // All 8 registered contracts are L4_multi_witness_symmetry (80.0 each) when the gate passes.
    let report = compute_edit_symmetry_fidelity(contracts, true);
    assert_eq!(report.metric_version, "edit_symmetry_v1");
    assert_eq!(report.evidence_level, "declaration-only");
    assert!(report.invariant_gate_passed);
    assert_eq!(report.surface_count, 8);
    assert_eq!(report.game_confirmed_count, 0);
    assert_eq!(report.falsified_count, 0);
    assert!((report.effective_fidelity_pct - 80.0).abs() < 1e-9);
    let json = serde_json::to_string(&report).expect("serialize report");
    assert!(json.contains("\"evidence_level\":\"declaration-only\""));

    // A failing domain-invariant gate forces the score to 0.0 regardless of static declarations.
    let gate_failed = compute_edit_symmetry_fidelity(contracts, false);
    assert!(!gate_failed.invariant_gate_passed);
    assert_eq!(gate_failed.effective_fidelity_pct, 0.0);

    // Empty registry reports 0.0.
    let empty_report = compute_edit_symmetry_fidelity(&[], true);
    assert_eq!(empty_report.effective_fidelity_pct, 0.0);

    // Falsified row scores 0.0 even if declared at L5; awaiting_counterexample caps at 95.0;
    // near_truth + confirmed reaches 100.0.
    let falsified = EditSymmetryContractRow::new(
        "edit_symmetry_v1",
        "s1",
        "d2r_v3",
        "L5_structural_invariant",
        "falsified",
        "unobserved",
        "owner_1",
    );
    assert_eq!(
        compute_edit_symmetry_fidelity(&[falsified], true).effective_fidelity_pct,
        0.0
    );

    let awaiting = EditSymmetryContractRow::new(
        "edit_symmetry_v1",
        "s2",
        "d2r_v3",
        "L5_structural_invariant",
        "awaiting_counterexample",
        "unobserved",
        "owner_2",
    );
    assert_eq!(
        compute_edit_symmetry_fidelity(&[awaiting], true).effective_fidelity_pct,
        95.0
    );

    let near_truth = EditSymmetryContractRow::new(
        "edit_symmetry_v1",
        "s3",
        "dual",
        "L5_structural_invariant",
        "near_truth",
        "confirmed",
        "owner_3",
    );
    let confirmed_report = compute_edit_symmetry_fidelity(&[near_truth], true);
    assert_eq!(confirmed_report.game_confirmed_count, 1);
    assert_eq!(confirmed_report.effective_fidelity_pct, 100.0);
}
