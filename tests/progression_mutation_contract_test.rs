//! Integration tests for waypoint mutation contract pipeline.

use d2r_core::domain::contracts::{DifficultyLevel, WaypointMutationContract, WaypointWireDto};
use d2r_core::save::{Save, apply_waypoint_mutation};
use std::fs;
use std::path::Path;

fn load_fixture(rel_path: &str) -> Vec<u8> {
    let manifest_dir = env!("CARGO_MANIFEST_DIR");
    let full_path = Path::new(manifest_dir).join(rel_path);
    fs::read(&full_path)
        .unwrap_or_else(|_| panic!("Failed to read fixture: {}", full_path.display()))
}

#[test]
fn test_unlock_all_waypoints_on_fixture() {
    let original_bytes = load_fixture("tests/fixtures/savegames/original/amazon_empty.d2s");

    let wire_dto = WaypointWireDto {
        difficulty: Some(0), // Normal difficulty
        unlock_all: true,
        activate_waypoints: Vec::new(),
    };

    let contract = WaypointMutationContract::try_from(wire_dto)
        .expect("WaypointWireDto should parse into contract");

    let modified_bytes = apply_waypoint_mutation(&original_bytes, &contract)
        .expect("Waypoint mutation should succeed");

    // Verify roundtrip parsing and checksum
    let modified_save = Save::from_bytes(&modified_bytes).expect("Save should parse cleanly");
    assert_eq!(modified_save.header.magic, 0xAA55AA55);

    // Verify waypoints are activated
    let map = d2r_core::save::map_core_sections(&modified_bytes).expect("Map should succeed");
    let ws_pos = map.ws_pos.expect("WS should be present");
    let w4_pos = map.w4_pos.expect("w4 should be present");

    let wp_set = d2r_core::domain::progression::WaypointSet::from_bytes(
        &modified_bytes[ws_pos..w4_pos],
        0, // Normal
        ws_pos,
        true,
    );

    // Assert that waypoints in Normal are all active
    for wp in wp_set.waypoints() {
        assert!(
            wp.is_active(),
            "Waypoint '{}' should be active in Normal",
            wp.name()
        );
    }
}

#[test]
fn test_selective_waypoint_activation() {
    let original_bytes = load_fixture("tests/fixtures/savegames/original/amazon_empty.d2s");

    let wire_dto = WaypointWireDto {
        difficulty: Some(0), // Normal
        unlock_all: false,
        activate_waypoints: vec![
            "Act 1 - Wilderness 2".to_string(), // Cold Plains
            "Act 2 - Desert 2".to_string(),     // Lut Gholein desert
        ],
    };

    let contract = WaypointMutationContract::try_from(wire_dto).unwrap();
    let modified_bytes = apply_waypoint_mutation(&original_bytes, &contract).unwrap();

    let map = d2r_core::save::map_core_sections(&modified_bytes).unwrap();
    let ws_pos = map.ws_pos.unwrap();
    let w4_pos = map.w4_pos.unwrap();

    let wp_set = d2r_core::domain::progression::WaypointSet::from_bytes(
        &modified_bytes[ws_pos..w4_pos],
        0,
        ws_pos,
        true,
    );

    let wp_cold_plains = wp_set.find_by_name("Act 1 - Wilderness 2").unwrap();
    assert!(wp_cold_plains.is_active());

    let wp_desert = wp_set.find_by_name("Act 2 - Desert 2").unwrap();
    assert!(wp_desert.is_active());

    // Act 1 Catacombs 2 was not activated
    let wp_catacombs = wp_set.find_by_name("Act 1 - Catacombs 2").unwrap();
    assert!(!wp_catacombs.is_active());
}

