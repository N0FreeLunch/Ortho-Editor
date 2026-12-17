use d2r_core::domain::contracts::{
    CharacterBoundaryValidator, CharacterMutationContract, CharacterSnapshot, CharacterWireDto,
    ContractError, NumericOp,
};
use d2r_core::item::HuffmanTree;
use d2r_core::projection::{CharacterField, EditorSession, UiIntent};
use d2r_core::save::{Save, apply_character_mutation};
use std::fs;
use std::path::PathBuf;

mod common;
use common::repo_path;

fn load_fixture(relative: &str) -> Vec<u8> {
    fs::read(repo_path(relative)).expect("fixture should be readable")
}

#[test]
fn test_character_mutation_pipeline_on_fixture() {
    let original_bytes = load_fixture("tests/fixtures/savegames/original/amazon_empty.d2s");
    let original_save = Save::from_bytes(&original_bytes).expect("original save should parse");
    assert_eq!(original_save.header.char_level, 1);
    assert_eq!(original_save.header.char_name, "TESTAMAZON");

    // 1. Create external Wire DTO with mutations
    let wire_dto = CharacterWireDto {
        name: Some("VALKYRIE".to_string()),
        level: Some(NumericOp::Set(99)),
        strength: Some(NumericOp::Set(350)),
        dexterity: Some(NumericOp::Set(250)),
        vitality: Some(NumericOp::Set(400)),
        energy: Some(NumericOp::Set(50)),
        stat_points: Some(NumericOp::Set(15)),
        gold_character: Some(NumericOp::Set(500_000)),
        gold_stash: Some(NumericOp::Set(2_500_000)),
        experience: Some(NumericOp::Set(3_520_485_254)),
    };

    // 2. Parse into domain mutation contract ("Parse, don't validate")
    let contract = CharacterMutationContract::try_from(wire_dto)
        .expect("Wire DTO should parse into valid contract");

    // 3. Apply mutation to raw save bytes
    let huffman = HuffmanTree::new();
    let modified_bytes = apply_character_mutation(&original_bytes, &contract, &huffman)
        .expect("Character mutation application should succeed");

    // 4. Verify modified save header and attributes
    let modified_save =
        Save::from_bytes(&modified_bytes).expect("Modified save should parse successfully");

    assert_eq!(modified_save.header.char_level, 99);
    assert_eq!(modified_save.header.char_name, "VALKYRIE");

    // Verify attribute section values
    let map =
        d2r_core::save::map_core_sections(&modified_bytes).expect("Section map should succeed");
    let attrs =
        d2r_core::domain::stats::AttributeSection::parse(&modified_bytes, map.gf_pos, map.if_pos)
            .expect("Attributes should parse");

    assert_eq!(attrs.actual_value(12, true), Some(99)); // Level
    assert_eq!(attrs.actual_value(0, true), Some(350)); // Strength
    assert_eq!(attrs.actual_value(2, true), Some(250)); // Dexterity
    assert_eq!(attrs.actual_value(3, true), Some(400)); // Vitality
    assert_eq!(attrs.actual_value(1, true), Some(50)); // Energy
    assert_eq!(attrs.actual_value(4, true), Some(15)); // Stat Points
    assert_eq!(attrs.actual_value(14, true), Some(500_000)); // Gold Character
    assert_eq!(attrs.actual_value(15, true), Some(2_500_000)); // Gold Stash

    // 5. Verify Checksum validity
    let expected_checksum = d2r_core::save::recalculate_checksum(&modified_bytes)
        .expect("checksum recalculation should succeed");
    assert_eq!(modified_save.header.checksum, expected_checksum);
}

