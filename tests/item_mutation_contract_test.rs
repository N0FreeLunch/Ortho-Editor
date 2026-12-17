//! Integration tests for Item Mutation API, boundary validation, and 422 error response.

use std::fs;
use std::path::Path;
use std::str::FromStr;

use d2r_core::domain::contracts::{
    ItemBoundaryValidator, ItemMutationContract, ItemStatOpWireDto, ItemTarget, ItemWireDto,
    NumericOp, ValidationErrorResponse,
};
use d2r_core::item::{HuffmanTree, Item};
use d2r_core::save::{Save, try_apply_item_mutation};

#[test]
fn test_item_stat_op_parsing() {
    let op1 = ItemStatOpWireDto::from_str("9:+20").expect("should parse +20");
    assert_eq!(op1.stat_id, 9);
    assert_eq!(op1.op, NumericOp::Add(20));

    let op2 = ItemStatOpWireDto::from_str("127:=2").expect("should parse =2");
    assert_eq!(op2.stat_id, 127);
    assert_eq!(op2.op, NumericOp::Set(2));

    let op3 = ItemStatOpWireDto::from_str("31:-5").expect("should parse -5");
    assert_eq!(op3.stat_id, 31);
    assert_eq!(op3.op, NumericOp::Sub(5));

    assert!(ItemStatOpWireDto::from_str("invalid").is_err());
    assert!(ItemStatOpWireDto::from_str("abc:+10").is_err());
}

#[test]
fn test_keyed_stat_op_parsing_keeps_parameter_zero_and_distinct_operations() {
    use d2r_core::domain::contracts::KeyedItemStatOpWireDto;

    for (text, param, op) in [
        ("83:0:=2", 0, NumericOp::Set(2)),
        ("83:4:+2", 4, NumericOp::Add(2)),
        ("83:4:-1", 4, NumericOp::Sub(1)),
    ] {
        let parsed = text.parse::<KeyedItemStatOpWireDto>().unwrap();
        assert_eq!((parsed.stat_id, parsed.param, parsed.op), (83, param, op));
    }
    for text in ["83:+2", "83::+2", "83:-1:+2", "83:0:+2:3"] {
        assert!(text.parse::<KeyedItemStatOpWireDto>().is_err(), "{text}");
    }
}