#[test]
fn test_selective_waypoint_activation_enforces_town_invariant_and_witness() {
    use d2r_core::domain::contracts::{
        SaveMutationDto, SaveMutationPipeline, SaveMutationValidator,
    };
    use d2r_core::domain::progression::waypoint::{
        WaypointHarnessMode, verify_waypoint_invariants,
    };
    use d2r_core::domain::progression::{Progression, WaypointSet};
    use d2r_core::item::HuffmanTree;

    let orig = load_fixture(
        "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_BloodRavenKilled_PreKashya.d2s",
    );
    let huffman = HuffmanTree::new();

    let dto = SaveMutationDto {
        waypoints: Some(WaypointWireDto {
            difficulty: Some(0),
            unlock_all: false,
            activate_waypoints: vec!["Act 2 - Desert 2".to_string()],
        }),
        ..Default::default()
    };
    let contract = SaveMutationValidator::validate(&dto, &orig, &huffman)
        .expect("Act 2 Desert 2 waypoint validation must succeed");
    let first = SaveMutationPipeline::execute(&orig, &contract, &huffman)
        .expect("Act 2 Desert 2 waypoint execution must succeed");

    let m_orig = d2r_core::save::map_core_sections(&orig).expect("map orig");
    let m_first = d2r_core::save::map_core_sections(&first).expect("map first");
    let ws0 = m_orig.ws_pos.expect("orig ws");
    let w40 = m_orig.w4_pos.expect("orig w4");
    let ws1 = m_first.ws_pos.expect("first ws");
    let w41 = m_first.w4_pos.expect("first w4");

    // Verify both requested Act 2 - Desert 2 and mandatory Act 2 - Town are active.
    let wp0 = WaypointSet::from_section_bytes(&first[ws1..w41], 0, true);
    let wp1 = WaypointSet::from_section_bytes(&first[ws1..w41], 1, true);
    let wp2 = WaypointSet::from_section_bytes(&first[ws1..w41], 2, true);
    assert!(wp0.find_by_name("Act 2 - Desert 2").unwrap().is_active());
    assert!(wp0.find_by_name("Act 2 - Town").unwrap().is_active());

    // Nightmare, Hell, and all non-WS sections remain byte-exact.
    assert_eq!(
        wp1,
        WaypointSet::from_section_bytes(&orig[ws0..w40], 1, true)
    );
    assert_eq!(
        wp2,
        WaypointSet::from_section_bytes(&orig[ws0..w40], 2, true)
    );
    assert_eq!(orig[16..ws0], first[16..ws1]);
    assert_eq!(orig[w40..], first[w41..]);

    // No MissingTownWaypoint violations under Free harness mode.
    let prog = Progression::from_bytes(&first, true)
        .value
        .expect("parse progression");
    let violations = verify_waypoint_invariants(
        &[wp0, wp1, wp2],
        &prog.quests,
        0,
        0,
        true,
        WaypointHarnessMode::Free,
    );
    assert!(
        violations.is_empty(),
        "unexpected waypoint violations: {violations:?}"
    );

    // Replaying the same request is idempotent 0-diff.
    let second_contract = SaveMutationValidator::validate(&dto, &first, &huffman)
        .expect("replayed waypoint validation must succeed");
    let second = SaveMutationPipeline::execute(&first, &second_contract, &huffman)
        .expect("replayed waypoint execution must succeed");
    assert_eq!(
        second, first,
        "replaying waypoint activation must be 0-diff"
    );

    if let Ok(dir) = std::env::var("D2R_CYCLE172_WITNESS_DIR") {
        let dir = Path::new(&dir);
        fs::create_dir_all(dir).expect("create witness dir");
        fs::write(dir.join("01_waypoint_town_invariant_symmetry.d2s"), &first)
            .expect("write Cycle 172 witness save");
    }
}

#[test]
fn test_classic_save_rejects_act5_waypoint_instead_of_silently_dropping() {
    use d2r_core::domain::contracts::{
        ProgressionContractError, SaveMutationDto, SaveMutationValidator,
    };
    use d2r_core::domain::header::axiom::{EXPANSION_FLAG_OFFSET, is_expansion_save};
    use d2r_core::item::HuffmanTree;

    // All committed fixtures are version 105 (always Expansion in is_expansion_save),
    // so build a synthetic Classic v99 copy in memory to exercise the non-Expansion path.
    let mut classic = load_fixture("tests/fixtures/savegames/retail/amazon_initial.d2s");
    classic[4..8].copy_from_slice(&99u32.to_le_bytes());
    classic[EXPANSION_FLAG_OFFSET] &= !0x20;
    d2r_core::save::finalize_save_bytes(&mut classic, false).expect("finalize classic checksum");
    assert!(!is_expansion_save(&classic), "fixture must be Classic mode");

    let huffman = HuffmanTree::new();

    // Act 5 waypoint must be rejected by both SaveMutationValidator and direct executor.
    let act5_dto = SaveMutationDto {
        waypoints: Some(WaypointWireDto {
            difficulty: Some(0),
            unlock_all: false,
            activate_waypoints: vec!["Act 5 - Town".to_string()],
        }),
        ..Default::default()
    };
    let err = SaveMutationValidator::validate(&act5_dto, &classic, &huffman)
        .expect_err("Classic save must reject Act 5 waypoint");
    assert_eq!(err.code, 422);
    assert_eq!(err.errors["activate_waypoints"][0].code, "invalid_mode");

    let act5_contract = WaypointMutationContract::try_from(WaypointWireDto {
        difficulty: Some(0),
        unlock_all: false,
        activate_waypoints: vec!["Act 5 - Town".to_string()],
    })
    .unwrap();
    let direct_err = d2r_core::save::try_apply_waypoint_mutation(&classic, &act5_contract)
        .expect_err("direct executor must reject Act 5 waypoint on Classic save");
    assert_eq!(
        direct_err,
        ProgressionContractError::ExpansionWaypointOnClassicSave("Act 5 - Town".to_string())
    );

    // Classic-legal waypoint passes validation (map_core_sections only locates WS/w4 for v105,
    // so execution on the synthetic v99 buffer is outside current coverage).
    let valid_dto = SaveMutationDto {
        waypoints: Some(WaypointWireDto {
            difficulty: Some(0),
            unlock_all: false,
            activate_waypoints: vec!["Act 2 - Desert 2".to_string()],
        }),
        ..Default::default()
    };
    assert!(
        SaveMutationValidator::validate(&valid_dto, &classic, &huffman).is_ok(),
        "Classic save must allow Act 2 waypoint"
    );
}