#[test]
fn test_relative_delta_mutation_pipeline() {
    let original_bytes = load_fixture("tests/fixtures/savegames/original/amazon_empty.d2s");

    // Initial amazon stats in fixture: str=20, dex=25, vit=20, enr=15, lvl=1
    // Apply relative mutations: level +5, strength +30, dexterity -5
    let wire_dto = CharacterWireDto {
        name: None,
        level: Some(NumericOp::Add(5)),
        strength: Some(NumericOp::Add(30)),
        dexterity: Some(NumericOp::Sub(5)),
        vitality: None,
        energy: None,
        stat_points: None,
        gold_character: None,
        gold_stash: Some(NumericOp::Add(100_000)),
        experience: None,
    };

    let contract = CharacterMutationContract::try_from(wire_dto)
        .expect("Relative wire DTO should parse into contract");

    let huffman = HuffmanTree::new();
    let modified_bytes = apply_character_mutation(&original_bytes, &contract, &huffman)
        .expect("Relative mutation should apply");

    let modified_save = Save::from_bytes(&modified_bytes).expect("Save should parse");
    assert_eq!(modified_save.header.char_level, 6); // 1 + 5 = 6

    let map = d2r_core::save::map_core_sections(&modified_bytes).expect("Map should succeed");
    let attrs =
        d2r_core::domain::stats::AttributeSection::parse(&modified_bytes, map.gf_pos, map.if_pos)
            .expect("Attrs should parse");

    assert_eq!(attrs.actual_value(12, true), Some(6)); // Level: 1 + 5 = 6
    assert_eq!(attrs.actual_value(0, true), Some(50)); // Strength: 20 + 30 = 50
    assert_eq!(attrs.actual_value(2, true), Some(20)); // Dexterity: 25 - 5 = 20
    assert_eq!(attrs.actual_value(15, true), Some(100_000)); // Stash Gold: 0 + 100,000 = 100,000
}

#[test]
fn test_boundary_violations_on_fixture_fail_gracefully() {
    let original_bytes = load_fixture("tests/fixtures/savegames/original/amazon_empty.d2s");
    let huffman = HuffmanTree::new();

    // 1. Test underflow: initial dex is 25, subtracting 30 should fail (25 - 30 < 1)
    let underflow_dto = CharacterWireDto {
        dexterity: Some(NumericOp::Sub(30)),
        ..Default::default()
    };
    let contract = CharacterMutationContract::try_from(underflow_dto).unwrap();
    let err = apply_character_mutation(&original_bytes, &contract, &huffman).unwrap_err();
    assert!(
        err.to_string()
            .contains("Boundary underflow for 'dexterity'")
    );

    // 2. Test overflow: initial str is 20, adding 1010 should fail (20 + 1010 = 1030 > 1023)
    let overflow_dto = CharacterWireDto {
        strength: Some(NumericOp::Add(1010)),
        ..Default::default()
    };
    let contract = CharacterMutationContract::try_from(overflow_dto).unwrap();
    let err = apply_character_mutation(&original_bytes, &contract, &huffman).unwrap_err();
    assert!(err.to_string().contains("Boundary overflow for 'strength'"));

    // 3. Test dynamic gold character cap: level 1 max gold is 10,000. Setting 50,000 must fail.
    let gold_overflow_dto = CharacterWireDto {
        gold_character: Some(NumericOp::Set(50_000)),
        ..Default::default()
    };
    let contract = CharacterMutationContract::try_from(gold_overflow_dto).unwrap();
    let err = apply_character_mutation(&original_bytes, &contract, &huffman).unwrap_err();
    assert!(
        err.to_string()
            .contains("Boundary overflow for 'gold_character'")
    );
}