#[test]
fn test_keyed_stat_order_and_revalidation_on_native_pelt() {
    use d2r_core::domain::contracts::{
        KeyedItemStatOpWireDto, SaveMutationDto, SaveMutationPipeline, SaveMutationValidator,
    };
    use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
    use d2r_core::projection::{EditorSession, ItemPropertyEdit, UiIntent};

    let original = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest5_ArreatSummitComplete.d2s"
    ));
    let tree = HuffmanTree::new();
    let rows = |bytes: &[u8]| {
        let stream = PlayerItemStream::read(bytes, &tree).unwrap();
        assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
        assert!(stream.diagnostics.is_empty());
        let item = &stream.items[17];
        assert_eq!(item.header.id, Some(208_559_513));
        item.properties
            .iter()
            .filter(|p| p.stat_id == 107)
            .map(|p| (p.param, p.value))
            .collect::<Vec<_>>()
    };
    assert_eq!(rows(original), [(231, 2), (245, 2)]);
    let request = |ops: &[&str]| SaveMutationDto {
        items: vec![ItemWireDto {
            target: ItemTarget::by_index(17),
            keyed_stats: ops
                .iter()
                .map(|text| text.parse::<KeyedItemStatOpWireDto>().unwrap())
                .collect(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let ordered = request(&["107:245:+3", "107:231:+1", "107:245:-1"]);
    let contract = SaveMutationValidator::validate(&ordered, original, &tree).unwrap();
    let edited = SaveMutationPipeline::execute(original, &contract, &tree).unwrap();
    assert_eq!(rows(&edited), [(231, 3), (245, 4)]);
    let inverse = request(&["107:231:-1", "107:245:-2"]);
    let inverse = SaveMutationValidator::validate(&inverse, &edited, &tree).unwrap();
    assert_eq!(
        SaveMutationPipeline::execute(&edited, &inverse, &tree).unwrap(),
        original
    );

    for (ops, code) in [
        (&["107:245:+6", "107:245:-6"][..], "overflow"),
        (&["107:244:=2"][..], "item_property_key_unresolved"),
        (&["107:65536:=2"][..], "item_property_key_unresolved"),
        (&["0:0:=2"][..], "item_property_key_unresolved"),
    ] {
        let error = SaveMutationValidator::validate(&request(ops), original, &tree).unwrap_err();
        assert!(
            error
                .errors
                .values()
                .flatten()
                .any(|violation| violation.code == code)
        );
    }

    let mut session = EditorSession::from_bytes(original, "druid-pelt.d2s").unwrap();
    assert!(
        session
            .apply_intent(UiIntent::EditItemProperty {
                item_index: 17,
                stat_id: 107,
                param: 245,
                edit: ItemPropertyEdit::ChangePropertyParam { new_param: 244 },
            })
            .ok
    );
    let other_key = session.to_save_bytes().unwrap();
    let error = SaveMutationPipeline::execute(&other_key, &contract, &tree).unwrap_err();
    assert!(
        error
            .errors
            .values()
            .flatten()
            .any(|violation| violation.code == "item_property_key_unresolved")
    );
    assert_eq!(rows(&other_key), [(231, 2), (244, 2)]);

    let mut invalid = contract;
    invalid.items[0].keyed_stats[0].value = 8;
    assert!(SaveMutationPipeline::execute(original, &invalid, &tree).is_err());

    assert!(
        session
            .apply_intent(UiIntent::EditItemProperty {
                item_index: 17,
                stat_id: 107,
                param: 231,
                edit: ItemPropertyEdit::RemoveProperty,
            })
            .ok
    );
    let single = session.to_save_bytes().unwrap();
    let mut combined = request(&["107:244:+2"]);
    combined.items[0]
        .stats
        .push(ItemStatOpWireDto::new(107, NumericOp::Add(1)));
    let combined = SaveMutationValidator::validate(&combined, &single, &tree).unwrap();
    assert_eq!(
        rows(&SaveMutationPipeline::execute(&single, &combined, &tree).unwrap()),
        [(244, 5)]
    );
}

#[test]
fn test_item_boundary_validation_success() {
    let dto = ItemWireDto {
        target: ItemTarget::by_index(0),
        defense: Some(NumericOp::Set(250)),
        durability: Some(NumericOp::Set(40)),
        max_durability: Some(NumericOp::Set(50)),
        quantity: Some(NumericOp::Set(20)),
        sockets: Some(3),
        is_ethereal: Some(true),
        is_identified: Some(true),
        stats: vec![
            ItemStatOpWireDto::new(9, NumericOp::Add(20)),
            ItemStatOpWireDto::new(127, NumericOp::Set(2)),
        ],
        ..Default::default()
    };

    let contract = ItemBoundaryValidator::validate(&dto, None)
        .expect("DTO with values within allowable boundaries should succeed");

    assert_eq!(contract.defense, Some(250));
    assert_eq!(contract.durability, Some(40));
    assert_eq!(contract.max_durability, Some(50));
    assert_eq!(contract.quantity, Some(20));
    assert_eq!(contract.sockets, Some(3));
    assert_eq!(contract.is_ethereal, Some(true));
    assert_eq!(contract.is_identified, Some(true));
    assert_eq!(contract.stats.len(), 2);
}

#[test]
fn test_item_boundary_validation_422_field_violations() {
    let dto = ItemWireDto {
        target: ItemTarget::by_index(0),
        defense: Some(NumericOp::Set(999_999)), // exceeds max 10,000
        durability: Some(NumericOp::Sub(50)),   // will underflow against 0 base
        max_durability: Some(NumericOp::Set(300)), // exceeds max 255
        quantity: Some(NumericOp::Set(1000)),   // exceeds max 511
        sockets: Some(10),                      // exceeds max 6
        is_ethereal: None,
        is_identified: None,
        stats: vec![],
        ..Default::default()
    };

    let result = ItemBoundaryValidator::validate(&dto, None);
    assert!(result.is_err());

    let err = result.unwrap_err();
    let resp = ValidationErrorResponse::from(err);

    assert_eq!(resp.code, 422);
    assert_eq!(resp.status, "validation_error");

    // Verify field-level violation arrays and actionable hints
    let defense_errs = resp
        .errors
        .get("item.defense")
        .expect("item.defense violation missing");
    assert_eq!(defense_errs[0].code, "invalid_range");
    assert!(defense_errs[0].hint.contains("between 0 and 10000"));

    let sockets_errs = resp
        .errors
        .get("item.sockets")
        .expect("item.sockets violation missing");
    assert_eq!(sockets_errs[0].code, "invalid_range");
    assert!(sockets_errs[0].hint.contains("between 0 and 6"));

    let max_dur_errs = resp
        .errors
        .get("item.max_durability")
        .expect("item.max_durability violation missing");
    assert_eq!(max_dur_errs[0].code, "invalid_range");

    let dur_errs = resp
        .errors
        .get("item.durability")
        .expect("item.durability violation missing");
    assert_eq!(dur_errs[0].code, "underflow");
}

#[test]
fn test_item_mutation_save_roundtrip() {
    let fixture_path = Path::new("tests/fixtures/savegames/retail/amazon_initial.d2s");
    if !fixture_path.exists() {
        eprintln!(
            "Fixture not found, skipping roundtrip test: {:?}",
            fixture_path
        );
        return;
    }

    let save_bytes = fs::read(fixture_path).expect("Failed to read fixture");
    let huffman = HuffmanTree::new();
    let version = u32::from_le_bytes(save_bytes[4..8].try_into().unwrap());
    let is_alpha = version == 105;

    let items_before = Item::read_player_items(&save_bytes, &huffman, is_alpha)
        .expect("Failed to parse player items before mutation");
    assert!(!items_before.is_empty(), "Fixture should contain items");

    // Target the buckler shield (buc) equipped on the Amazon
    let contract = ItemMutationContract {
        target: ItemTarget::by_code("buc"),
        defense: Some(20),
        durability: Some(10),
        max_durability: Some(15),
        quantity: None,
        sockets: None,
        is_ethereal: None,
        is_identified: Some(true),
        stats: vec![(9, 45)], // Add stat 9 (max mana) to 45
        ..Default::default()
    };

    let mutated_bytes = try_apply_item_mutation(&save_bytes, &contract, &huffman)
        .expect("Item mutation must succeed");

    // Verify roundtrip checksum and save integrity
    let modified_save = Save::from_bytes(&mutated_bytes).expect("Mutated save must be valid");
    assert_ne!(modified_save.header.checksum, 0);

    // Verify that the resulting save file size is valid
    assert!(mutated_bytes.len() >= 335);
}

#[test]
fn test_item_boundary_validation_dynamic_sockets() {
    let mut ring_item = Item {
        code: "rin".to_string(),
        ..Default::default()
    };
    ring_item.header.level = Some(80);

    let dto = ItemWireDto {
        target: ItemTarget::by_code("rin"),
        sockets: Some(1), // Rings have max 0 sockets in D2
        ..Default::default()
    };

    let result = ItemBoundaryValidator::validate(&dto, Some(&ring_item));
    assert!(result.is_err());
    let resp = ValidationErrorResponse::from(result.unwrap_err());
    assert_eq!(resp.code, 422);

    let socket_errs = resp
        .errors
        .get("item.sockets")
        .expect("item.sockets violation missing");
    assert_eq!(socket_errs[0].code, "invalid_range");
    assert!(socket_errs[0].hint.contains("cannot have sockets"));

    // Now test sword with ilvl-based socket rules (e.g. low ilvl = 3 sockets max)
    let mut sword_item = Item {
        code: "crs".to_string(), // Crystal Sword
        ..Default::default()
    };
    sword_item.header.level = Some(15); // ilvl < 26 -> max 3 sockets

    let dto_sword = ItemWireDto {
        target: ItemTarget::by_code("crs"),
        sockets: Some(5), // exceeds max 3 for ilvl 15
        ..Default::default()
    };

    let result_sword = ItemBoundaryValidator::validate(&dto_sword, Some(&sword_item));
    assert!(result_sword.is_err());
    let resp_sword = ValidationErrorResponse::from(result_sword.unwrap_err());
    assert_eq!(resp_sword.code, 422);
    let sword_errs = resp_sword
        .errors
        .get("item.sockets")
        .expect("sword sockets violation missing");
    assert!(
        sword_errs[0]
            .message
            .contains("exceeds maximum allowable of 3")
    );
}

#[test]
fn test_item_boundary_validation_indestructible_durability_invariant() {
    let helm_item = Item {
        code: "cap".to_string(),
        max_durability: Some(12),
        current_durability: Some(12),
        ..Default::default()
    };

    // Indestructible with 0 durability
    let dto_zero = ItemWireDto {
        target: ItemTarget::by_code("cap"),
        durability: Some(NumericOp::Set(0)),
        is_indestructible: Some(true),
        ..Default::default()
    };

    let result_zero = ItemBoundaryValidator::validate(&dto_zero, Some(&helm_item));
    assert!(result_zero.is_err());
    let resp_zero = ValidationErrorResponse::from(result_zero.unwrap_err());
    assert_eq!(resp_zero.code, 422);
    let errs_zero = resp_zero
        .errors
        .get("item.durability")
        .expect("durability error missing");
    assert_eq!(errs_zero[0].code, "invalid_state");
    assert!(errs_zero[0].message.contains("cannot have 0 durability"));

    // Indestructible with degraded durability (< max)
    let dto_degraded = ItemWireDto {
        target: ItemTarget::by_code("cap"),
        durability: Some(NumericOp::Set(5)),
        is_indestructible: Some(true),
        ..Default::default()
    };

    let result_degraded = ItemBoundaryValidator::validate(&dto_degraded, Some(&helm_item));
    assert!(result_degraded.is_err());
    let resp_degraded = ValidationErrorResponse::from(result_degraded.unwrap_err());
    assert_eq!(resp_degraded.code, 422);
    let errs_degraded = resp_degraded
        .errors
        .get("item.durability")
        .expect("durability error missing");
    assert_eq!(errs_degraded[0].code, "invalid_state");
    assert!(
        errs_degraded[0]
            .message
            .contains("cannot be less than max durability")
    );
}

#[test]
fn test_item_boundary_validation_ethereal_jewelry_rejected() {
    let amulet_item = Item {
        code: "amu".to_string(),
        ..Default::default()
    };

    let dto = ItemWireDto {
        target: ItemTarget::by_code("amu"),
        is_ethereal: Some(true),
        ..Default::default()
    };

    let result = ItemBoundaryValidator::validate(&dto, Some(&amulet_item));
    assert!(result.is_err());
    let resp = ValidationErrorResponse::from(result.unwrap_err());
    assert_eq!(resp.code, 422);
    let eth_errs = resp
        .errors
        .get("item.is_ethereal")
        .expect("ethereal error missing");
    assert_eq!(eth_errs[0].code, "invalid_attribute");
}

#[test]
fn test_item_boundary_validation_high_level_damage_and_replenish() {
    let mut bow_item = Item {
        code: "8lb".to_string(), // Kuko Shakaku base
        ..Default::default()
    };
    bow_item.header.level = Some(60);

    let dto = ItemWireDto {
        target: ItemTarget::by_code("8lb"),
        enhanced_damage: Some(NumericOp::Set(150)),
        min_damage: Some(NumericOp::Add(15)),
        max_damage: Some(NumericOp::Add(30)),
        replenish_durability: Some(NumericOp::Set(3)),
        replenish_quantity: Some(NumericOp::Set(1)),
        is_indestructible: Some(true),
        ..Default::default()
    };

    let contract = ItemBoundaryValidator::validate(&dto, Some(&bow_item))
        .expect("High level damage and replenishment fields should validate successfully");

    assert_eq!(contract.enhanced_damage, Some(150));
    assert_eq!(contract.min_damage, Some(15));
    assert_eq!(contract.max_damage, Some(30));
    assert_eq!(contract.replenish_durability, Some(3));
    assert_eq!(contract.replenish_quantity, Some(1));
    assert_eq!(contract.is_indestructible, Some(true));

    // Verify stats map contains corresponding stat IDs
    let stats_map: std::collections::HashMap<u32, i32> = contract.stats.into_iter().collect();
    assert_eq!(stats_map.get(&17), Some(&150)); // ED%
    assert_eq!(stats_map.get(&21), Some(&15)); // Min damage
    assert_eq!(stats_map.get(&22), Some(&30)); // Max damage
    assert_eq!(stats_map.get(&252), Some(&3)); // Replenish durability
    assert_eq!(stats_map.get(&253), Some(&1)); // Replenish quantity
    assert_eq!(stats_map.get(&152), Some(&1)); // Indestructible
}

#[test]
fn test_item_boundary_validation_durability_cross_field_order_symmetry() {
    let cap = Item {
        code: "cap".to_string(),
        max_durability: Some(12),
        current_durability: Some(11),
        ..Default::default()
    };

    // 1. Lowering max_durability below existing current_durability without lowering durability must reject.
    let lower_max_only = ItemWireDto {
        target: ItemTarget::by_code("cap"),
        max_durability: Some(NumericOp::Set(8)),
        ..Default::default()
    };
    let err_lower = ItemBoundaryValidator::validate(&lower_max_only, Some(&cap)).unwrap_err();
    let resp_lower = ValidationErrorResponse::from(err_lower);
    assert_eq!(resp_lower.code, 422);
    assert_eq!(
        resp_lower.errors["item.durability"][0].code,
        "invalid_state"
    );

    // 2. Lowering max_durability to 0 without explicit durability must also reject.
    let zero_max_only = ItemWireDto {
        target: ItemTarget::by_code("cap"),
        max_durability: Some(NumericOp::Set(0)),
        ..Default::default()
    };
    let err_zero = ItemBoundaryValidator::validate(&zero_max_only, Some(&cap)).unwrap_err();
    let resp_zero = ValidationErrorResponse::from(err_zero);
    assert_eq!(resp_zero.code, 422);
    assert_eq!(resp_zero.errors["item.durability"][0].code, "invalid_state");

    // 3. Setting is_indestructible without restoring degraded current_durability (11 < 12) must reject.
    let indest_only = ItemWireDto {
        target: ItemTarget::by_code("cap"),
        is_indestructible: Some(true),
        ..Default::default()
    };
    let err_indest = ItemBoundaryValidator::validate(&indest_only, Some(&cap)).unwrap_err();
    let resp_indest = ValidationErrorResponse::from(err_indest);
    assert_eq!(resp_indest.code, 422);
    assert_eq!(
        resp_indest.errors["item.durability"][0].code,
        "invalid_state"
    );

    // 4. Raising max_durability alone on an already-indestructible 12/12 item must reject.
    let mut indest_cap = Item {
        code: "cap".to_string(),
        max_durability: Some(12),
        current_durability: Some(12),
        ..Default::default()
    };
    indest_cap
        .properties
        .push(d2r_core::domain::stats::ItemProperty::new(
            152,
            "item_indestructible".to_string(),
            0,
            1,
            1,
            d2r_core::domain::item::entity::ItemBitRange { start: 0, end: 0 },
        ));
    let raise_max_only = ItemWireDto {
        target: ItemTarget::by_code("cap"),
        max_durability: Some(NumericOp::Set(15)),
        ..Default::default()
    };
    let err_raise =
        ItemBoundaryValidator::validate(&raise_max_only, Some(&indest_cap)).unwrap_err();
    let resp_raise = ValidationErrorResponse::from(err_raise);
    assert_eq!(resp_raise.code, 422);
    assert_eq!(
        resp_raise.errors["item.durability"][0].code,
        "invalid_state"
    );

    // 5. Paired edits respecting current <= max and indestructible full-durability invariants succeed.
    let paired_lower = ItemWireDto {
        target: ItemTarget::by_code("cap"),
        durability: Some(NumericOp::Set(8)),
        max_durability: Some(NumericOp::Set(8)),
        ..Default::default()
    };
    let c_lower =
        ItemBoundaryValidator::validate(&paired_lower, Some(&cap)).expect("paired lower ok");
    assert_eq!(c_lower.durability, Some(8));
    assert_eq!(c_lower.max_durability, Some(8));

    let paired_indest = ItemWireDto {
        target: ItemTarget::by_code("cap"),
        durability: Some(NumericOp::Set(12)),
        is_indestructible: Some(true),
        ..Default::default()
    };
    let c_indest = ItemBoundaryValidator::validate(&paired_indest, Some(&cap))
        .expect("paired indestructible ok");
    assert_eq!(c_indest.durability, Some(12));
    assert_eq!(c_indest.is_indestructible, Some(true));
}

#[test]
fn test_item_durability_cross_field_symmetry_on_real_v3_save() {
    use d2r_core::domain::contracts::{
        SaveMutationDto, SaveMutationPipeline, SaveMutationValidator,
    };
    use d2r_core::domain::item::stream::PlayerItemStream;
    use d2r_core::save::map_core_sections;

    let fixture_path = Path::new(
        "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_BloodRavenKilled_PreKashya.d2s",
    );
    if !fixture_path.exists() {
        eprintln!("Fixture not found, skipping: {:?}", fixture_path);
        return;
    }

    let orig = fs::read(fixture_path).expect("read BloodRaven v3 fixture");
    let huffman = HuffmanTree::new();
    let stream_orig = PlayerItemStream::read(&orig, &huffman).expect("read orig items");
    let cap_orig = &stream_orig.items[11];
    assert_eq!(cap_orig.code.trim(), "cap");
    assert_eq!(cap_orig.current_durability, Some(11));
    assert_eq!(cap_orig.max_durability, Some(12));

    // Reject lowering max_durability=8 without durability edit
    let reject_lower_dto = SaveMutationDto {
        items: vec![ItemWireDto {
            target: ItemTarget::by_index(11),
            max_durability: Some(NumericOp::Set(8)),
            ..Default::default()
        }],
        ..Default::default()
    };
    let err_lower = SaveMutationValidator::validate(&reject_lower_dto, &orig, &huffman)
        .expect_err("lowering max_durability alone must reject");
    assert!(
        err_lower
            .errors
            .iter()
            .any(|(k, vs)| k.contains("durability") && vs.iter().any(|v| v.code == "invalid_state")),
        "expected invalid_state durability violation, got {:?}",
        err_lower.errors
    );

    // Reject setting is_indestructible=true without restoring durability (11 < 12)
    let reject_indest_dto = SaveMutationDto {
        items: vec![ItemWireDto {
            target: ItemTarget::by_index(11),
            is_indestructible: Some(true),
            ..Default::default()
        }],
        ..Default::default()
    };
    let err_indest = SaveMutationValidator::validate(&reject_indest_dto, &orig, &huffman)
        .expect_err("indestructible without full durability must reject");
    assert!(
        err_indest
            .errors
            .iter()
            .any(|(k, vs)| k.contains("durability") && vs.iter().any(|v| v.code == "invalid_state")),
        "expected invalid_state durability violation, got {:?}",
        err_indest.errors
    );

    // Apply paired edit (durability=8, max_durability=8)
    let paired_dto = SaveMutationDto {
        items: vec![ItemWireDto {
            target: ItemTarget::by_index(11),
            durability: Some(NumericOp::Set(8)),
            max_durability: Some(NumericOp::Set(8)),
            ..Default::default()
        }],
        ..Default::default()
    };
    let contract_mid = SaveMutationValidator::validate(&paired_dto, &orig, &huffman)
        .expect("paired durability+max_durability validate");
    let mid_bytes = SaveMutationPipeline::execute(&orig, &contract_mid, &huffman)
        .expect("paired durability+max_durability execute");

    let stream_mid = PlayerItemStream::read(&mid_bytes, &huffman).expect("read mid items");
    assert_eq!(stream_mid.items[11].current_durability, Some(8));
    assert_eq!(stream_mid.items[11].max_durability, Some(8));
    let m_orig = map_core_sections(&orig).expect("map orig");
    let m_mid = map_core_sections(&mid_bytes).expect("map mid");
    assert_eq!(
        orig[16..m_orig.jm_positions[0]],
        mid_bytes[16..m_mid.jm_positions[0]],
        "non-item prefix must stay byte-exact"
    );

    if let Ok(witness_dir) = std::env::var("D2R_CYCLE168_WITNESS_DIR") {
        let dir = Path::new(&witness_dir);
        fs::create_dir_all(dir).expect("create witness dir");
        fs::write(
            dir.join("01_item_durability_cross_field_symmetry.d2s"),
            &mid_bytes,
        )
        .expect("write Cycle 168 witness save");
    }

    // Apply inverse paired edit (durability=11, max_durability=12) -> whole-save 0-diff
    let inv_dto = SaveMutationDto {
        items: vec![ItemWireDto {
            target: ItemTarget::by_index(11),
            durability: Some(NumericOp::Set(11)),
            max_durability: Some(NumericOp::Set(12)),
            ..Default::default()
        }],
        ..Default::default()
    };
    let contract_inv =
        SaveMutationValidator::validate(&inv_dto, &mid_bytes, &huffman).expect("inverse validate");
    let restored = SaveMutationPipeline::execute(&mid_bytes, &contract_inv, &huffman)
        .expect("inverse execute");
    assert_eq!(
        restored, orig,
        "inverse durability+max_durability must restore 0-diff"
    );
}

#[test]
fn test_item_indestructible_channel_symmetry_named_vs_raw_stat152() {
    let damaged_cap = Item {
        code: "cap".to_string(),
        max_durability: Some(12),
        current_durability: Some(11),
        ..Default::default()
    };

    // 1. Raw stat 152 = 1 without restoring degraded current_durability (11 < 12) must reject.
    let raw_enable_only = ItemWireDto {
        target: ItemTarget::by_code("cap"),
        stats: vec![ItemStatOpWireDto::new(152, NumericOp::Set(1))],
        ..Default::default()
    };
    let err_raw =
        ItemBoundaryValidator::validate(&raw_enable_only, Some(&damaged_cap)).unwrap_err();
    let resp_raw = ValidationErrorResponse::from(err_raw);
    assert_eq!(resp_raw.code, 422);
    assert_eq!(resp_raw.errors["item.durability"][0].code, "invalid_state");

    // 2. Raw stat 152 = 1 with explicit durability = 0 must reject identically to is_indestructible = true.
    let full_cap = Item {
        code: "cap".to_string(),
        max_durability: Some(12),
        current_durability: Some(12),
        ..Default::default()
    };
    let raw_zero = ItemWireDto {
        target: ItemTarget::by_code("cap"),
        durability: Some(NumericOp::Set(0)),
        stats: vec![ItemStatOpWireDto::new(152, NumericOp::Set(1))],
        ..Default::default()
    };
    let err_zero = ItemBoundaryValidator::validate(&raw_zero, Some(&full_cap)).unwrap_err();
    let resp_zero = ValidationErrorResponse::from(err_zero);
    assert_eq!(resp_zero.code, 422);
    assert_eq!(resp_zero.errors["item.durability"][0].code, "invalid_state");

    // 3. Clearing indestructible via either named or raw channel lets durability drop in one request.
    let mut indest_cap = full_cap;
    indest_cap
        .properties
        .push(d2r_core::domain::stats::ItemProperty::new(
            152,
            "item_indestructible".to_string(),
            0,
            1,
            1,
            d2r_core::domain::item::entity::ItemBitRange { start: 0, end: 0 },
        ));

    let named_clear = ItemWireDto {
        target: ItemTarget::by_code("cap"),
        durability: Some(NumericOp::Set(5)),
        is_indestructible: Some(false),
        ..Default::default()
    };
    let c_named = ItemBoundaryValidator::validate(&named_clear, Some(&indest_cap))
        .expect("named clear with lower durability must succeed");
    assert_eq!(c_named.durability, Some(5));

    let raw_clear = ItemWireDto {
        target: ItemTarget::by_code("cap"),
        durability: Some(NumericOp::Set(5)),
        stats: vec![ItemStatOpWireDto::new(152, NumericOp::Set(0))],
        ..Default::default()
    };
    let c_raw = ItemBoundaryValidator::validate(&raw_clear, Some(&indest_cap))
        .expect("raw stat 152 clear with lower durability must match named channel");
    assert_eq!(c_raw.durability, Some(5));

    // 4. Raw stat 152 = 0 in dto.stats overrides is_indestructible = Some(true) in evaluated_stats.
    let raw_overrides_named = ItemWireDto {
        target: ItemTarget::by_code("cap"),
        durability: Some(NumericOp::Set(5)),
        is_indestructible: Some(true),
        stats: vec![ItemStatOpWireDto::new(152, NumericOp::Set(0))],
        ..Default::default()
    };
    let c_override = ItemBoundaryValidator::validate(&raw_overrides_named, Some(&indest_cap))
        .expect("raw stat 152 = 0 override must allow degraded durability");
    assert_eq!(c_override.durability, Some(5));
}

#[test]
fn test_item_raw_stat152_channel_symmetry_on_real_v3_save() {
    use d2r_core::domain::contracts::{
        SaveMutationDto, SaveMutationPipeline, SaveMutationValidator,
    };
    use d2r_core::domain::item::stream::PlayerItemStream;
    use d2r_core::save::map_core_sections;

    let fixture_path = Path::new(
        "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_BloodRavenKilled_PreKashya.d2s",
    );
    if !fixture_path.exists() {
        eprintln!("Fixture not found, skipping: {:?}", fixture_path);
        return;
    }

    let orig = fs::read(fixture_path).expect("read BloodRaven v3 fixture");
    let huffman = HuffmanTree::new();
    let stream_orig = PlayerItemStream::read(&orig, &huffman).expect("read orig items");
    let cap_orig = &stream_orig.items[11];
    assert_eq!(cap_orig.code.trim(), "cap");
    assert_eq!(cap_orig.current_durability, Some(11));
    assert_eq!(cap_orig.max_durability, Some(12));

    // 1. Raw stat 152 = 1 without restoring degraded durability (11 < 12) must reject.
    let reject_raw_dto = SaveMutationDto {
        items: vec![ItemWireDto {
            target: ItemTarget::by_index(11),
            stats: vec![ItemStatOpWireDto::new(152, NumericOp::Set(1))],
            ..Default::default()
        }],
        ..Default::default()
    };
    let err_raw = SaveMutationValidator::validate(&reject_raw_dto, &orig, &huffman)
        .expect_err("raw stat 152 enable without full durability must reject");
    assert!(
        err_raw
            .errors
            .iter()
            .any(|(k, vs)| k.contains("durability") && vs.iter().any(|v| v.code == "invalid_state")),
        "expected invalid_state durability violation, got {:?}",
        err_raw.errors
    );

    // 2. Apply paired raw stat 152 = 1 + durability = 12.
    let enable_dto = SaveMutationDto {
        items: vec![ItemWireDto {
            target: ItemTarget::by_index(11),
            durability: Some(NumericOp::Set(12)),
            stats: vec![ItemStatOpWireDto::new(152, NumericOp::Set(1))],
            ..Default::default()
        }],
        ..Default::default()
    };
    let contract_mid = SaveMutationValidator::validate(&enable_dto, &orig, &huffman)
        .expect("paired raw stat 152 enable validate");
    let mid_bytes = SaveMutationPipeline::execute(&orig, &contract_mid, &huffman)
        .expect("paired raw stat 152 enable execute");

    let stream_mid = PlayerItemStream::read(&mid_bytes, &huffman).expect("read mid items");
    assert_eq!(stream_mid.items[11].current_durability, Some(12));
    let mid_152 = stream_mid.items[11]
        .properties
        .iter()
        .chain(&stream_mid.items[11].stats.properties)
        .find(|p| p.stat_id == 152)
        .map(|p| p.value);
    assert_eq!(mid_152, Some(1));

    if let Ok(witness_dir) = std::env::var("D2R_CYCLE169_WITNESS_DIR") {
        let dir = Path::new(&witness_dir);
        fs::create_dir_all(dir).expect("create witness dir");
        fs::write(
            dir.join("01_item_raw_stat152_channel_symmetry.d2s"),
            &mid_bytes,
        )
        .expect("write Cycle 169 witness save");
    }

    // 3. Single-request inverse clear: raw stat 152 = 0 + durability = 11 must validate and preserve prefix.
    let clear_dto = SaveMutationDto {
        items: vec![ItemWireDto {
            target: ItemTarget::by_index(11),
            durability: Some(NumericOp::Set(11)),
            stats: vec![ItemStatOpWireDto::new(152, NumericOp::Set(0))],
            ..Default::default()
        }],
        ..Default::default()
    };
    let contract_clr = SaveMutationValidator::validate(&clear_dto, &mid_bytes, &huffman)
        .expect("paired raw stat 152 clear validate");
    let clr_bytes = SaveMutationPipeline::execute(&mid_bytes, &contract_clr, &huffman)
        .expect("paired raw stat 152 clear execute");

    let stream_clr = PlayerItemStream::read(&clr_bytes, &huffman).expect("read clear items");
    assert_eq!(stream_clr.items[11].current_durability, Some(11));
    let clr_152 = stream_clr.items[11]
        .properties
        .iter()
        .chain(&stream_clr.items[11].stats.properties)
        .find(|p| p.stat_id == 152)
        .map(|p| p.value);
    assert_eq!(clr_152, Some(0));

    let m_orig = map_core_sections(&orig).expect("map orig");
    let m_clr = map_core_sections(&clr_bytes).expect("map clear");
    assert_eq!(
        orig[16..m_orig.jm_positions[0]],
        clr_bytes[16..m_clr.jm_positions[0]],
        "non-item prefix must stay byte-exact"
    );
}