#[test]
fn level_reduction_enforces_inventory_gold_cap_symmetrically_across_validator_and_session() {
    // 1. Validator contract: lowering level without adjusting gold_character must fail if
    //    existing inventory gold exceeds (new_level * 10_000).
    let snapshot = CharacterSnapshot {
        level: 30,
        experience: 4_500_000,
        strength: 50,
        dexterity: 50,
        vitality: 50,
        energy: 25,
        stat_points: 10,
        gold_character: 150_000,
        gold_stash: 0,
    };

    let shrink_level_only = CharacterMutationContract::try_from(CharacterWireDto {
        level: Some(NumericOp::Set(10)),
        ..Default::default()
    })
    .unwrap();
    let err = CharacterBoundaryValidator::validate_mutation(&snapshot, &shrink_level_only)
        .expect_err("lowering level to 10 with 150_000 gold on hand must overflow");
    assert_eq!(
        err,
        ContractError::Overflow {
            field: "gold_character",
            current: 150_000,
            delta_or_target: 150_000,
            max: 100_000,
        }
    );

    let shrink_both = CharacterMutationContract::try_from(CharacterWireDto {
        level: Some(NumericOp::Set(10)),
        gold_character: Some(NumericOp::Set(100_000)),
        ..Default::default()
    })
    .unwrap();
    let evaluated_both =
        CharacterBoundaryValidator::validate_mutation(&snapshot, &shrink_both).unwrap();
    assert_eq!(evaluated_both.level, 10);
    assert_eq!(evaluated_both.gold_character, 100_000);

    let shrink_exact_cap = CharacterMutationContract::try_from(CharacterWireDto {
        level: Some(NumericOp::Set(15)),
        ..Default::default()
    })
    .unwrap();
    let evaluated_cap =
        CharacterBoundaryValidator::validate_mutation(&snapshot, &shrink_exact_cap).unwrap();
    assert_eq!(evaluated_cap.level, 15);
    assert_eq!(evaluated_cap.gold_character, 150_000);

    // 2. EditorSession order-independent symmetry: reload from exported save with 150_000 gold at level 30
    //    (so char_edits.gold_character is None) and verify both Level and XP reduction reject cleanly.
    let base_bytes = load_fixture("tests/fixtures/savegames/original/amazon_10_scrolls.d2s");
    let mut prep = EditorSession::from_bytes(&base_bytes, "amazon_prep.d2s").unwrap();
    assert!(
        prep.apply_intent(UiIntent::SetCharacterField {
            field: CharacterField::Level,
            value: 30,
        })
        .ok
    );
    assert!(
        prep.apply_intent(UiIntent::SetCharacterField {
            field: CharacterField::GoldCharacter,
            value: 150_000,
        })
        .ok
    );
    let mid_bytes = prep.to_save_bytes().unwrap();

    let mut session = EditorSession::from_bytes(&mid_bytes, "amazon_mid.d2s").unwrap();
    let lvl_rej = session.apply_intent(UiIntent::SetCharacterField {
        field: CharacterField::Level,
        value: 10,
    });
    assert!(!lvl_rej.ok, "lowering level to 10 with 150k gold must fail");
    assert_eq!(
        lvl_rej.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("invalid_character_mutation")
    );
    assert!(!session.project().dirty);
    assert_eq!(session.to_save_bytes().unwrap(), mid_bytes);
    assert!(!session.apply_intent(UiIntent::Undo).ok);

    let xp_rej = session.apply_intent(UiIntent::SetCharacterExperience { experience: 0.0 });
    assert!(
        !xp_rej.ok,
        "lowering XP to level 1 with 150k gold must fail"
    );
    assert_eq!(
        xp_rej.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("invalid_character_mutation")
    );
    assert!(!session.project().dirty);
    assert_eq!(session.to_save_bytes().unwrap(), mid_bytes);

    // Lowering inventory gold first allows the subsequent Level reduction and Undo preserves 0-diff.
    assert!(
        session
            .apply_intent(UiIntent::SetCharacterField {
                field: CharacterField::GoldCharacter,
                value: 100_000,
            })
            .ok
    );
    assert!(
        session
            .apply_intent(UiIntent::SetCharacterField {
                field: CharacterField::Level,
                value: 10,
            })
            .ok
    );
    let reduced_bytes = session.to_save_bytes().unwrap();
    let reloaded = EditorSession::from_bytes(&reduced_bytes, "amazon_reduced.d2s")
        .unwrap()
        .project();
    assert_eq!(reloaded.char_level, 10);
    assert_eq!(reloaded.stats.gold_inventory, 100_000);
    assert_eq!(reloaded.schema.gold_character_max, 100_000);

    if let Ok(dir) = std::env::var("D2R_CYCLE166_WITNESS_DIR") {
        let dir = PathBuf::from(dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("01_level_gold_cap_symmetry.d2s"), &reduced_bytes).unwrap();
    }

    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert_eq!(session.to_save_bytes().unwrap(), mid_bytes);
}

#[test]
fn high_u32_experience_relative_ops_and_roundtrip_symmetry() {
    use d2r_core::domain::contracts::{
        SaveMutationDto, SaveMutationPipeline, SaveMutationValidator,
    };
    use d2r_core::domain::stats::AttributeSection;
    use d2r_core::item::HuffmanTree;
    use d2r_core::save::map_core_sections;

    let fixture_path = std::path::Path::new(
        "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_BloodRavenKilled_PreKashya.d2s",
    );
    if !fixture_path.exists() {
        eprintln!("Fixture not found, skipping: {:?}", fixture_path);
        return;
    }

    let orig = fs::read(fixture_path).expect("read BloodRaven v3 fixture");
    let huffman = HuffmanTree::new();

    // 1. Set experience to Level 99 threshold (> i32::MAX) and verify raw_value roundtrip.
    let set_high_dto = SaveMutationDto {
        character: Some(CharacterWireDto {
            experience: Some(NumericOp::Set(3_520_485_254)),
            ..Default::default()
        }),
        ..Default::default()
    };
    let contract_high = SaveMutationValidator::validate(&set_high_dto, &orig, &huffman)
        .expect("set high xp validate");
    let high_xp_bytes = SaveMutationPipeline::execute(&orig, &contract_high, &huffman)
        .expect("set high xp execute");
    let m_high = map_core_sections(&high_xp_bytes).expect("map high xp");
    let attrs_high = AttributeSection::parse(&high_xp_bytes, m_high.gf_pos, m_high.if_pos)
        .expect("parse high xp attrs");
    assert_eq!(attrs_high.raw_value(13), Some(3_520_485_254));

    // 2. Add(0) from experience > i32::MAX must preserve exact whole-save 0-diff (no truncation to 0).
    let noop_dto = SaveMutationDto {
        character: Some(CharacterWireDto {
            experience: Some(NumericOp::Add(0)),
            ..Default::default()
        }),
        ..Default::default()
    };
    let contract_noop = SaveMutationValidator::validate(&noop_dto, &high_xp_bytes, &huffman)
        .expect("noop validate");
    let noop_bytes = SaveMutationPipeline::execute(&high_xp_bytes, &contract_noop, &huffman)
        .expect("noop execute");
    assert_eq!(
        noop_bytes, high_xp_bytes,
        "Add(0) on experience > i32::MAX must be 0-diff"
    );

    // 3. Sub(1_000) keeps collateral sections byte-exact and emits witness save.
    let sub_dto = SaveMutationDto {
        character: Some(CharacterWireDto {
            experience: Some(NumericOp::Sub(1_000)),
            ..Default::default()
        }),
        ..Default::default()
    };
    let contract_sub =
        SaveMutationValidator::validate(&sub_dto, &high_xp_bytes, &huffman).expect("sub validate");
    let sub_bytes = SaveMutationPipeline::execute(&high_xp_bytes, &contract_sub, &huffman)
        .expect("sub execute");
    let m_sub = map_core_sections(&sub_bytes).expect("map sub xp");
    let attrs_sub = AttributeSection::parse(&sub_bytes, m_sub.gf_pos, m_sub.if_pos)
        .expect("parse sub xp attrs");
    assert_eq!(attrs_sub.raw_value(13), Some(3_520_484_254));
    assert_eq!(
        high_xp_bytes[16..m_high.gf_pos],
        sub_bytes[16..m_sub.gf_pos]
    );
    assert_eq!(
        high_xp_bytes[m_high.jm_positions[0]..],
        sub_bytes[m_sub.jm_positions[0]..]
    );

    if let Ok(dir) = std::env::var("D2R_CYCLE171_WITNESS_DIR") {
        let dir = PathBuf::from(dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("01_high_u32_experience_symmetry.d2s"), &sub_bytes).unwrap();
    }

    // 4. Inverse Add(1_000) restores exact whole-save bytes 0-diff.
    let add_dto = SaveMutationDto {
        character: Some(CharacterWireDto {
            experience: Some(NumericOp::Add(1_000)),
            ..Default::default()
        }),
        ..Default::default()
    };
    let contract_add = SaveMutationValidator::validate(&add_dto, &sub_bytes, &huffman)
        .expect("inverse add validate");
    let restored_high = SaveMutationPipeline::execute(&sub_bytes, &contract_add, &huffman)
        .expect("inverse add execute");
    assert_eq!(
        restored_high, high_xp_bytes,
        "inverse Add(1_000) must restore high u32 experience 0-diff"
    );

    // 5. Overflow Add(1_000_000_000) from 3_520_485_254 rejects with 422 overflow on experience.
    let overflow_dto = SaveMutationDto {
        character: Some(CharacterWireDto {
            experience: Some(NumericOp::Add(1_000_000_000)),
            ..Default::default()
        }),
        ..Default::default()
    };
    let err = SaveMutationValidator::validate(&overflow_dto, &high_xp_bytes, &huffman)
        .expect_err("Add beyond u32::MAX must reject");
    assert_eq!(err.code, 422);
    assert_eq!(err.errors["experience"][0].code, "overflow");
}
