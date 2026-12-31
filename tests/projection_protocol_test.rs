//! Contract tests for Rust-as-Store projection, `elm_rs` protocol drift, and `UiIntent` application.

use std::fs;
use std::path::Path;

use d2r_core::projection::{
    CharacterField, ContainerKind, DifficultyMode, EditMode, EditorSession, ItemCardView,
    ItemQualityKind, RejectionCode, SessionEnvelope, ShopGridSpecView, ShopSpawnTarget,
    ShopTileFootprint, SuggestedRecovery, UiIntent, generate_elm_protocol_module,
};

fn fixture_bytes(rel: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(rel);
    fs::read(&path).unwrap_or_else(|e| panic!("Failed to read fixture {}: {e}", path.display()))
}

#[test]
fn generated_protocol_elm_is_in_sync_with_rust_dtos() {
    let generated = generate_elm_protocol_module().expect("elm_rs export");
    let on_disk_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("frontend/src/Generated/Protocol.elm");
    let on_disk = fs::read_to_string(&on_disk_path)
        .unwrap_or_else(|e| panic!("Failed to read {}: {e}", on_disk_path.display()));
    assert_eq!(
        on_disk.replace("\r\n", "\n"),
        generated.replace("\r\n", "\n"),
        "frontend/src/Generated/Protocol.elm drifted from Rust projection DTOs; run gen_elm_protocol"
    );
}

#[test]
fn real_fixtures_project_cleanly_and_survive_json_roundtrip() {
    let cases = [
        ("tests/fixtures/savegames/original/amazon_10_scrolls.d2s", "amazon_10_scrolls.d2s"),
        (
            "tests/fixtures/savegames/original/amazon_authority_runeword.d2s",
            "amazon_authority_runeword.d2s",
        ),
        (
            "tests/fixtures/savegames/original/amazon_lvl2_progression_complex.d2s",
            "amazon_lvl2_progression_complex.d2s",
        ),
        (
            "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s",
            "TESTDRUID_Quest3_AnyaRescued.d2s",
        ),
    ];

    for (rel, label) in cases {
        let bytes = fixture_bytes(rel);
        let session = EditorSession::from_bytes(&bytes, label)
            .unwrap_or_else(|e| panic!("Projection failed on {label}: {e}"));
        let view = session.project();
        assert_eq!(view.fixture_label, label);
        assert!(!view.char_name.is_empty(), "{label} char_name");
        assert_eq!(view.export_supported, view.save_version == 105);
        assert_eq!(
            view.export_unsupported_reason.is_some(),
            !view.export_supported
        );

        let env = SessionEnvelope {
            ok: true,
            session: Some(view.clone()),
            rejection: None,
        };
        let encoded = serde_json::to_string(&env).expect("serialize SessionEnvelope");
        let decoded: SessionEnvelope =
            serde_json::from_str(&encoded).expect("deserialize SessionEnvelope");
        assert_eq!(decoded, env);
    }
}

#[test]
fn intents_mutate_state_and_reject_invalid_merc_level() {
    let bytes =
        fixture_bytes("tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "TESTDRUID_Quest3_AnyaRescued.d2s")
        .expect("load fixture");

    let normal_view = session.project();
    let hell_env = session.apply_intent(UiIntent::SelectResDifficulty {
        difficulty: DifficultyMode::Hell,
    });
    assert!(hell_env.ok);
    let hell_view = hell_env.session.expect("session");
    assert_eq!(hell_view.res_difficulty, DifficultyMode::Hell);
    assert_eq!(hell_view.resistances.difficulty_penalty, 100);
    assert!(
        hell_view.resistances.fire <= normal_view.resistances.fire,
        "Hell penalty must reduce effective fire resistance"
    );

    let mode_env = session.apply_intent(UiIntent::SelectSkillMode {
        mode: EditMode::Free,
    });
    assert!(mode_env.ok);
    assert_eq!(mode_env.session.unwrap().skill_mode, EditMode::Free);

    let merc_before = session.project().merc;
    assert!(merc_before.persistence_supported);
    assert!(merc_before.preview_only_reason.is_none());

    let lvl_ok = session.apply_intent(UiIntent::SetMercLevel { level: 85 });
    assert!(lvl_ok.ok);
    let after_lvl_view = lvl_ok.session.expect("session retained");
    assert!(after_lvl_view.dirty);
    assert_eq!(after_lvl_view.merc.stats.level, 85);

    let lvl_bad_low = session.apply_intent(UiIntent::SetMercLevel { level: 0 });
    assert!(!lvl_bad_low.ok);
    assert_eq!(
        lvl_bad_low.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("merc_level_out_of_range")
    );
    assert_eq!(lvl_bad_low.session.unwrap().merc.stats.level, 85);

    let lvl_bad_high = session.apply_intent(UiIntent::SetMercLevel { level: 99 });
    assert!(!lvl_bad_high.ok);
    assert_eq!(
        lvl_bad_high.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("merc_level_out_of_range")
    );

    let act5_ok = session.apply_intent(UiIntent::SelectMercAct { act_index: 5 });
    assert!(act5_ok.ok);
    let act5_view = act5_ok.session.expect("session retained");
    assert!(act5_view.dirty);
    assert_eq!(act5_view.merc.act_index, 5);

    let act4_bad = session.apply_intent(UiIntent::SelectMercAct { act_index: 4 });
    assert!(!act4_bad.ok);
    assert_eq!(
        act4_bad.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("invalid_merc_act")
    );

    // Undo back to clean state before progression assertions
    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert!(session.apply_intent(UiIntent::Undo).ok);

    let all_quests_on = session.apply_intent(UiIntent::SetAllDiffQuests { completed: true });
    assert!(all_quests_on.ok);
    let prog = all_quests_on.session.unwrap().progression;
    assert!(!prog.quest_catalog.is_empty());
    assert!(!prog.waypoint_catalog.is_empty());
    assert_eq!(
        prog.hell_quests_completed.len(),
        prog.quest_catalog.len(),
        "SetAllDiffQuests must complete Hell quests up to catalog count"
    );

    let all_wps_on = session.apply_intent(UiIntent::SetAllDiffWaypoints { active: true });
    assert!(all_wps_on.ok);
    let wp_prog = all_wps_on.session.unwrap().progression;
    assert_eq!(
        wp_prog.hell_waypoints_active.len(),
        wp_prog.waypoint_catalog.len(),
        "SetAllDiffWaypoints must activate Hell waypoints up to catalog count"
    );

    let batch_wp = session.apply_intent(UiIntent::SetWaypointsBatch {
        difficulty: DifficultyMode::Normal,
        bits: vec![0, 1, 2],
        active: true,
    });
    assert!(batch_wp.ok);
    let wps = batch_wp.session.unwrap().progression.normal_waypoints_active;
    assert!(wps.contains(&0) && wps.contains(&1) && wps.contains(&2));

    let batch_quest = session.apply_intent(UiIntent::SetQuestsBatch {
        difficulty: DifficultyMode::Normal,
        keys: vec!["a1q1".to_string(), "a1q2".to_string()],
        completed: true,
    });
    assert!(batch_quest.ok);
    let quests = batch_quest
        .session
        .unwrap()
        .progression
        .normal_quests_completed;
    assert!(quests.contains(&"a1q1".to_string()) && quests.contains(&"a1q2".to_string()));

    session.push_temp_item(ItemCardView {
        index: 0,
        code: "r01".to_string(),
        name_en: "El Rune".to_string(),
        name_ko: "엘 룬".to_string(),
        quality: ItemQualityKind::QualityNormal,
        container: ContainerKind::TempInventory,
        slot_label: None,
        x: 0,
        y: 0,
        width: 1,
        height: 1,
        item_level: 1,
        affix_level: 1,
        base_attributes: vec![],
        base_attributes_ko: vec![],
        properties: vec![],
        properties_ko: vec![],
        set_name: None,
        set_name_ko: None,
        set_pieces: vec![],
        set_pieces_ko: vec![],
        piece_set_bonuses: vec![],
        set_bonuses: vec![],
        socket_count: 0,
        socketed_names: vec![],
        socketed_items: vec![],
        image_url: None,
        is_belt_consumable: false,
        detailed_properties: vec![],
        defense: None,
        current_durability: None,
        max_durability: None,
        quantity: None,
        max_quantity: None,
        is_ethereal: false,
        is_identified: true,
        max_sockets: 0,
        item_types: vec![],
        affix_slots: vec![],
        unique_version: None,
        unique_effects: vec![],
        rare_name_1: None,
        rare_name_2: None,
        edit_policy: d2r_core::projection::ItemEditPolicy::ImmutableCompact,
        allowed_quality_targets: vec![],
        allowed_free_quality_targets: vec![],
        is_socketable_insert: true,
        matched_runeword_id: None,
        matched_runeword_name_en: None,
        matched_runeword_name_ko: None,
        is_runeword_unapplied: false,
    });
    let projected = session.project();
    assert!(
        projected.items.iter().any(|item| {
            item.image_url
                .as_deref()
                .is_some_and(|url| url.starts_with("/item-vectors/") || url.starts_with("/item-images/"))
        }),
        "expected projected fixture items to resolve at least one local image/vector URL"
    );
    assert!(
        projected.items.iter().any(|item| !item.base_attributes.is_empty()),
        "expected projected fixture items to include formatter base_attributes (defense/damage/durability/req)"
    );
    assert_eq!(session.project().container_counts.temp_inventory, 1);
    let cleared = session.apply_intent(UiIntent::ClearTempInventory);
    assert!(cleared.ok);
    assert_eq!(cleared.session.unwrap().container_counts.temp_inventory, 0);
}

#[test]
fn elm_wire_intent_json_samples_decode_into_rust_ui_intent() {
    let samples = [
        r#"{"SelectResDifficulty":{"difficulty":"Hell"}}"#,
        r#"{"SelectSkillMode":{"mode":"Free"}}"#,
        r#"{"SetMercLevel":{"level":98}}"#,
        r#"{"SelectMercAct":{"act_index":5}}"#,
        r#"{"ToggleQuest":{"difficulty":"Nightmare","key":"a1q1"}}"#,
        r#"{"SetQuestsBatch":{"difficulty":"Normal","keys":["a1q1","a1q2"],"completed":true}}"#,
        r#"{"SetAllDiffQuests":{"completed":true}}"#,
        r#"{"ToggleWaypoint":{"difficulty":"Hell","bit":5}}"#,
        r#"{"SetWaypointsBatch":{"difficulty":"Normal","bits":[0,1,2],"active":false}}"#,
        r#"{"SetAllDiffWaypoints":{"active":true}}"#,
        r#""ClearTempInventory""#,
        r#""ToggleWeaponSwap""#,
        r#""DisposeHeldItem""#,
        r#"{"AdjustSkillRank":{"skill_id":221,"delta":1}}"#,
        r#""ResetSkills""#,
    ];

    for raw in samples {
        let decoded: UiIntent = serde_json::from_str(raw)
            .unwrap_or_else(|e| panic!("Failed to decode Elm UiIntent `{raw}`: {e}"));
        let reencoded = serde_json::to_string(&decoded).expect("reencode UiIntent");
        assert_eq!(reencoded, raw);
    }
}

#[test]
fn dirty_save_writeback_roundtrip_preserves_checksum_and_items() {
    let bytes =
        fixture_bytes("tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s");
    let mut session =
        EditorSession::from_bytes(&bytes, "TESTDRUID_Quest3_AnyaRescued.d2s").expect("load fixture");
    let initial = session.project();
    assert!(!initial.dirty);
    let initial_item_count = initial.items.len();

    let env1 = session.apply_intent(UiIntent::SetQuestsBatch {
        difficulty: DifficultyMode::Nightmare,
        keys: vec!["a1q1".to_string(), "a1q2".to_string()],
        completed: true,
    });
    assert!(env1.ok);
    assert!(env1.session.unwrap().dirty);

    let hell_waypoints = || UiIntent::SetWaypointsBatch {
        difficulty: DifficultyMode::Hell,
        bits: vec![0, 1, 2],
        active: true,
    };
    let blocked = session.apply_intent(hell_waypoints());
    assert!(!blocked.ok);
    assert_eq!(
        blocked.rejection.unwrap().raw_code,
        "waypoint_invariant_violation"
    );
    let mode = session.apply_intent(UiIntent::SelectWaypointMode {
        mode: EditMode::Free,
    });
    assert!(mode.ok);
    let env2 = session.apply_intent(hell_waypoints());
    assert!(env2.ok, "{:?}", env2.rejection);

    let exported = session.to_save_bytes().expect("export modified save bytes");
    let reparsed = d2r_core::save::Save::from_bytes(&exported).expect("reparse Save header");
    let recalc = d2r_core::engine::checksum::recalculate_checksum(&exported)
        .expect("recalculate exported checksum");
    assert_eq!(reparsed.header.checksum, recalc);

    let reloaded = EditorSession::from_bytes(&exported, "exported.d2s")
        .expect("reload exported save into EditorSession");
    let reloaded_view = reloaded.project();
    assert!(!reloaded_view.dirty);
    assert_eq!(reloaded_view.items.len(), initial_item_count);
    assert!(
        reloaded_view
            .progression
            .nightmare_quests_completed
            .contains(&"a1q1".to_string())
    );
    assert!(
        reloaded_view
            .progression
            .nightmare_quests_completed
            .contains(&"a1q2".to_string())
    );
    let hell_wps = &reloaded_view.progression.hell_waypoints_active;
    assert!(hell_wps.contains(&0) && hell_wps.contains(&1) && hell_wps.contains(&2));
}

#[test]
fn host_store_command_loopback_handles_load_intent_rejection_and_export() {
    use d2r_core::projection::host::{HostResponse, HostSessionStore};

    let mut store = HostSessionStore::new();
    let empty_resp: HostResponse = store.handle_json_line(r#"{"cmd":"get_session"}"#);
    assert!(!empty_resp.ok);
    assert_eq!(
        empty_resp.error.as_ref().map(|e| e.raw_code.as_str()),
        Some("no_session_loaded")
    );

    let malformed = store.handle_json_line(r#"{"cmd":"non_existent"}"#);
    assert!(!malformed.ok);
    assert_eq!(
        malformed.error.as_ref().map(|e| e.raw_code.as_str()),
        Some("invalid_host_request")
    );

    let bytes =
        fixture_bytes("tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s");
    let load_cmd = serde_json::json!({
        "cmd": "load_save_hex",
        "label": "TESTDRUID_Quest3_AnyaRescued.d2s",
        "hex": hex::encode(&bytes),
    })
    .to_string();
    let loaded = store.handle_json_line(&load_cmd);
    assert!(loaded.ok);
    let initial_session = loaded.envelope.session.expect("loaded session");
    assert_eq!(initial_session.char_name, "TESTDRUID");
    assert!(!initial_session.dirty);

    let bad_merc = store.handle_json_line(
        r#"{"cmd":"dispatch_intent","intent":{"SetMercLevel":{"level":120}}}"#,
    );
    assert!(!bad_merc.ok);
    assert_eq!(
        bad_merc.error.as_ref().map(|e| e.raw_code.as_str()),
        Some("merc_level_out_of_range")
    );
    assert!(
        !bad_merc.envelope.session.expect("session retained").dirty,
        "rejected intent must not mark session dirty"
    );

    let quest_mut = store.handle_json_line(
        r#"{"cmd":"dispatch_intent","intent":{"SetQuestsBatch":{"difficulty":"Hell","keys":["a1q1","a5q3"],"completed":true}}}"#,
    );
    assert!(quest_mut.ok);
    assert!(quest_mut.envelope.session.expect("mutated session").dirty);

    let exported = store.handle_json_line(r#"{"cmd":"export_save_hex"}"#);
    assert!(exported.ok);
    let hex_payload = exported.export_hex.expect("export hex");
    assert_eq!(exported.export_byte_len, Some(hex_payload.len() / 2));

    let mut store2 = HostSessionStore::new();
    let reload_cmd = serde_json::json!({
        "cmd": "load_save_hex",
        "label": "loopback.d2s",
        "hex": hex_payload,
    })
    .to_string();
    let reloaded = store2.handle_json_line(&reload_cmd);
    assert!(reloaded.ok);
    let reloaded_view = reloaded.envelope.session.expect("reloaded session");
    assert!(!reloaded_view.dirty);
    assert!(
        reloaded_view
            .progression
            .hell_quests_completed
            .contains(&"a1q1".to_string())
    );
    assert!(
        reloaded_view
            .progression
            .hell_quests_completed
            .contains(&"a5q3".to_string())
    );
}

#[test]
fn character_profile_and_stat_mutations_enforce_bounds_and_roundtrip_bytes() {
    use d2r_core::projection::CharacterField;

    let bytes =
        fixture_bytes("tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "TESTDRUID_Quest3_AnyaRescued.d2s")
        .expect("parse fixture");
    let initial = session.project();
    assert_eq!(initial.schema.level_min, 1);
    assert_eq!(initial.schema.level_max, 99);
    assert_eq!(initial.schema.gold_stash_max, 2_500_000);
    assert_eq!(initial.schema.gold_character_max, initial.char_level * 10_000);

    let bad_level = session.apply_intent(UiIntent::SetCharacterField {
        field: CharacterField::Level,
        value: 120,
    });
    assert!(!bad_level.ok);
    assert_eq!(
        bad_level.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("invalid_character_mutation")
    );
    assert!(!bad_level.session.expect("session stays valid").dirty);

    let bad_gold = session.apply_intent(UiIntent::SetCharacterField {
        field: CharacterField::GoldStash,
        value: 3_000_000,
    });
    assert!(!bad_gold.ok);
    assert_eq!(
        bad_gold.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("invalid_character_mutation")
    );

    let bad_name = session.apply_intent(UiIntent::SetCharacterName {
        name: "A".to_string(),
    });
    assert!(!bad_name.ok);

    assert!(
        session
            .apply_intent(UiIntent::SetCharacterField {
                field: CharacterField::Level,
                value: 50,
            })
            .ok
    );
    assert!(
        session
            .apply_intent(UiIntent::SelectStatMode {
                mode: EditMode::Free,
            })
            .ok
    );
    assert!(
        session
            .apply_intent(UiIntent::SetCharacterField {
                field: CharacterField::Strength,
                value: 200,
            })
            .ok
    );
    assert!(
        session
            .apply_intent(UiIntent::SetCharacterField {
                field: CharacterField::GoldStash,
                value: 1_234_567,
            })
            .ok
    );
    let after_name = session.apply_intent(UiIntent::SetCharacterName {
        name: "OrthoDruid".to_string(),
    });
    assert!(after_name.ok);
    let view = after_name.session.expect("mutated view");
    assert!(view.dirty);
    assert_eq!(view.char_level, 50);
    assert_eq!(view.stats.strength_base, 200);
    assert_eq!(view.stats.gold_stash, 1_234_567);
    assert_eq!(view.char_name, "OrthoDruid");
    assert_eq!(view.schema.gold_character_max, 500_000);

    // Character gold exceeding dynamically updated level * 10,000 is rejected cleanly.
    let over_char_gold = session.apply_intent(UiIntent::SetCharacterField {
        field: CharacterField::GoldCharacter,
        value: 600_000,
    });
    assert!(!over_char_gold.ok);

    let exported = session.to_save_bytes().expect("writeback character edits");
    let reloaded = EditorSession::from_bytes(&exported, "reloaded.d2s").expect("re-parse .d2s");
    let reloaded_view = reloaded.project();
    assert!(!reloaded_view.dirty);
    assert_eq!(reloaded_view.char_level, 50);
    assert_eq!(reloaded_view.stats.strength_base, 200);
    assert_eq!(reloaded_view.stats.gold_stash, 1_234_567);
    assert_eq!(reloaded_view.char_name, "OrthoDruid");
    assert_eq!(reloaded_view.items.len(), initial.items.len());
}

#[test]
fn move_item_validates_belt_shop_collisions_and_roundtrips_d2s() {
    let bytes = fixture_bytes("tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "TESTDRUID_Quest3_AnyaRescued.d2s")
        .expect("parse fixture");
    let view = session.project();

    // Find a non-consumable 1x1 or larger item in inventory/stash/cube to verify belt rejection.
    let non_consumable = view
        .items
        .iter()
        .find(|item| {
            !item.is_belt_consumable
                && matches!(
                    item.container,
                    ContainerKind::Inventory | ContainerKind::Stash | ContainerKind::Cube
                )
        })
        .expect("fixture should have a non-consumable container item")
        .clone();

    // Dropping on `"belt"` with non-consumable is rejected cleanly.
    let belt_reject = session.apply_intent(UiIntent::MoveItem {
        item_index: non_consumable.index,
        target_container: ContainerKind::Belt,
        x: 0,
        y: 0,
    });
    assert!(!belt_reject.ok);
    assert_eq!(
        belt_reject.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("belt_consumable_only")
    );

    // Select item for move: Rust projects allowed_move_targets and belt restriction without Undo pollution.
    let select_env = session.apply_intent(UiIntent::SelectItemForMove {
        item_index: Some(non_consumable.index),
    });
    assert!(select_env.ok);
    let select_view = select_env.session.expect("select view");
    assert_eq!(select_view.selected_move_item_index, Some(non_consumable.index));
    assert!(!select_view.can_undo);
    assert!(select_view.belt_move_restricted_reason.is_some());
    assert!(
        select_view
            .allowed_move_targets
            .iter()
            .any(|t| t.container == ContainerKind::Stash && t.x == 8 && t.y == 8)
    );
    assert!(
        !select_view
            .allowed_move_targets
            .iter()
            .any(|t| t.container == ContainerKind::Belt)
    );

    // Move a compact/stashable item to a free slot in stash (or cube) and verify Undo/Redo + .d2s roundtrip.
    let target_x = 8;
    let target_y = 8;
    let moved = session.apply_intent(UiIntent::MoveItem {
        item_index: non_consumable.index,
        target_container: ContainerKind::Stash,
        x: target_x,
        y: target_y,
    });
    assert!(moved.ok, "unexpected rejection: {:?}", moved.rejection);
    let moved_view = moved.session.expect("moved session");
    assert!(moved_view.can_undo);
    assert!(!moved_view.can_redo);
    assert_eq!(moved_view.selected_move_item_index, None);
    let moved_card = moved_view
        .items
        .iter()
        .find(|item| item.index == non_consumable.index)
        .expect("moved card");
    assert_eq!(moved_card.container, ContainerKind::Stash);
    assert_eq!(moved_card.x, target_x);
    assert_eq!(moved_card.y, target_y);

    // Undo restores the original container and coordinates.
    let undone = session.apply_intent(UiIntent::Undo);
    assert!(undone.ok);
    let undone_view = undone.session.expect("undone view");
    assert!(!undone_view.can_undo);
    assert!(undone_view.can_redo);
    let restored_card = undone_view
        .items
        .iter()
        .find(|item| item.index == non_consumable.index)
        .expect("restored card");
    assert_eq!(restored_card.container, non_consumable.container);
    assert_eq!(restored_card.x, non_consumable.x);
    assert_eq!(restored_card.y, non_consumable.y);

    // Redo re-applies the move to stash (8, 8).
    let redone = session.apply_intent(UiIntent::Redo);
    assert!(redone.ok);
    let redone_view = redone.session.expect("redone view");
    assert!(redone_view.can_undo);
    assert!(!redone_view.can_redo);
    let redone_card = redone_view
        .items
        .iter()
        .find(|item| item.index == non_consumable.index)
        .expect("redone card");
    assert_eq!(redone_card.container, ContainerKind::Stash);
    assert_eq!(redone_card.x, target_x);
    assert_eq!(redone_card.y, target_y);

    // Export and reload from .d2s bytes to verify binary persistence.
    let exported = session.to_save_bytes().expect("export moved item .d2s");
    let reloaded = EditorSession::from_bytes(&exported, "moved.d2s").expect("reload moved .d2s");
    let reloaded_view = reloaded.project();
    assert_eq!(reloaded_view.items.len(), view.items.len());
    let reloaded_card = reloaded_view
        .items
        .iter()
        .find(|item| {
            item.code == non_consumable.code
                && item.container == ContainerKind::Stash
                && item.x == target_x
                && item.y == target_y
        })
        .expect("moved item should persist in stash at (8, 8) after .d2s reload");
    assert_eq!(reloaded_card.name_en, non_consumable.name_en);
}

#[test]
fn cycle_13_shop_dispose_temp_inv_weapon_swap_and_skill_tree_roundtrip_d2s() {
    let bytes =
        fixture_bytes("tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "TESTDRUID_Quest3_AnyaRescued.d2s")
        .expect("parse fixture");
    let initial = session.project();
    assert_eq!(initial.active_weapon_set, 1);
    assert_eq!(initial.skills.len(), 30);
    let initial_item_count = initial.items.len();

    // 1. Toggle Weapon Swap I <-> II
    let swap_env = session.apply_intent(UiIntent::ToggleWeaponSwap);
    assert!(swap_env.ok);
    assert_eq!(swap_env.session.unwrap().active_weapon_set, 2);
    let swap_back = session.apply_intent(UiIntent::ToggleWeaponSwap);
    assert!(swap_back.ok);
    assert_eq!(swap_back.session.unwrap().active_weapon_set, 1);

    // 2. Move item to Temp Inventory (9x4), verify export guard, then move back or Undo
    let candidate = initial
        .items
        .iter()
        .find(|it| matches!(it.container, ContainerKind::Inventory | ContainerKind::Stash))
        .expect("find inventory or stash item")
        .clone();
    let to_temp = session.apply_intent(UiIntent::MoveItem {
        item_index: candidate.index,
        target_container: ContainerKind::TempInventory,
        x: 2,
        y: 1,
    });
    assert!(to_temp.ok);
    let temp_view = to_temp.session.unwrap();
    assert_eq!(temp_view.container_counts.temp_inventory, 1);
    assert!(
        session.to_save_bytes().is_err(),
        "export must be blocked while items remain in temp_inventory"
    );
    let undo_temp = session.apply_intent(UiIntent::Undo);
    assert!(undo_temp.ok);
    assert_eq!(undo_temp.session.unwrap().container_counts.temp_inventory, 0);

    // 3. Shop Dispose + Undo recovery
    assert!(
        session
            .apply_intent(UiIntent::SelectItemForMove {
                item_index: Some(candidate.index),
            })
            .ok
    );
    let disposed = session.apply_intent(UiIntent::DisposeHeldItem);
    assert!(disposed.ok);
    let disposed_view = disposed.session.unwrap();
    assert_eq!(disposed_view.items.len(), initial_item_count - 1);
    assert_eq!(disposed_view.selected_move_item_index, None);
    let undo_dispose = session.apply_intent(UiIntent::Undo);
    assert!(undo_dispose.ok);
    assert_eq!(undo_dispose.session.unwrap().items.len(), initial_item_count);

    // 4. Skill Tree Rank Allocation & ResetSkills + .d2s binary roundtrip
    let first_skill_id = initial.skills[0].skill_id;
    let reset_env = session.apply_intent(UiIntent::ResetSkills);
    assert!(reset_env.ok);
    let reset_view = reset_env.session.unwrap();
    assert_eq!(reset_view.stats.active_skill_count, 0);
    assert!(reset_view.stats.unspent_skill_points > 0);
    let unspent_after_reset = reset_view.stats.unspent_skill_points;

    let rank_up = session.apply_intent(UiIntent::AdjustSkillRank {
        skill_id: first_skill_id,
        delta: 1,
    });
    assert!(rank_up.ok);
    let ranked_view = rank_up.session.unwrap();
    assert_eq!(ranked_view.skills[0].level, 1);
    assert_eq!(
        ranked_view.stats.unspent_skill_points,
        unspent_after_reset - 1
    );
    assert_eq!(ranked_view.stats.active_skill_count, 1);

    let exported = session.to_save_bytes().expect("export skill edits .d2s");
    let reloaded = EditorSession::from_bytes(&exported, "skills.d2s").expect("reload skills .d2s");
    let reloaded_view = reloaded.project();
    assert_eq!(reloaded_view.skills[0].level, 1);
    assert_eq!(
        reloaded_view.stats.unspent_skill_points,
        unspent_after_reset - 1
    );
    assert_eq!(reloaded_view.stats.active_skill_count, 1);
}

#[test]
fn cycle_14_shop_catalog_spawn_and_roundtrip_d2s() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s");
    let bytes = fs::read(&path).expect("read TESTDRUID fixture");
    let mut session = EditorSession::from_bytes(&bytes, "TESTDRUID_Quest3_AnyaRescued.d2s")
        .expect("parse fixture");
    let initial = session.project();
    assert!(!initial.shop_catalog.is_empty(), "shop_catalog must be populated from d2r-data");
    let initial_count = initial.items.len();

    // 1. Spawn a Normal compact rune ("base:r33") into inventory and verify Undo/Redo
    let spawned_rune = session.apply_intent(UiIntent::SpawnShopItem {
        catalog_id: "base:r33".to_string(),
        target_container: ShopSpawnTarget::SpawnAuto,
    });
    assert!(spawned_rune.ok, "{}", spawned_rune.rejection.map(|r| r.message).unwrap_or_default());
    let view1 = spawned_rune.session.unwrap();
    assert!(view1.dirty);
    assert!(view1.can_undo);
    assert_eq!(view1.items.len(), initial_count + 1);
    assert_eq!(view1.items.last().unwrap().code.trim(), "r33");

    let undone = session.apply_intent(UiIntent::Undo);
    assert!(undone.ok);
    assert_eq!(undone.session.unwrap().items.len(), initial_count);

    let redone = session.apply_intent(UiIntent::Redo);
    assert!(redone.ok);
    assert_eq!(redone.session.unwrap().items.len(), initial_count + 1);

    // 2. Spawn a Unique item from shop_catalog into temp_inventory, verify export guard, move to stash, and export/reload .d2s
    let unique_entry = initial
        .shop_catalog
        .iter()
        .find(|c| c.quality == ItemQualityKind::QualityUnique)
        .expect("at least one Unique item in shop_catalog")
        .clone();
    let spawned_uniq = session.apply_intent(UiIntent::SpawnShopItem {
        catalog_id: unique_entry.catalog_id.clone(),
        target_container: ShopSpawnTarget::SpawnTempInventory,
    });
    assert!(spawned_uniq.ok, "{}", spawned_uniq.rejection.map(|r| r.message).unwrap_or_default());
    let view2 = spawned_uniq.session.unwrap();
    assert!(!view2.export_supported, "temp_inventory should guard .d2s export");
    let uniq_idx = view2.items.last().unwrap().index;

    assert!(
        session
            .apply_intent(UiIntent::SelectItemForMove {
                item_index: Some(uniq_idx),
            })
            .ok
    );
    let moved_to_stash = session.apply_intent(UiIntent::MoveItem {
        item_index: uniq_idx,
        target_container: ContainerKind::Stash,
        x: 6,
        y: 6,
    });
    assert!(moved_to_stash.ok, "{}", moved_to_stash.rejection.map(|r| r.message).unwrap_or_default());

    let exported = session.to_save_bytes().expect("export spawned shop items .d2s");
    let reloaded = EditorSession::from_bytes(&exported, "shop_spawned.d2s")
        .expect("reload exported save with spawned shop items");
    let reloaded_view = reloaded.project();
    assert_eq!(reloaded_view.items.len(), initial_count + 2);
}

#[test]
fn shop_catalog_includes_all_runes_gems_and_consumables() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s");
    let bytes = fs::read(&path).expect("read TESTDRUID fixture");
    let mut session = EditorSession::from_bytes(&bytes, "TESTDRUID_Quest3_AnyaRescued.d2s")
        .expect("parse fixture");
    let initial = session.project();
    let initial_count = initial.items.len();

    assert_eq!(initial.shop_grid, ShopGridSpecView::DEFAULT);
    for entry in &initial.shop_catalog {
        initial
            .shop_grid
            .validate_footprint(entry.width, entry.height)
            .unwrap_or_else(|e| panic!("catalog entry {} invalid footprint: {e}", entry.catalog_id));
    }

    let runes_gems_footprints: Vec<ShopTileFootprint> = initial
        .shop_catalog
        .iter()
        .enumerate()
        .filter(|(_, c)| c.quality == ItemQualityKind::QualityNormal && c.category == "runes_gems")
        .map(|(index, c)| ShopTileFootprint {
            index,
            width: c.width,
            height: c.height,
        })
        .collect();
    let runes_gems_pages = initial
        .shop_grid
        .pack_pages(&runes_gems_footprints)
        .expect("pack runes_gems pages");
    assert_eq!(runes_gems_pages.len(), 2);
    assert_eq!(runes_gems_pages[0].len(), 60);
    assert_eq!(runes_gems_pages[1].len(), 8);
    initial
        .shop_grid
        .validate_placed_pages(&runes_gems_pages)
        .expect("runes_gems pages must stay inside 10x6 grid without overlaps");

    let consumables_footprints: Vec<ShopTileFootprint> = initial
        .shop_catalog
        .iter()
        .enumerate()
        .filter(|(_, c)| c.quality == ItemQualityKind::QualityNormal && c.category == "consumables")
        .map(|(index, c)| ShopTileFootprint {
            index,
            width: c.width,
            height: c.height,
        })
        .collect();
    assert!(!consumables_footprints.is_empty());
    let consumables_pages = initial
        .shop_grid
        .pack_pages(&consumables_footprints)
        .expect("pack consumables pages");
    initial
        .shop_grid
        .validate_placed_pages(&consumables_pages)
        .expect("consumables pages must stay inside 10x6 grid without overlaps");

    // 1. All 33 runes (r01..=r33) must appear under runes_gems
    for idx in 1..=33 {
        let code = format!("r{idx:02}");
        let cid = format!("base:{code}");
        let entry = initial
            .shop_catalog
            .iter()
            .find(|c| c.catalog_id == cid)
            .unwrap_or_else(|| panic!("missing rune catalog entry {cid}"));
        assert_eq!(entry.quality, ItemQualityKind::QualityNormal);
        assert_eq!(entry.category, "runes_gems", "rune {code} must be in runes_gems");
    }

    // 2. All gem tiers, skulls, and runes from d2r-data::GEMS must appear under runes_gems
    assert!(!d2r_core::data::gems::GEMS.is_empty());
    for gem in d2r_core::data::gems::GEMS {
        let code = gem.code.trim();
        let cid = format!("base:{code}");
        let entry = initial
            .shop_catalog
            .iter()
            .find(|c| c.catalog_id == cid)
            .unwrap_or_else(|| panic!("missing gem/skull catalog entry {cid}"));
        assert_eq!(entry.quality, ItemQualityKind::QualityNormal);
        assert_eq!(entry.category, "runes_gems", "gem/skull {code} must be in runes_gems");
    }

    // 3. Compact consumables across healing/mana/rejuv/utility potions and scrolls
    for code in [
        "hp1", "hp2", "hp3", "hp4", "hp5", "mp1", "mp2", "mp3", "mp4", "mp5", "rvs", "rvl",
        "vps", "yps", "wms", "tsc", "isc",
    ] {
        let cid = format!("base:{code}");
        let entry = initial
            .shop_catalog
            .iter()
            .find(|c| c.catalog_id == cid)
            .unwrap_or_else(|| panic!("missing consumable catalog entry {cid}"));
        assert_eq!(entry.quality, ItemQualityKind::QualityNormal);
        assert_eq!(entry.category, "consumables", "consumable {code} must be in consumables");
    }

    // 4. Spawn representative items and verify .d2s roundtrip
    let spawn_ids = [
        "base:r01",
        "base:gcv",
        "base:skc",
        "base:hp1",
        "base:yps",
        "base:tsc",
    ];
    for cid in spawn_ids {
        let res = session.apply_intent(UiIntent::SpawnShopItem {
            catalog_id: cid.to_string(),
            target_container: ShopSpawnTarget::SpawnInventory,
        });
        assert!(
            res.ok,
            "failed to spawn {cid}: {}",
            res.rejection.map(|r| r.message).unwrap_or_default()
        );
    }

    let exported = session.to_save_bytes().expect("export save with spawned runes/gems/consumables");
    let reloaded = EditorSession::from_bytes(&exported, "shop_runes_gems_consumables.d2s")
        .expect("reload exported save");
    let reloaded_view = reloaded.project();
    assert_eq!(reloaded_view.items.len(), initial_count + spawn_ids.len());
}

#[test]
fn shop_catalog_includes_other_bases_and_excludes_white_jewelry_charms() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s");
    let bytes = fs::read(&path).expect("read TESTDRUID fixture");
    let mut session = EditorSession::from_bytes(&bytes, "TESTDRUID_Quest3_AnyaRescued.d2s")
        .expect("parse fixture");
    let initial = session.project();
    let initial_count = initial.items.len();

    let expected_codes = ["rin", "amu", "cm1", "cm2", "cm3", "jew"];
    for code in expected_codes {
        let cid = format!("base:{code}");
        let entry = initial
            .shop_catalog
            .iter()
            .find(|c| c.catalog_id == cid)
            .unwrap_or_else(|| panic!("missing other_bases catalog entry {cid}"));
        assert_eq!(entry.quality, ItemQualityKind::QualityNormal);
        assert_eq!(
            entry.category, "other_bases",
            "non-drop base {code} must be routed to other_bases"
        );
    }

    for entry in &initial.shop_catalog {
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

    let other_bases_footprints: Vec<ShopTileFootprint> = initial
        .shop_catalog
        .iter()
        .enumerate()
        .filter(|(_, c)| c.quality == ItemQualityKind::QualityNormal && c.category == "other_bases")
        .map(|(index, c)| ShopTileFootprint {
            index,
            width: c.width,
            height: c.height,
        })
        .collect();
    assert_eq!(other_bases_footprints.len(), expected_codes.len());
    let pages = initial
        .shop_grid
        .pack_pages(&other_bases_footprints)
        .expect("pack other_bases pages");
    initial
        .shop_grid
        .validate_placed_pages(&pages)
        .expect("other_bases pages must stay inside 10x6 grid without overlaps");

    let initial_normal_code_count = |code: &str| {
        initial
            .items
            .iter()
            .filter(|it| it.code.trim() == code && it.quality == ItemQualityKind::QualityNormal)
            .count()
    };
    let expected_counts: Vec<(&str, usize)> = expected_codes
        .iter()
        .map(|&code| (code, initial_normal_code_count(code) + 1))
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
    let reloaded =
        EditorSession::from_bytes(&exported, "shop_other_bases.d2s").expect("reload exported save");
    let reloaded_view = reloaded.project();
    assert_eq!(reloaded_view.items.len(), initial_count + expected_codes.len());
    for (code, expected_count) in expected_counts {
        let actual_count = reloaded_view
            .items
            .iter()
            .filter(|it| it.code.trim() == code && it.quality == ItemQualityKind::QualityNormal)
            .count();
        assert_eq!(
            actual_count, expected_count,
            "reloaded save missing Normal other_bases item {code}"
        );
    }
}

#[test]
fn cycle_15_revision_increments_and_intent_omits_static_shop_catalog() {
    fn assert_catalogs_omitted(view: &d2r_core::projection::SessionView) {
        assert!(view.shop_catalog.is_empty());
        assert!(view.stat_catalog.is_empty());
        assert_eq!(view.param_catalog, Default::default());
        assert!(view.affix_catalog.is_empty());
        assert!(view.rare_name_catalog.is_empty());
        assert!(view.rune_catalog.is_empty());
        assert!(view.unique_catalog.is_empty());
        assert!(view.runeword_catalog.is_empty());
    }

    let bytes =
        fixture_bytes("tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "TESTDRUID_Quest3_AnyaRescued.d2s")
        .expect("parse fixture");

    let initial = session.project();
    assert_eq!(initial.revision, 1);
    assert!(!initial.shop_catalog.is_empty());
    assert!(!initial.stat_catalog.is_empty());
    assert_ne!(initial.param_catalog, Default::default());
    assert!(!initial.affix_catalog.is_empty());
    assert!(!initial.rare_name_catalog.is_empty());
    assert!(!initial.rune_catalog.is_empty());
    assert!(!initial.unique_catalog.is_empty());
    assert!(!initial.runeword_catalog.is_empty());

    let env1 = session.apply_intent(UiIntent::SelectResDifficulty {
        difficulty: DifficultyMode::Hell,
    });
    assert!(env1.ok);
    let view1 = env1.session.expect("session after intent");
    assert_eq!(view1.revision, 2);
    assert_catalogs_omitted(&view1);

    // Failed intent must NOT increment revision.
    let bad = session.apply_intent(UiIntent::SetMercLevel { level: 0 });
    assert!(!bad.ok);
    assert_catalogs_omitted(bad.session.as_ref().expect("session after rejection"));
    assert_eq!(
        bad.session.as_ref().map(|s| s.revision),
        Some(2),
        "Failed intent must preserve current revision"
    );
    assert_eq!(session.project().revision, 2);
}

#[test]
fn cycle_17_item_mutation_enforces_bit_width_and_roundtrip_bounds() {
    let bytes =
        fixture_bytes("tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "TESTDRUID_Quest3_AnyaRescued.d2s")
        .expect("parse fixture");

    let view = session.project();

    // 1. Property bounds must come from STAT_COSTS (never hardcoded -10000..=10000) and exclude 511.
    let prop_item = view
        .items
        .iter()
        .find(|it| !it.detailed_properties.is_empty())
        .expect("at least one item with detailed_properties");
    assert!(
        prop_item.detailed_properties.iter().all(|p| p.stat_id != 511),
        "terminator stat 511 must not be exposed"
    );
    let target_prop = &prop_item.detailed_properties[0];
    let overflow_delta = (target_prop.max_value - target_prop.value).saturating_add(1);
    let prop_oob = session.apply_intent(UiIntent::MutateItemProperty {
        item_index: prop_item.index,
        stat_id: target_prop.stat_id,
        delta: overflow_delta,
    });
    assert!(!prop_oob.ok, "out-of-range property delta must be rejected");
    let prop_rej = prop_oob.rejection.expect("rejection details");
    assert_eq!(prop_rej.code, RejectionCode::RejectionStatOutOfRange);
    assert_eq!(
        prop_rej.suggested_action,
        Some(SuggestedRecovery::SuggestAdjustValue)
    );

    // 2. Base fields: defense bit-width, current_durability > max_durability, and missing quantity.
    if let Some(armor) = view
        .items
        .iter()
        .find(|it| it.defense.is_some() && it.max_durability.is_some() && it.quantity.is_none())
    {
        let def_oob = session.apply_intent(UiIntent::MutateItemBase {
            item_index: armor.index,
            defense: Some(99_999),
            max_durability: None,
            current_durability: None,
            quantity: None,
            is_ethereal: None,
        });
        assert!(!def_oob.ok, "defense above bit-width must be rejected");
        assert_eq!(
            def_oob.rejection.unwrap().code,
            RejectionCode::RejectionStatOutOfRange
        );

        let max_dur = armor.max_durability.unwrap();
        let dur_oob = session.apply_intent(UiIntent::MutateItemBase {
            item_index: armor.index,
            defense: None,
            max_durability: None,
            current_durability: Some(max_dur + 1),
            quantity: None,
            is_ethereal: None,
        });
        assert!(!dur_oob.ok, "current_durability > max_durability must be rejected");
        assert_eq!(
            dur_oob.rejection.unwrap().code,
            RejectionCode::RejectionStatOutOfRange
        );

        let qty_na = session.apply_intent(UiIntent::MutateItemBase {
            item_index: armor.index,
            defense: None,
            max_durability: None,
            current_durability: None,
            quantity: Some(5),
            is_ethereal: None,
        });
        assert!(!qty_na.ok, "mutating quantity on non-stackable item must be rejected");
    }

    // 3. The native Tome of Identify has a source cap of 20 and stores 13.
    {
        let stack = view.items.iter().find(|it| it.code.trim() == "ibk").expect("native tome");
        assert_eq!(stack.quantity, Some(13));
        let qty_oob = session.apply_intent(UiIntent::MutateItemBase {
            item_index: stack.index,
            defense: None,
            max_durability: None,
            current_durability: None,
            quantity: Some(999),
            is_ethereal: None,
        });
        assert!(!qty_oob.ok, "quantity above 9-bit limit must be rejected");
        assert_eq!(
            qty_oob.rejection.unwrap().code,
            RejectionCode::RejectionStatOutOfRange
        );

        let set_quantity = |quantity| UiIntent::MutateItemBase {
            item_index: stack.index,
            defense: None,
            max_durability: None,
            current_durability: None,
            quantity: Some(quantity),
            is_ethereal: None,
        };
        let above_cap = session.apply_intent(set_quantity(21));
        assert!(!above_cap.ok);
        assert_eq!(above_cap.rejection.unwrap().raw_code, "quantity_out_of_range");
        assert_eq!(session.to_save_bytes().unwrap(), bytes);

        let qty_ok = session.apply_intent(set_quantity(20));
        assert!(qty_ok.ok, "source maximum should succeed");

        let exported = session.to_save_bytes().expect("export .d2s");
        let reloaded =
            EditorSession::from_bytes(&exported, "qty_roundtrip.d2s").expect("reload .d2s");
        let reloaded_stack = reloaded
            .project()
            .items
            .into_iter()
            .find(|it| it.index == stack.index)
            .expect("reloaded stack item");
        assert_eq!(reloaded_stack.quantity, Some(20));
        assert!(session.apply_intent(set_quantity(13)).ok);
        assert_eq!(session.to_save_bytes().unwrap(), bytes);
    }
}

#[test]
fn cycle_18_merc_item_move_act_swap_replaced_staging_and_d2s_roundtrip() {
    let bytes = fixture_bytes(
        "tests/fixtures/savegames/gameplay/normal/act3/TESTASSASSIN_Act3_ColdMercLvl21.d2s",
    );
    let mut session =
        EditorSession::from_bytes(&bytes, "TESTASSASSIN_Act3_ColdMercLvl21.d2s").expect("parse");

    let initial = session.project();
    assert!(initial.merc.hired);
    assert_eq!(initial.merc.act_index, 3);
    assert_eq!(initial.merc_items.len(), 2);

    // 1. Move one mercenary item (helm) to stash (free 10x10 space) and back to merc slot 1.
    let helm_idx = initial
        .merc_items
        .iter()
        .find(|it| it.x == 1)
        .expect("merc helm")
        .index;
    assert!(
        session
            .apply_intent(UiIntent::SelectItemForMove {
                item_index: Some(helm_idx),
            })
            .ok
    );
    let moved_to_stash = session.apply_intent(UiIntent::MoveItem {
        item_index: helm_idx,
        target_container: ContainerKind::Stash,
        x: 7,
        y: 7,
    });
    assert!(
        moved_to_stash.ok,
        "{}",
        moved_to_stash.rejection.map(|r| r.message).unwrap_or_default()
    );
    assert_eq!(moved_to_stash.session.unwrap().merc_items.len(), 1);

    let moved_back = session.apply_intent(UiIntent::MoveItem {
        item_index: helm_idx,
        target_container: ContainerKind::MercEquipment,
        x: 1,
        y: 0,
    });
    assert!(moved_back.ok);
    assert_eq!(moved_back.session.unwrap().merc_items.len(), 2);

    // 2. Switch Act 3 -> Act 2: old merc & 2 items move to Replaced Staging, export guarded.
    let switch_act2 = session.apply_intent(UiIntent::SelectMercAct { act_index: 2 });
    assert!(switch_act2.ok);
    let act2_view = switch_act2.session.unwrap();
    assert_eq!(act2_view.merc.act_index, 2);
    assert_eq!(act2_view.merc.available_subtypes.len(), 6);
    let holy_freeze = session.apply_intent(UiIntent::SelectMercSubtype {
        act_index: 2,
        subtype_id: 10,
    });
    assert!(holy_freeze.ok);
    let hf_view = holy_freeze.session.unwrap();
    assert_eq!(hf_view.merc.subtype_id, 10);
    assert!(hf_view.merc.subtype_name.contains("Holy Freeze"));
    assert_eq!(hf_view.merc_replaced_items.len(), 2);
    assert_eq!(act2_view.merc.available_names.len(), 21);
    assert!(!act2_view.merc.name.is_empty());
    let named_emilio = session.apply_intent(UiIntent::SelectMercName { name_id: 7 });
    assert!(named_emilio.ok);
    let emilio_view = named_emilio.session.unwrap();
    assert_eq!(emilio_view.merc.name, "Emilio");
    assert_eq!(emilio_view.merc.name_ko, "에밀리오");
    assert_eq!(act2_view.merc_items.len(), 0);
    assert_eq!(act2_view.merc_replaced_items.len(), 2);
    assert_eq!(act2_view.merc.dismissed.as_ref().map(|d| d.act_index), Some(3));
    assert!(!act2_view.export_supported);

    // Staged items moved out of MercReplaced can be re-staged into MercReplaced
    // while Replaced Staging is active.
    let pulled_out = session.apply_intent(UiIntent::MoveItem {
        item_index: helm_idx,
        target_container: ContainerKind::TempInventory,
        x: 0,
        y: 0,
    });
    assert!(pulled_out.ok);
    assert_eq!(pulled_out.session.unwrap().merc_replaced_items.len(), 1);

    let drop_replaced = session.apply_intent(UiIntent::MoveItem {
        item_index: helm_idx,
        target_container: ContainerKind::MercReplaced,
        x: 1,
        y: 0,
    });
    assert!(drop_replaced.ok);
    assert_eq!(drop_replaced.session.unwrap().merc_replaced_items.len(), 2);

    // 3. Restore Replaced Mercenary -> swaps Act 3 and its 2 items back.
    let restored = session.apply_intent(UiIntent::RestoreReplacedMerc);
    assert!(restored.ok);
    let restored_view = restored.session.unwrap();
    assert_eq!(restored_view.merc.act_index, 3);
    assert_eq!(restored_view.merc_items.len(), 2);
    assert_eq!(restored_view.merc_replaced_items.len(), 0);

    // 4. Switch Act 3 -> Act 1, then Reclaim & Clear replaced staging, change level, and roundtrip .d2s!
    assert!(session.apply_intent(UiIntent::SelectMercAct { act_index: 1 }).ok);
    let cleared = session.apply_intent(UiIntent::ClearReplacedMerc {
        reclaim_to_storage: true,
    });
    assert!(cleared.ok);
    let cleared_view = cleared.session.unwrap();
    assert!(cleared_view.export_supported);
    assert!(cleared_view.merc.dismissed.is_none());
    assert!(cleared_view.merc_replaced_items.is_empty());

    let drop_when_inactive = session.apply_intent(UiIntent::MoveItem {
        item_index: helm_idx,
        target_container: ContainerKind::MercReplaced,
        x: 1,
        y: 0,
    });
    assert!(!drop_when_inactive.ok);

    assert!(session.apply_intent(UiIntent::SetMercLevel { level: 55 }).ok);
    let named_elly = session.apply_intent(UiIntent::SelectMercName { name_id: 4 });
    assert!(named_elly.ok);

    let exported = session.to_save_bytes().expect("export merc changes .d2s");
    let reloaded = EditorSession::from_bytes(&exported, "merc_roundtrip.d2s").expect("reload .d2s");
    let reloaded_view = reloaded.project();
    assert_eq!(reloaded_view.merc.act_index, 1);
    assert_eq!(reloaded_view.merc.name_id, 4);
    assert_eq!(reloaded_view.merc.name, "Elly");
    assert_eq!(reloaded_view.merc.stats.level, 55);
}

#[test]
fn cycle_19_quick_move_duplicate_delete_and_d2s_roundtrip() {
    let bytes =
        fixture_bytes("tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s");
    let mut session =
        EditorSession::from_bytes(&bytes, "TESTDRUID_Quest3_AnyaRescued.d2s").expect("parse");

    let initial = session.project();
    let initial_count = initial.items.len();
    let charm = initial
        .items
        .iter()
        .find(|it| it.container == ContainerKind::Inventory && it.width == 1 && it.height == 1)
        .expect("1x1 inventory charm");

    // 1. QuickMoveItem to Stash finds first free slot and moves item cleanly.
    let qm = session.apply_intent(UiIntent::QuickMoveItem {
        item_index: charm.index,
        target_container: ContainerKind::Stash,
    });
    assert!(qm.ok, "{:?}", qm.rejection);
    let qm_view = qm.session.unwrap();
    let moved_card = qm_view
        .items
        .iter()
        .find(|it| it.index == charm.index)
        .expect("moved card");
    assert_eq!(moved_card.container, ContainerKind::Stash);

    // 2. DuplicateItem clones item into free Inventory/Stash/TempInventory slot.
    let dup = session.apply_intent(UiIntent::DuplicateItem {
        item_index: charm.index,
    });
    assert!(dup.ok, "{:?}", dup.rejection);
    let dup_view = dup.session.unwrap();
    assert_eq!(dup_view.items.len(), initial_count + 1);

    // 3. DeleteItem removes the cloned item and Undo restores it.
    let cloned_idx = dup_view.items.last().expect("cloned item").index;
    let del = session.apply_intent(UiIntent::DeleteItem {
        item_index: cloned_idx,
    });
    assert!(del.ok, "{:?}", del.rejection);
    assert_eq!(del.session.unwrap().items.len(), initial_count);

    let undone = session.apply_intent(UiIntent::Undo);
    assert!(undone.ok);
    assert_eq!(undone.session.unwrap().items.len(), initial_count + 1);

    // 4. Export .d2s and reload to verify duplicated item + quick-moved item persist.
    let exported = session.to_save_bytes().expect("export cycle 19 .d2s");
    let reloaded = EditorSession::from_bytes(&exported, "cycle19.d2s").expect("reload .d2s");
    assert_eq!(reloaded.project().items.len(), initial_count + 1);
}

#[test]
fn duplicate_v3_helmet_and_jewels_get_distinct_saved_ids() {
    use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
    use d2r_core::domain::item::{HuffmanTree, Item};

    fn tree_ids(item: &Item) -> impl Iterator<Item = u32> + '_ {
        item.header.id.into_iter().chain(
            item.socketed_items
                .iter()
                .filter_map(|child| child.header.id),
        )
    }

    fn stored_bits(bytes: &[u8], item: &Item) -> Vec<bool> {
        (item.range.start..item.range.end)
            .map(|bit| bytes[bit as usize / 8] & (1 << (bit % 8)) != 0)
            .collect()
    }

    let original = fixture_bytes(
        "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_Rogue_Stats_Verify.d2s",
    );
    let tree = HuffmanTree::new();
    let before = PlayerItemStream::read(&original, &tree).unwrap();
    assert_eq!(before.dialect, ItemStreamDialect::D2rV3);
    assert!(before.diagnostics.is_empty());
    let source_index = 6;
    let source = &before.items[source_index];
    assert_eq!(source.code.trim(), "cap");
    assert_eq!(source.header.id, Some(751292568));
    assert_eq!(source.socketed_items.len(), 2);

    let mut session = EditorSession::from_bytes(&original, "source.d2s").unwrap();
    let duplicate = || UiIntent::DuplicateItem {
        item_index: source_index as i32,
    };
    let result = session.apply_intent(duplicate());
    assert!(result.ok, "{:?}", result.rejection);
    let edited = session.to_save_bytes().unwrap();
    let after = PlayerItemStream::read(&edited, &tree).unwrap();
    assert_eq!(after.dialect, before.dialect);
    assert!(after.diagnostics.is_empty());
    assert_eq!(after.items.len(), before.items.len() + 1);

    let copied = after.items.last().unwrap();
    assert_eq!(copied.code, source.code);
    assert_eq!(copied.quality, source.quality);
    assert_eq!(copied.sockets, source.sockets);
    assert_eq!(copied.level, source.level);
    assert_eq!(copied.socketed_items.len(), 2);
    let mut ids: std::collections::BTreeSet<_> = before.items.iter().flat_map(tree_ids).collect();
    let new_ids: Vec<_> = tree_ids(copied).collect();
    assert_eq!(new_ids.len(), 3);
    for id in new_ids {
        assert!(ids.insert(id), "copy reused saved item ID {id}");
    }

    for (old, new) in source.socketed_items.iter().zip(&copied.socketed_items) {
        assert_eq!(old.code.trim(), "jew");
        assert_eq!(new.code, old.code);
        assert_eq!(new.id, new.header.id);
        let old_id = old.header.id.unwrap();
        let new_id = new.header.id.unwrap();
        let old_id_bits: Vec<_> = (0..32).map(|bit| old_id & (1 << bit) != 0).collect();
        let new_id_bits: Vec<_> = (0..32).map(|bit| new_id & (1 << bit) != 0).collect();
        let mut expected = stored_bits(&original, old);
        let id_offsets: Vec<_> = expected
            .windows(32)
            .enumerate()
            .filter_map(|(offset, window)| (window == old_id_bits).then_some(offset))
            .collect();
        assert_eq!(
            id_offsets.len(),
            1,
            "the fixture must anchor the saved ID unambiguously"
        );
        let start = id_offsets[0];
        expected[start..start + 32].copy_from_slice(&new_id_bits);
        assert_eq!(
            stored_bits(&edited, new),
            expected,
            "copied jewel changed outside the ID field"
        );
    }

    let count_offset = before.items[0].range.start as usize / 8 - 2;
    let before_tail = before.items.last().unwrap().range.end as usize / 8;
    let after_tail = copied.range.end as usize / 8;
    assert_eq!(copied.range.start as usize / 8, before_tail);
    assert_eq!(&edited[..8], &original[..8]);
    assert_eq!(&edited[16..count_offset], &original[16..count_offset]);
    assert_eq!(
        &edited[count_offset + 2..before_tail],
        &original[count_offset + 2..before_tail]
    );
    assert_eq!(&edited[after_tail..], &original[before_tail..]);

    let rejected = session.apply_intent(duplicate());
    assert_eq!(rejected.rejection.unwrap().raw_code, "already_holding_item");
    assert_eq!(session.to_save_bytes().unwrap(), edited);
    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert_eq!(session.to_save_bytes().unwrap(), original);
    assert!(session.apply_intent(UiIntent::Redo).ok);
    assert_eq!(session.to_save_bytes().unwrap(), edited);

    let mut reopened = EditorSession::from_bytes(&edited, "duplicated.d2s").unwrap();
    assert!(
        reopened
            .apply_intent(UiIntent::DeleteItem {
                item_index: before.items.len() as i32
            })
            .ok
    );
    assert_eq!(reopened.to_save_bytes().unwrap(), original);
}

#[test]
fn duplicate_v3_compact_item_preserves_idless_layout() {
    use d2r_core::domain::item::HuffmanTree;
    use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};

    let original = fixture_bytes("tests/fixtures/savegames/retail/amazon_initial.d2s");
    let tree = HuffmanTree::new();
    let before = PlayerItemStream::read(&original, &tree).unwrap();
    assert_eq!(before.dialect, ItemStreamDialect::D2rV3);
    let index = before
        .items
        .iter()
        .position(|item| item.header.is_compact)
        .unwrap();
    let source = &before.items[index];
    assert_eq!(source.header.id, None);

    let mut session = EditorSession::from_bytes(&original, "source.d2s").unwrap();
    let result = session.apply_intent(UiIntent::DuplicateItem {
        item_index: index as i32,
    });
    assert!(result.ok, "{:?}", result.rejection);
    let edited = session.to_save_bytes().unwrap();
    let after = PlayerItemStream::read(&edited, &tree).unwrap();
    assert_eq!(after.dialect, before.dialect);
    assert!(after.diagnostics.is_empty());
    assert_eq!(after.items.len(), before.items.len() + 1);
    let copy = after.items.last().unwrap();
    assert_eq!(copy.code, source.code);
    assert!(copy.header.is_compact);
    assert_eq!(copy.header.id, None);
    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert_eq!(session.to_save_bytes().unwrap(), original);
}

#[test]
fn cycle_20_add_remove_item_property_and_d2s_roundtrip() {
    let bytes = fixture_bytes(
        "tests/fixtures/savegames/gameplay/normal/act3/TESTASSASSIN_Act3_ColdMercLvl21.d2s",
    );
    let mut session =
        EditorSession::from_bytes(&bytes, "TESTASSASSIN_Act3_ColdMercLvl21.d2s").expect("parse");
    let initial = session.project();

    // Verify stat_catalog is populated from d2r-data STAT_COSTS and contains strength (#0).
    assert!(
        !initial.stat_catalog.is_empty(),
        "stat_catalog should be populated on initial project()"
    );
    assert!(initial.stat_catalog.iter().any(|s| s.stat_id == 0 && s.name == "strength"));

    // Pick a non-compact item with properties.
    let target_item = initial
        .items
        .iter()
        .find(|it| !it.detailed_properties.is_empty())
        .expect("non-compact item with detailed_properties");
    let chosen_stat = initial
        .stat_catalog
        .iter()
        .find(|s| {
            s.param_bits == 0
                && !target_item
                    .detailed_properties
                    .iter()
                    .any(|p| p.stat_id == s.stat_id)
                && s.max_value >= 15
        })
        .expect("unused writable stat");

    // 1. AddItemProperty injects the new stat and omits static catalogs in delta projection.
    let add_env = session.apply_intent(UiIntent::AddItemProperty {
        item_index: target_item.index,
        stat_id: chosen_stat.stat_id,
        value: 15,
        param: 0,
    });
    assert!(add_env.ok, "{:?}", add_env.rejection);
    let add_view = add_env.session.unwrap();
    assert!(
        add_view.stat_catalog.is_empty(),
        "project_after_intent should omit static stat_catalog"
    );
    let updated = add_view
        .items
        .iter()
        .find(|it| it.index == target_item.index)
        .expect("updated item");
    assert!(
        updated
            .detailed_properties
            .iter()
            .any(|p| p.stat_id == chosen_stat.stat_id && p.value == 15)
    );

    // 2. Duplicate stat add is rejected cleanly.
    let dup_err = session.apply_intent(UiIntent::AddItemProperty {
        item_index: target_item.index,
        stat_id: chosen_stat.stat_id,
        value: 10,
        param: 0,
    });
    assert!(!dup_err.ok);

    // 3. RemoveItemProperty removes it and Undo restores it.
    let rem_env = session.apply_intent(UiIntent::RemoveItemProperty {
        item_index: target_item.index,
        stat_id: chosen_stat.stat_id,
    });
    assert!(rem_env.ok, "{:?}", rem_env.rejection);
    assert!(
        !rem_env
            .session
            .unwrap()
            .items
            .iter()
            .find(|it| it.index == target_item.index)
            .unwrap()
            .detailed_properties
            .iter()
            .any(|p| p.stat_id == chosen_stat.stat_id)
    );

    let undo_env = session.apply_intent(UiIntent::Undo);
    assert!(undo_env.ok);
    assert!(
        undo_env
            .session
            .unwrap()
            .items
            .iter()
            .find(|it| it.index == target_item.index)
            .unwrap()
            .detailed_properties
            .iter()
            .any(|p| p.stat_id == chosen_stat.stat_id && p.value == 15)
    );

    // 4. .d2s export and reload preserves the injected property.
    let exported = session.to_save_bytes().expect("export cycle 20 .d2s");
    let reloaded = EditorSession::from_bytes(&exported, "cycle20.d2s").expect("reload .d2s");
    let reloaded_item = reloaded
        .project()
        .items
        .into_iter()
        .find(|it| it.index == target_item.index)
        .expect("reloaded item");
    assert!(
        reloaded_item
            .detailed_properties
            .iter()
            .any(|p| p.stat_id == chosen_stat.stat_id && p.value == 15)
    );

    // 5. Cycle 22: parameterized stat injection (param_bits > 0) + out-of-range param rejection + .d2s roundtrip.
    let param_stat = initial
        .stat_catalog
        .iter()
        .find(|s| {
            s.param_bits >= 4
                && !reloaded_item
                    .detailed_properties
                    .iter()
                    .any(|p| p.stat_id == s.stat_id)
                && s.max_value >= 2
                && s.min_value <= 2
        })
        .expect("parameterized writable stat in catalog");

    let bad_param_err = session.apply_intent(UiIntent::AddItemProperty {
        item_index: target_item.index,
        stat_id: param_stat.stat_id,
        value: 2,
        param: -1,
    });
    assert!(!bad_param_err.ok, "negative param must be rejected");

    let add_param_env = session.apply_intent(UiIntent::AddItemProperty {
        item_index: target_item.index,
        stat_id: param_stat.stat_id,
        value: 2,
        param: 7,
    });
    assert!(add_param_env.ok, "{:?}", add_param_env.rejection);

    let set_param_env = session.apply_intent(UiIntent::SetItemPropertyParam {
        item_index: target_item.index,
        stat_id: param_stat.stat_id,
        param: 12,
    });
    assert!(set_param_env.ok, "{:?}", set_param_env.rejection);

    let exported_param = session.to_save_bytes().expect("export cycle 22 param .d2s");
    let reloaded_param = EditorSession::from_bytes(&exported_param, "cycle22_param.d2s")
        .expect("reload cycle 22 param .d2s");
    let reloaded_param_item = reloaded_param
        .project()
        .items
        .into_iter()
        .find(|it| it.index == target_item.index)
        .expect("reloaded param item");
    assert!(
        reloaded_param_item
            .detailed_properties
            .iter()
            .any(|p| p.stat_id == param_stat.stat_id && p.value == 2 && p.param == 12),
        "expected stat {} with value=2, param=12 after .d2s roundtrip",
        param_stat.stat_id
    );
}

#[test]
fn cycle21_socketed_item_view_and_gold_roundtrip() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s");
    let bytes = std::fs::read(&fixture).expect("read TESTDRUID fixture");
    let mut session = EditorSession::from_bytes(&bytes, "TESTDRUID_Quest3_AnyaRescued.d2s")
        .expect("parse fixture");

    let initial_view = session.project();
    assert!(initial_view.merc.persistence_supported);
    for item in initial_view.items.iter().chain(initial_view.merc_items.iter()) {
        assert_eq!(item.socketed_items.len(), item.socketed_names.len());
        assert!(item.socket_count >= item.socketed_items.len() as i32);
    }

    let stash_env = session.apply_intent(UiIntent::SetCharacterField {
        field: d2r_core::projection::CharacterField::GoldStash,
        value: 777_777,
    });
    assert!(stash_env.ok);
    let inv_env = session.apply_intent(UiIntent::SetCharacterField {
        field: d2r_core::projection::CharacterField::GoldCharacter,
        value: 55_555,
    });
    assert!(inv_env.ok);

    let exported = session.to_save_bytes().expect("export cycle 21 .d2s");
    let reloaded = EditorSession::from_bytes(&exported, "cycle21.d2s").expect("reload .d2s");
    let reloaded_view = reloaded.project();
    assert_eq!(reloaded_view.stats.gold_stash, 777_777);
    assert_eq!(reloaded_view.stats.gold_inventory, 55_555);
}

#[test]
fn cycle_23_item_forge_draft_staging_apply_discard_and_undo_roundtrip() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/savegames/gameplay/normal/act3/TESTASSASSIN_Act3_ColdMercLvl21.d2s");
    let bytes = std::fs::read(&fixture).expect("read fixture");
    let mut session = EditorSession::from_bytes(&bytes, "TESTASSASSIN_Act3_ColdMercLvl21.d2s")
        .expect("load session");
    let initial = session.project();
    let target_item = initial
        .items
        .iter()
        .find(|it| !it.detailed_properties.is_empty())
        .expect("non-compact item");
    let chosen_stat = initial
        .stat_catalog
        .iter()
        .find(|s| {
            s.param_bits == 0
                && !target_item
                    .detailed_properties
                    .iter()
                    .any(|p| p.stat_id == s.stat_id)
                && s.max_value >= 25
        })
        .expect("unused stat");

    // 1. Open draft and mutate; main session & undo_stack remain untouched and export is guarded while draft is dirty.
    let open_env = session.apply_intent(UiIntent::OpenItemForgeDraft {
        item_index: target_item.index,
    });
    assert!(open_env.ok);
    let open_view = open_env.session.unwrap();
    assert!(!open_view.active_item_draft.as_ref().unwrap().dirty);
    assert!(open_view.export_supported);

    let add_draft_env = session.apply_intent(UiIntent::AddItemProperty {
        item_index: target_item.index,
        stat_id: chosen_stat.stat_id,
        value: 20,
        param: 0,
    });
    assert!(add_draft_env.ok);
    let draft_view = add_draft_env.session.unwrap();
    assert!(!draft_view.dirty, "main session must stay clean while editing draft");
    assert!(!draft_view.can_undo, "draft edits must not pollute main undo_stack");
    assert!(!draft_view.export_supported, "dirty draft must block .d2s export");
    let active_draft = draft_view.active_item_draft.as_ref().unwrap();
    assert!(active_draft.dirty);
    assert!(
        active_draft
            .card
            .detailed_properties
            .iter()
            .any(|p| p.stat_id == chosen_stat.stat_id && p.value == 20)
    );
    assert!(
        !draft_view
            .items
            .iter()
            .find(|it| it.index == target_item.index)
            .unwrap()
            .detailed_properties
            .iter()
            .any(|p| p.stat_id == chosen_stat.stat_id),
        "main items must not reflect draft edits before ApplyItemForgeDraft"
    );

    // 2. Discard draft drops staged changes cleanly.
    let discard_env = session.apply_intent(UiIntent::DiscardItemForgeDraft);
    assert!(discard_env.ok);
    let discarded = discard_env.session.unwrap();
    assert!(discarded.active_item_draft.is_none());
    assert!(!discarded.dirty);
    assert!(discarded.export_supported);

    // 3. Open again, make two edits, Apply commits atomically in 1 Undo step.
    assert!(
        session
            .apply_intent(UiIntent::OpenItemForgeDraft {
                item_index: target_item.index,
            })
            .ok
    );
    assert!(
        session
            .apply_intent(UiIntent::AddItemProperty {
                item_index: target_item.index,
                stat_id: chosen_stat.stat_id,
                value: 20,
                param: 0,
            })
            .ok
    );
    assert!(
        session
            .apply_intent(UiIntent::MutateItemProperty {
                item_index: target_item.index,
                stat_id: chosen_stat.stat_id,
                delta: 5,
            })
            .ok
    );
    let apply_env = session.apply_intent(UiIntent::ApplyItemForgeDraft);
    assert!(apply_env.ok, "{:?}", apply_env.rejection);
    let applied = apply_env.session.unwrap();
    assert!(applied.active_item_draft.is_none());
    assert!(applied.dirty);
    assert!(applied.can_undo);
    assert!(applied.export_supported);
    assert!(
        applied
            .items
            .iter()
            .find(|it| it.index == target_item.index)
            .unwrap()
            .detailed_properties
            .iter()
            .any(|p| p.stat_id == chosen_stat.stat_id && p.value == 25)
    );

    // 4. Single Undo reverts the entire draft transaction; Redo restores it for .d2s roundtrip.
    let undo_env = session.apply_intent(UiIntent::Undo);
    assert!(undo_env.ok);
    let undone = undo_env.session.unwrap();
    assert!(!undone.can_undo, "all draft edits must collapse into 1 undo step");
    assert!(
        !undone
            .items
            .iter()
            .find(|it| it.index == target_item.index)
            .unwrap()
            .detailed_properties
            .iter()
            .any(|p| p.stat_id == chosen_stat.stat_id)
    );

    assert!(session.apply_intent(UiIntent::Redo).ok);
    let exported = session.to_save_bytes().expect("export cycle 23 .d2s");
    let reloaded = EditorSession::from_bytes(&exported, "cycle23.d2s").expect("reload .d2s");
    assert!(
        reloaded
            .project()
            .items
            .iter()
            .find(|it| it.index == target_item.index)
            .unwrap()
            .detailed_properties
            .iter()
            .any(|p| p.stat_id == chosen_stat.stat_id && p.value == 25)
    );
}

#[test]
fn cycle_25_stat_mode_legit_free_reset_sync_and_vitals_breakdown() {
    let bytes = fixture_bytes("tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "testdruid_cycle25.d2s").expect("load session");
    let v0 = session.project();
    assert_eq!(v0.stat_mode, EditMode::Legit);
    assert!(v0.stats.life <= v0.stats.max_life);
    assert!(v0.stats.mana <= v0.stats.max_mana);
    assert!(v0.stats.stamina <= v0.stats.max_stamina);
    assert_eq!(v0.stats.max_life, v0.stats.life_pure + v0.stats.life_bonus);

    // 1. SyncStatPointsToRules aligns unspent_stat_points to rule_cap - invested
    let sync_env = session.apply_intent(UiIntent::SyncStatPointsToRules);
    assert!(sync_env.ok);
    let synced = sync_env.session.unwrap();
    let expected_unspent = (synced.stats.stat_points_rule_cap - synced.stats.stat_points_invested).max(0);
    assert_eq!(synced.stats.unspent_stat_points, expected_unspent);

    // 2. Legit mode debits unspent_stat_points on Strength increase and rejects over-spend
    let cur_str = synced.stats.strength_base;
    let inc_env = session.apply_intent(UiIntent::SetCharacterField {
        field: CharacterField::Strength,
        value: cur_str + 5,
    });
    assert!(inc_env.ok);
    let after_inc = inc_env.session.unwrap();
    assert_eq!(after_inc.stats.strength_base, cur_str + 5);
    assert_eq!(after_inc.stats.unspent_stat_points, expected_unspent - 5);

    let over_env = session.apply_intent(UiIntent::SetCharacterField {
        field: CharacterField::Strength,
        value: cur_str + 5 + expected_unspent + 10,
    });
    assert!(!over_env.ok);

    // 3. ResetStats returns attributes to class base and refunds invested points
    let reset_env = session.apply_intent(UiIntent::ResetStats);
    assert!(reset_env.ok);
    let after_reset = reset_env.session.unwrap();
    assert_eq!(after_reset.stats.strength_base, after_reset.schema.class_base_str);
    assert_eq!(after_reset.stats.stat_points_invested, 0);

    // 4. Free mode allows direct StatPoints and arbitrary Strength within 1..=1023
    assert!(session.apply_intent(UiIntent::SelectStatMode { mode: EditMode::Free }).ok);
    let free_env = session.apply_intent(UiIntent::SetCharacterField {
        field: CharacterField::StatPoints,
        value: 321,
    });
    assert!(free_env.ok);
    assert_eq!(free_env.session.unwrap().stats.unspent_stat_points, 321);
}

#[test]
fn cycle_27_skill_tree_meta_and_prereq_guard() {
    let bytes = fixture_bytes("tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "TESTDRUID_Quest3_AnyaRescued.d2s")
        .expect("open TESTDRUID_Quest3_AnyaRescued");
    let view = session.project();
    assert_eq!(view.skills.len(), 30);
    for sk in &view.skills {
        assert!((0..3).contains(&sk.tree_index));
        assert!((1..=6).contains(&sk.row));
        assert!((1..=3).contains(&sk.col));
        assert!(!sk.desc_en.is_empty(), "missing desc_en for skill {}", sk.skill_id);
    }

    // Reset skills and ensure Legit mode blocks investing in a skill whose prereqs are 0
    assert!(session.apply_intent(UiIntent::SelectSkillMode { mode: EditMode::Legit }).ok);
    assert!(session.apply_intent(UiIntent::ResetSkills).ok);
    let after_reset = session.project();
    let gated = after_reset
        .skills
        .iter()
        .find(|sk| !sk.prereq_ids.is_empty() && sk.req_level <= after_reset.char_level)
        .expect("at least one prereq-gated skill within char_level");

    let rej_env = session.apply_intent(UiIntent::AdjustSkillRank {
        skill_id: gated.skill_id,
        delta: 1,
    });
    assert!(!rej_env.ok);
    assert_eq!(
        rej_env.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("skill_prereq_not_met")
    );

    // Free mode bypasses prereq guard
    assert!(session.apply_intent(UiIntent::SelectSkillMode { mode: EditMode::Free }).ok);
    let free_env = session.apply_intent(UiIntent::AdjustSkillRank {
        skill_id: gated.skill_id,
        delta: 1,
    });
    assert!(free_env.ok);
}

#[test]
fn waypoint_catalog_projects_localized_names_from_d2r_data() {
    let bytes = fixture_bytes(
        "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s",
    );
    let session = EditorSession::from_bytes(&bytes, "TESTDRUID_Quest3_AnyaRescued.d2s")
        .expect("open TESTDRUID_Quest3_AnyaRescued");
    let view = session.project();
    assert!(view.progression.is_expansion);
    let wps = &view.progression.waypoint_catalog;
    assert_eq!(wps.len(), 39);

    let wp0 = wps.iter().find(|w| w.bit == 0).expect("bit 0");
    assert_eq!(wp0.name, "Rogue Encampment");
    assert_eq!(wp0.name_ko, "로그 캠프");

    let wp1 = wps.iter().find(|w| w.bit == 1).expect("bit 1");
    assert_eq!(wp1.name, "Cold Plains");
    assert_eq!(wp1.name_ko, "콜드 플레인");

    let wp29 = wps.iter().find(|w| w.bit == 29).expect("bit 29");
    assert_eq!(wp29.name, "River of Flame");
    assert_eq!(wp29.name_ko, "불길의 강");

    assert!(wps.iter().all(|w| !w.name.starts_with("Act ")));

    let all_wps = d2r_core::data::waypoints::WAYPOINTS;
    assert_eq!(all_wps.len(), 39);
    for entry in all_wps {
        let en = d2r_core::localization::get_loc(entry.loc_key, "en");
        let ko = d2r_core::localization::get_loc(entry.loc_key, "ko");
        assert!(!en.is_empty(), "empty EN localization for bit {}", entry.ws_bit);
        assert!(!ko.is_empty(), "empty KO localization for bit {}", entry.ws_bit);
    }

    let wp31 = all_wps
        .iter()
        .find(|w| w.ws_bit == 31)
        .expect("ws_bit 31");
    assert_eq!(wp31.loc_key, "Rigid Highlands");
    assert_eq!(
        d2r_core::localization::get_loc(wp31.loc_key, "en"),
        "Frigid Highlands"
    );
    assert_eq!(
        d2r_core::localization::get_loc(wp31.loc_key, "ko"),
        "프리지드 하이랜드"
    );
}

#[test]
fn waypoint_mode_legit_and_free_enforce_harness_invariants() {
    let bytes = fixture_bytes(
        "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_FreshStart.d2s",
    );
    let mut session = EditorSession::from_bytes(&bytes, "TESTASSASSIN_Act1_FreshStart.d2s")
        .expect("open TESTASSASSIN_Act1_FreshStart");

    // Default mode is Legit: Nightmare non-baseline waypoint must be rejected
    assert_eq!(session.project().progression.waypoint_mode, EditMode::Legit);
    assert!(
        session
            .apply_intent(UiIntent::ToggleWaypoint {
                difficulty: DifficultyMode::Nightmare,
                bit: 1,
            })
            .rejection
            .is_some()
    );

    // Switch to Free: Nightmare non-baseline waypoint succeeds (NM Act 1 Town is active)
    assert!(
        session
            .apply_intent(UiIntent::SelectWaypointMode {
                mode: EditMode::Free,
            })
            .rejection
            .is_none()
    );
    assert!(
        session
            .apply_intent(UiIntent::ToggleWaypoint {
                difficulty: DifficultyMode::Nightmare,
                bit: 1,
            })
            .rejection
            .is_none()
    );

    // Even in Free mode, activating Act 2 field waypoint (bit 10) without Act 2 Town (bit 9) is rejected
    assert!(
        session
            .apply_intent(UiIntent::ToggleWaypoint {
                difficulty: DifficultyMode::Normal,
                bit: 10,
            })
            .rejection
            .is_some()
    );
}

#[test]
fn quest_catalog_and_semantic_subquest_states_project_from_d2r_data() {
    for entry in d2r_core::data::quests::V105_QUESTS {
        let name_en = d2r_core::localization::get_loc(entry.loc_key, "en");
        let name_ko = d2r_core::localization::get_loc(entry.loc_key, "ko");
        let desc_en = d2r_core::localization::get_loc(entry.desc_loc_key, "en");
        let desc_ko = d2r_core::localization::get_loc(entry.desc_loc_key, "ko");
        assert!(!name_en.is_empty(), "empty EN quest name for {}", entry.loc_key);
        assert!(!name_ko.is_empty(), "empty KO quest name for {}", entry.loc_key);
        assert!(!desc_en.is_empty(), "empty EN quest desc for {}", entry.desc_loc_key);
        assert!(!desc_ko.is_empty(), "empty KO quest desc for {}", entry.desc_loc_key);
    }

    let pre_akara_bytes =
        fixture_bytes("tests/fixtures/savegames/gameplay/normal/act1/TESTDRUID_Quest1_DenOfEvil_Done_PreAkara.d2s");
    let mut pre_akara = EditorSession::from_bytes(&pre_akara_bytes, "TESTDRUID_Quest1_DenOfEvil_Done_PreAkara.d2s")
        .expect("open pre-akara fixture");
    let view = pre_akara.project();
    let a1q1_cat = view
        .progression
        .quest_catalog
        .iter()
        .find(|q| q.key == "a1q1")
        .expect("a1q1 catalog");
    assert_eq!(a1q1_cat.name, "Den of Evil");
    assert_eq!(a1q1_cat.name_ko, "덴 오브 이블");
    assert!(a1q1_cat.desc_en.contains("Den"));
    assert!(!a1q1_cat.desc_ko.is_empty());

    assert_eq!(
        view.progression.normal_quest_states.len(),
        view.progression.quest_catalog.len()
    );
    let a1q1_state = view
        .progression
        .normal_quest_states
        .iter()
        .find(|s| s.key == "a1q1")
        .expect("a1q1 state");
    assert_ne!(
        a1q1_state.status,
        d2r_core::projection::QuestSemanticStatusView::QuestCompleted
    );
    assert_ne!(
        a1q1_state.status,
        d2r_core::projection::QuestSemanticStatusView::QuestUnstarted
    );
    assert_ne!(a1q1_state.raw_state, 0);

    let done_env = pre_akara.apply_intent(UiIntent::SetQuestsBatch {
        difficulty: DifficultyMode::Normal,
        keys: vec!["a1q1".to_string()],
        completed: true,
    });
    assert!(done_env.ok);
    let done_view = done_env.session.expect("updated session");
    let a1q1_done = done_view
        .progression
        .normal_quest_states
        .iter()
        .find(|s| s.key == "a1q1")
        .expect("a1q1 done state");
    assert_eq!(
        a1q1_done.status,
        d2r_core::projection::QuestSemanticStatusView::QuestCompleted
    );

    let reward_env = pre_akara.apply_intent(UiIntent::SetQuestSemanticStatus {
        difficulty: DifficultyMode::Normal,
        key: "a1q1".to_string(),
        status: d2r_core::projection::QuestSemanticStatusView::QuestRewardPending,
    });
    assert!(reward_env.ok);
    let reward_view = reward_env.session.expect("reward session");
    let a1q1_reward = reward_view
        .progression
        .normal_quest_states
        .iter()
        .find(|s| s.key == "a1q1")
        .expect("a1q1 reward state");
    assert_eq!(
        a1q1_reward.status,
        d2r_core::projection::QuestSemanticStatusView::QuestRewardPending
    );
    assert_eq!(a1q1_reward.raw_state, 0x0002);

    let saved = pre_akara.to_save_bytes().expect("export reward pending d2s");
    let reloaded = EditorSession::from_bytes(&saved, "reward-pending.d2s")
        .expect("reload exported d2s")
        .project();
    let a1q1_reloaded = reloaded
        .progression
        .normal_quest_states
        .iter()
        .find(|s| s.key == "a1q1")
        .expect("reloaded a1q1");
    assert_eq!(
        a1q1_reloaded.status,
        d2r_core::projection::QuestSemanticStatusView::QuestRewardPending
    );
    assert_eq!(a1q1_reloaded.raw_state, 0x0002);

    let deactivate_env = pre_akara.apply_intent(UiIntent::SetQuestsBatch {
        difficulty: DifficultyMode::Normal,
        keys: vec!["a1q1".to_string()],
        completed: false,
    });
    assert!(deactivate_env.ok);
    let deactivate_view = deactivate_env.session.expect("deactivated session");
    let a1q1_unstarted = deactivate_view
        .progression
        .normal_quest_states
        .iter()
        .find(|s| s.key == "a1q1")
        .expect("a1q1 unstarted state");
    assert_eq!(
        a1q1_unstarted.status,
        d2r_core::projection::QuestSemanticStatusView::QuestUnstarted
    );
    assert_eq!(a1q1_unstarted.raw_state, 0x0000);
}

fn manufacture_and_stash(
    session: &mut EditorSession,
    spec: d2r_core::projection::manufacture::ManufactureItemSpec,
) -> ItemCardView {
    let env = session.apply_intent(UiIntent::ManufactureItem {
        spec,
        target_container: ShopSpawnTarget::SpawnAuto,
    });
    assert!(
        env.ok,
        "ManufactureItem expected ok, got rejection: {:?}",
        env.rejection
    );
    let mut card = env
        .session
        .expect("session view")
        .items
        .into_iter()
        .last()
        .expect("newly manufactured card");
    if card.container == ContainerKind::TempInventory {
        let moved = session.apply_intent(UiIntent::QuickMoveItem {
            item_index: card.index,
            target_container: ContainerKind::Stash,
        });
        assert!(moved.ok, "QuickMoveItem to Stash failed: {:?}", moved.rejection);
        card = moved
            .session
            .expect("moved session")
            .items
            .into_iter()
            .find(|c| c.index == card.index)
            .expect("moved card");
    }
    card
}

fn saved_class_skill_pair() -> (i32, Vec<u8>, Vec<u8>) {
    use d2r_core::projection::manufacture::{
        ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy,
    };

    let bytes = fixture_bytes("tests/fixtures/savegames/retail/amazon_initial.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "class-property-keys.d2s").unwrap();
    let item_index = manufacture_and_stash(
        &mut session,
        ManufactureItemSpec {
            code: "amu".into(),
            kind: ManufactureKind::ManufactureMagic {
                prefix_id: None,
                suffix_id: Some(313),
            },
            roll: ManufactureRollPolicy::RollMaximum,
            item_level: Some(85),
            quantity: None,
            ethereal: false,
            sockets: None,
            staffmods: vec![],
            automagic_row_id: None,
            graphics: None,
        },
    )
    .index;
    assert!(
        session
            .apply_intent(UiIntent::AddItemProperty {
                item_index,
                stat_id: 83,
                value: 1,
                param: 0,
            })
            .ok
    );
    let one = session.to_save_bytes().unwrap();
    assert!(
        session
            .apply_intent(UiIntent::SetItemAffixSlot {
                item_index,
                slot_index: 0,
                affix_id: Some(579),
                apply_effects: true,
            })
            .ok
    );
    let two = session.to_save_bytes().unwrap();
    assert_eq!(
        saved_parameterized_rows(&two, item_index, 83),
        [(0, 1), (4, 2)]
    );
    (item_index, one, two)
}

fn saved_parameterized_rows(bytes: &[u8], item_index: i32, stat_id: u32) -> Vec<(u32, i32)> {
    use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
    use d2r_core::item::HuffmanTree;

    let stream = PlayerItemStream::read(bytes, &HuffmanTree::new()).unwrap();
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    assert!(stream.diagnostics.is_empty());
    stream.items[item_index as usize]
        .properties
        .iter()
        .filter(|property| property.stat_id == stat_id)
        .map(|property| (property.param, property.value))
        .collect()
}

#[test]
fn forge_rejects_ambiguous_id_only_class_property_edits() {
    let (item_index, one, two) = saved_class_skill_pair();
    let delta = || UiIntent::MutateItemProperty {
        item_index,
        stat_id: 83,
        delta: 2,
    };
    let mut single = EditorSession::from_bytes(&one, "single-class.d2s").unwrap();
    assert!(single.apply_intent(delta()).ok);
    assert_eq!(
        saved_parameterized_rows(&single.to_save_bytes().unwrap(), item_index, 83),
        [(0, 3)]
    );

    for draft in [false, true] {
        let mut session = EditorSession::from_bytes(&two, "two-classes.d2s").unwrap();
        if draft {
            assert!(
                session
                    .apply_intent(UiIntent::OpenItemForgeDraft { item_index })
                    .ok
            );
        }
        let before = session.project();
        for intent in [
            delta(),
            UiIntent::RemoveItemProperty {
                item_index,
                stat_id: 83,
            },
            UiIntent::SetItemPropertyParam {
                item_index,
                stat_id: 83,
                param: 1,
            },
        ] {
            let result = session.apply_intent(intent);
            assert!(!result.ok);
            assert_eq!(
                result.rejection.unwrap().raw_code,
                "ambiguous_item_property"
            );
            assert_eq!(session.to_save_bytes().unwrap(), two);
            let after = session.project();
            assert_eq!(before.can_undo, after.can_undo);
            assert_eq!(before.active_item_draft, after.active_item_draft);
        }
    }
}

#[test]
fn save_mutation_validator_rejects_ambiguous_id_only_raw_stat() {
    use d2r_core::domain::contracts::{
        ItemStatOpWireDto, ItemTarget, ItemWireDto, NumericOp, SaveMutationDto,
        SaveMutationPipeline, SaveMutationValidator,
    };
    use d2r_core::item::HuffmanTree;

    let (item_index, one, two) = saved_class_skill_pair();
    let tree = HuffmanTree::new();
    let dto = SaveMutationDto {
        items: vec![ItemWireDto {
            target: ItemTarget::by_index(item_index as usize),
            stats: vec![ItemStatOpWireDto::new(83, NumericOp::Add(2))],
            ..Default::default()
        }],
        ..Default::default()
    };
    let contract = SaveMutationValidator::validate(&dto, &one, &tree).unwrap();
    let edited = SaveMutationPipeline::execute(&one, &contract, &tree).unwrap();
    assert_eq!(saved_parameterized_rows(&edited, item_index, 83), [(0, 3)]);
    let rejection = SaveMutationValidator::validate(&dto, &two, &tree).unwrap_err();
    assert!(
        rejection
            .errors
            .values()
            .flatten()
            .any(|violation| violation.code == "ambiguous_item_property")
    );
    let reused = SaveMutationPipeline::execute(&two, &contract, &tree).unwrap_err();
    assert!(
        reused
            .errors
            .values()
            .flatten()
            .any(|violation| violation.code == "ambiguous_item_property")
    );
    assert_eq!(
        saved_parameterized_rows(&two, item_index, 83),
        [(0, 1), (4, 2)]
    );
}

#[test]
fn native_druid_pelt_requires_skill_id_and_preserves_the_other_bonus() {
    let original = fixture_bytes(
        "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest5_ArreatSummitComplete.d2s",
    );
    let item_index = 17;
    let stat_id = 107;
    assert_eq!(
        saved_parameterized_rows(&original, item_index, 107),
        [(231, 2), (245, 2)]
    );
    let mut session = EditorSession::from_bytes(&original, "druid-staffmods.d2s").unwrap();
    for request in [
        UiIntent::MutateItemProperty {
            item_index,
            stat_id,
            delta: -1,
        },
        UiIntent::RemoveItemProperty {
            item_index,
            stat_id,
        },
        UiIntent::SetItemPropertyParam {
            item_index,
            stat_id,
            param: 231,
        },
    ] {
        let result = session.apply_intent(request);
        assert!(!result.ok);
        assert_eq!(
            result.rejection.unwrap().raw_code,
            "ambiguous_item_property"
        );
        assert_eq!(session.to_save_bytes().unwrap(), original);
    }

    let edit = |bonus| UiIntent::SetItemSingleSkillBonus {
        item_index,
        skill_id: 245,
        bonus,
    };
    let result = session.apply_intent(edit(1));
    assert!(result.ok, "{:?}", result.rejection);
    let edited = session.to_save_bytes().unwrap();
    assert_eq!(
        saved_parameterized_rows(&edited, item_index, 107),
        [(231, 2), (245, 1)]
    );
    let mut reopened = EditorSession::from_bytes(&edited, "druid-staffmods.d2s").unwrap();
    assert!(reopened.apply_intent(edit(2)).ok);
    assert_eq!(reopened.to_save_bytes().unwrap(), original);
}

#[test]
fn keyed_primary_property_intents_reverse_native_edits() {
    use d2r_core::domain::item::stream::PlayerItemStream;
    use d2r_core::item::HuffmanTree;
    use d2r_core::projection::ItemPropertyEdit;

    let original = fixture_bytes(
        "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest5_ArreatSummitComplete.d2s",
    );
    let item_index = 17;
    let stat_id = 107;
    let packet = serde_json::json!({"EditItemProperty": {
        "item_index": item_index, "stat_id": stat_id, "param": 245,
        "edit": {"AdjustPropertyValue": {"delta": -1}}
    }});
    let request: UiIntent = serde_json::from_value(packet.clone()).unwrap();
    assert_eq!(serde_json::to_value(&request).unwrap(), packet);
    let mut session = EditorSession::from_bytes(&original, "druid-keyed.d2s").unwrap();
    let result = session.apply_intent(request);
    assert!(result.ok, "{:?}", result.rejection);
    let changed = session.to_save_bytes().unwrap();
    assert_eq!(
        saved_parameterized_rows(&changed, item_index, 107),
        [(231, 2), (245, 1)]
    );
    let stream = PlayerItemStream::read(&original, &HuffmanTree::new()).unwrap();
    let range = &stream.items[item_index as usize].range;
    assert_eq!(original.len(), changed.len());
    assert!(
        original
            .iter()
            .zip(&changed)
            .enumerate()
            .all(|(byte, (before, after))| {
                before == after
                    || (12..16).contains(&byte)
                    || (range.start..range.end).contains(&(byte as u64 * 8))
            })
    );

    let keyed = |param, edit| UiIntent::EditItemProperty {
        item_index,
        stat_id,
        param,
        edit,
    };
    let mut session = EditorSession::from_bytes(&changed, "druid-keyed.d2s").unwrap();
    assert!(
        session
            .apply_intent(keyed(
                245,
                ItemPropertyEdit::AdjustPropertyValue { delta: 1 }
            ))
            .ok
    );
    assert_eq!(session.to_save_bytes().unwrap(), original);

    assert!(
        session
            .apply_intent(keyed(
                245,
                ItemPropertyEdit::ChangePropertyParam { new_param: 244 }
            ))
            .ok
    );
    let rekeyed = session.to_save_bytes().unwrap();
    assert_eq!(
        saved_parameterized_rows(&rekeyed, item_index, 107),
        [(231, 2), (244, 2)]
    );
    let mut session = EditorSession::from_bytes(&rekeyed, "druid-keyed.d2s").unwrap();
    assert!(
        session
            .apply_intent(keyed(
                244,
                ItemPropertyEdit::ChangePropertyParam { new_param: 245 }
            ))
            .ok
    );
    assert_eq!(session.to_save_bytes().unwrap(), original);

    assert!(
        session
            .apply_intent(keyed(231, ItemPropertyEdit::RemoveProperty))
            .ok
    );
    let removed = session.to_save_bytes().unwrap();
    assert_eq!(
        saved_parameterized_rows(&removed, item_index, 107),
        [(245, 2)]
    );
    let mut session = EditorSession::from_bytes(&removed, "druid-keyed.d2s").unwrap();
    assert!(
        session
            .apply_intent(UiIntent::AddItemProperty {
                item_index,
                stat_id,
                param: 231,
                value: 2
            })
            .ok
    );
    assert_eq!(session.to_save_bytes().unwrap(), original);
}

#[test]
fn keyed_add_and_collision_keep_distinct_class_rows() {
    use d2r_core::projection::ItemPropertyEdit;

    let (item_index, one, _) = saved_class_skill_pair();
    let stat_id = 83;
    let mut session = EditorSession::from_bytes(&one, "class-keyed.d2s").unwrap();
    let add = |param| UiIntent::AddItemProperty {
        item_index,
        stat_id,
        param,
        value: 2,
    };
    let added = session.apply_intent(add(4));
    assert!(added.ok, "{:?}", added.rejection);
    let original = session.to_save_bytes().unwrap();
    assert_eq!(
        saved_parameterized_rows(&original, item_index, 83),
        [(0, 1), (4, 2)]
    );
    let mut session = EditorSession::from_bytes(&original, "class-keyed.d2s").unwrap();
    assert!(
        session
            .apply_intent(UiIntent::OpenItemForgeDraft { item_index })
            .ok
    );
    let before = session.project();
    let keyed = |param, edit| UiIntent::EditItemProperty {
        item_index,
        stat_id,
        param,
        edit,
    };
    for (request, code) in [
        (add(4), "stat_already_exists"),
        (
            keyed(4, ItemPropertyEdit::ChangePropertyParam { new_param: 0 }),
            "stat_already_exists",
        ),
        (
            keyed(3, ItemPropertyEdit::RemoveProperty),
            "item_property_key_unresolved",
        ),
        (add(8), "stat_param_out_of_range"),
    ] {
        let result = session.apply_intent(request);
        assert!(!result.ok);
        assert_eq!(result.rejection.unwrap().raw_code, code);
        assert_eq!(session.to_save_bytes().unwrap(), original);
        let after = session.project();
        assert_eq!(before.active_item_draft, after.active_item_draft);
        assert_eq!(before.can_undo, after.can_undo);
    }
    let result = session.apply_intent(keyed(4, ItemPropertyEdit::RemoveProperty));
    assert!(result.ok, "{:?}", result.rejection);
    assert_eq!(session.to_save_bytes().unwrap(), original);
    assert!(session.apply_intent(UiIntent::ApplyItemForgeDraft).ok);
    assert_eq!(session.to_save_bytes().unwrap(), one);
}

#[test]
fn source_free_v3_manufacturing_all_families_and_explicit_rejections() {
    use d2r_core::projection::manufacture::{
        ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy, ManufactureStaffmodView,
    };

    let bytes = fixture_bytes(
        "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s",
    );
    let mut session = EditorSession::from_bytes(&bytes, "TESTDRUID_Quest3_AnyaRescued.d2s")
        .expect("open fixture");
    let initial_view = session.project();

    for q in [
        ItemQualityKind::QualityLow,
        ItemQualityKind::QualityNormal,
        ItemQualityKind::QualitySuperior,
        ItemQualityKind::QualityMagic,
        ItemQualityKind::QualityRare,
        ItemQualityKind::QualityCrafted,
        ItemQualityKind::QualitySet,
        ItemQualityKind::QualityUnique,
        ItemQualityKind::QualityRuneword,
    ] {
        assert!(
            initial_view.shop_catalog.iter().any(|entry| entry.quality == q),
            "shop_catalog missing quality family {q:?}"
        );
    }

    // Normal nodurability weapon (Phase Blade `7cr`)
    let pb = manufacture_and_stash(
        &mut session,
        ManufactureItemSpec {
            code: "7cr".to_string(),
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
    );
    assert_eq!(pb.code, "7cr");
    assert_eq!(pb.quality, ItemQualityKind::QualityNormal);
    assert_eq!(pb.current_durability, None);
    assert_eq!(pb.max_durability, Some(0));

    // Ethereal gear & Ethereal stackable weapon
    let eth_xrs = manufacture_and_stash(
        &mut session,
        ManufactureItemSpec {
            code: "xrs".to_string(),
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
    );
    assert!(eth_xrs.is_ethereal);

    let eth_jav = manufacture_and_stash(
        &mut session,
        ManufactureItemSpec {
            code: "jav".to_string(),
            kind: ManufactureKind::ManufactureEthereal,
            roll: ManufactureRollPolicy::RollMaximum,
            item_level: Some(85),
            quantity: Some(30),
            ethereal: true,
            sockets: None,
            staffmods: Vec::new(),
            automagic_row_id: None,
            graphics: None,
        },
    );
    assert!(eth_jav.is_ethereal);
    assert_eq!(eth_jav.quantity, Some(30));

    // Superior & Low Quality
    let sup = manufacture_and_stash(
        &mut session,
        ManufactureItemSpec {
            code: "xrs".to_string(),
            kind: ManufactureKind::ManufactureSuperior { subtype: 2 },
            roll: ManufactureRollPolicy::RollMaximum,
            item_level: Some(85),
            quantity: None,
            ethereal: false,
            sockets: None,
            staffmods: Vec::new(),
            automagic_row_id: None,
            graphics: None,
        },
    );
    assert_eq!(sup.quality, ItemQualityKind::QualitySuperior);

    let low = manufacture_and_stash(
        &mut session,
        ManufactureItemSpec {
            code: "cap".to_string(),
            kind: ManufactureKind::ManufactureLowQuality { subtype: 0 },
            roll: ManufactureRollPolicy::RollMinimum,
            item_level: Some(85),
            quantity: None,
            ethereal: false,
            sockets: None,
            staffmods: Vec::new(),
            automagic_row_id: None,
            graphics: None,
        },
    );
    assert_eq!(low.quality, ItemQualityKind::QualityLow);

    // Magic & Rare
    let magic = manufacture_and_stash(
        &mut session,
        ManufactureItemSpec {
            code: "cap".to_string(),
            kind: ManufactureKind::ManufactureMagic {
                prefix_id: Some(304),
                suffix_id: None,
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
    );
    assert_eq!(magic.quality, ItemQualityKind::QualityMagic);

    let rare = manufacture_and_stash(
        &mut session,
        ManufactureItemSpec {
            code: "cap".to_string(),
            kind: ManufactureKind::ManufactureRare {
                prefix_ids: vec![144, 304],
                suffix_ids: vec![740, 402],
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
    );
    assert_eq!(rare.quality, ItemQualityKind::QualityRare);

    // Crafted
    let crafted = manufacture_and_stash(
        &mut session,
        ManufactureItemSpec {
            code: "fhl".to_string(),
            kind: ManufactureKind::ManufactureCrafted {
                recipe_id: 64,
                prefix_ids: vec![304],
                suffix_ids: vec![740],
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
    );
    assert_eq!(crafted.quality, ItemQualityKind::QualityCrafted);

    // Set, Unique, Runeword
    let set_item = manufacture_and_stash(
        &mut session,
        ManufactureItemSpec {
            code: String::new(),
            kind: ManufactureKind::ManufactureSet { set_item_id: 57 },
            roll: ManufactureRollPolicy::RollMinimum,
            item_level: Some(45),
            quantity: None,
            ethereal: false,
            sockets: None,
            staffmods: Vec::new(),
            automagic_row_id: None,
            graphics: None,
        },
    );
    assert_eq!(set_item.quality, ItemQualityKind::QualitySet);

    let uniq = manufacture_and_stash(
        &mut session,
        ManufactureItemSpec {
            code: String::new(),
            kind: ManufactureKind::ManufactureUnique { unique_id: 129 },
            roll: ManufactureRollPolicy::RollMinimum,
            item_level: Some(85),
            quantity: None,
            ethereal: false,
            sockets: None,
            staffmods: Vec::new(),
            automagic_row_id: None,
            graphics: None,
        },
    );
    assert_eq!(uniq.quality, ItemQualityKind::QualityUnique);

    let rw = manufacture_and_stash(
        &mut session,
        ManufactureItemSpec {
            code: "xrs".to_string(),
            kind: ManufactureKind::ManufactureRuneword { runeword_id: 146 },
            roll: ManufactureRollPolicy::RollMaximum,
            item_level: Some(85),
            quantity: None,
            ethereal: false,
            sockets: None,
            staffmods: Vec::new(),
            automagic_row_id: None,
            graphics: None,
        },
    );
    assert_eq!(rw.quality, ItemQualityKind::QualityRuneword);
    assert_eq!(rw.socket_count, 3);

    // Staffmod (`wnd`) + AutoMagic (`pa1`)
    let wand = manufacture_and_stash(
        &mut session,
        ManufactureItemSpec {
            code: "wnd".to_string(),
            kind: ManufactureKind::ManufactureNormal,
            roll: ManufactureRollPolicy::RollMaximum,
            item_level: Some(85),
            quantity: None,
            ethereal: false,
            sockets: None,
            staffmods: vec![ManufactureStaffmodView {
                skill_id: 66,
                bonus: 2,
            }],
            automagic_row_id: None,
            graphics: None,
        },
    );
    assert!(wand.detailed_properties.iter().any(|p| p.stat_id == 107 && p.param == 66));

    let targe = manufacture_and_stash(
        &mut session,
        ManufactureItemSpec {
            code: "pa1".to_string(),
            kind: ManufactureKind::ManufactureNormal,
            roll: ManufactureRollPolicy::RollMaximum,
            item_level: Some(85),
            quantity: None,
            ethereal: false,
            sockets: None,
            staffmods: Vec::new(),
            automagic_row_id: Some(22),
            graphics: None,
        },
    );
    assert!(!targe.detailed_properties.is_empty());

    let ordinary_javelin = |quantity| ManufactureItemSpec {
        code: "jav".to_string(),
        kind: ManufactureKind::ManufactureNormal,
        roll: ManufactureRollPolicy::RollMaximum,
        item_level: Some(85),
        quantity: Some(quantity),
        ethereal: false,
        sockets: None,
        staffmods: Vec::new(),
        automagic_row_id: None,
        graphics: None,
    };
    let javelin = manufacture_and_stash(&mut session, ordinary_javelin(5));
    assert!(!javelin.is_ethereal);
    assert_eq!(javelin.quantity, Some(5));

    // Explicit backend rejections must propagate verbatim as Err / ActionRejection.
    let over_capacity = session.apply_intent(UiIntent::ManufactureItem {
        spec: ordinary_javelin(91),
        target_container: ShopSpawnTarget::SpawnAuto,
    });
    assert!(!over_capacity.ok);
    assert_eq!(
        over_capacity.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("base_physical_rejected")
    );

    let eth_sup_reject = session.apply_intent(UiIntent::ManufactureItem {
        spec: ManufactureItemSpec {
            code: "xrs".to_string(),
            kind: ManufactureKind::ManufactureSuperior { subtype: 2 },
            roll: ManufactureRollPolicy::RollMaximum,
            item_level: Some(85),
            quantity: None,
            ethereal: true,
            sockets: None,
            staffmods: Vec::new(),
            automagic_row_id: None,
            graphics: None,
        },
        target_container: ShopSpawnTarget::SpawnAuto,
    });
    assert!(!eth_sup_reject.ok);
    assert_eq!(
        eth_sup_reject.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("ethereal_quality_unsupported")
    );

    let unmapped_rw_reject = session.apply_intent(UiIntent::ManufactureItem {
        spec: ManufactureItemSpec {
            code: "xrs".to_string(),
            kind: ManufactureKind::ManufactureRuneword { runeword_id: 9999 },
            roll: ManufactureRollPolicy::RollMaximum,
            item_level: Some(85),
            quantity: None,
            ethereal: false,
            sockets: None,
            staffmods: Vec::new(),
            automagic_row_id: None,
            graphics: None,
        },
        target_container: ShopSpawnTarget::SpawnAuto,
    });
    assert!(!unmapped_rw_reject.ok);
    assert_eq!(
        unmapped_rw_reject.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("unmapped_runeword_saved_id")
    );

    let rejected_uniq = session.apply_intent(UiIntent::ManufactureItem {
        spec: ManufactureItemSpec {
            code: "7cr".to_string(),
            kind: ManufactureKind::ManufactureUnique { unique_id: 22 },
            roll: ManufactureRollPolicy::RollMinimum,
            item_level: Some(85),
            quantity: None,
            ethereal: false,
            sockets: None,
            staffmods: Vec::new(),
            automagic_row_id: None,
            graphics: None,
        },
        target_container: ShopSpawnTarget::SpawnAuto,
    });
    assert!(!rejected_uniq.ok);
    assert_eq!(
        rejected_uniq.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("rejected_unique_template")
    );

    // Save export + reload roundtrip preserves all manufactured families
    let saved = session.to_save_bytes().expect("export manufactured V3 save");
    let reloaded = EditorSession::from_bytes(&saved, "manufactured-v3.d2s")
        .expect("reload manufactured V3 save")
        .project();
    assert!(reloaded.items.iter().any(|c| c.code == "7cr" && c.max_durability == Some(0)));
    assert!(reloaded.items.iter().any(|c| c.code == "jav" && c.is_ethereal && c.quantity == Some(30)));
    assert!(reloaded.items.iter().any(|c| c.code == "jav" && !c.is_ethereal && c.quantity == Some(5)));
    assert!(reloaded.items.iter().any(|c| c.quality == ItemQualityKind::QualityCrafted));
    assert!(reloaded.items.iter().any(|c| c.quality == ItemQualityKind::QualitySet));
    assert!(reloaded.items.iter().any(|c| c.quality == ItemQualityKind::QualityRuneword));
}

#[test]
fn v3_item_editor_symmetry_identification_sockets_ed_skills_and_charges() {
    use d2r_core::projection::manufacture::{
        ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy, ManufactureStaffmodView,
    };

    let bytes = fixture_bytes(
        "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s",
    );
    let mut session = EditorSession::from_bytes(&bytes, "TESTDRUID_Quest3_AnyaRescued.d2s")
        .expect("open fixture");
    let initial = session.project();

    // Cycle 12: equipped V3 item identification toggle must be rejected
    let equipped_gear = initial
        .items
        .iter()
        .find(|c| c.container == ContainerKind::Equipment && c.max_durability.unwrap_or(0) > 0)
        .expect("equipped non-compact gear");
    let equip_ident_reject = session.apply_intent(UiIntent::SetItemIdentified {
        item_index: equipped_gear.index,
        is_identified: false,
        lossy: false,
    });
    assert!(!equip_ident_reject.ok);
    assert_eq!(
        equip_ident_reject.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("identification_requires_stored_item")
    );

    // Stored armor: toggle unidentified (lossless) -> guard property/socket edits -> re-identify
    let armor = manufacture_and_stash(
        &mut session,
        ManufactureItemSpec {
            code: "xrs".to_string(),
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
    );
    let armor_idx = armor.index;
    let lossy_normal_reject = session.apply_intent(UiIntent::SetItemIdentified {
        item_index: armor_idx,
        is_identified: false,
        lossy: true,
    });
    assert!(!lossy_normal_reject.ok);
    assert_eq!(
        lossy_normal_reject
            .rejection
            .as_ref()
            .map(|r| r.raw_code.as_str()),
        Some("lossy_unidentified_requires_magic_or_higher")
    );
    assert!(session
        .apply_intent(UiIntent::SetItemIdentified {
            item_index: armor_idx,
            is_identified: false,
            lossy: false,
        })
        .ok);
    let add_while_unident = session.apply_intent(UiIntent::AddItemProperty {
        item_index: armor_idx,
        stat_id: 0,
        value: 10,
        param: 0,
    });
    assert!(!add_while_unident.ok);
    assert_eq!(
        add_while_unident.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("unidentified_v3_item_immutable")
    );
    let sock_while_unident = session.apply_intent(UiIntent::SetItemSockets {
        item_index: armor_idx,
        sockets: 2,
    });
    assert!(!sock_while_unident.ok);
    assert_eq!(
        sock_while_unident.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("unidentified_v3_item_immutable")
    );
    assert!(session
        .apply_intent(UiIntent::SetItemIdentified {
            item_index: armor_idx,
            is_identified: true,
            lossy: false,
        })
        .ok);

    // Lossy unidentify on Magic socketed armor strips socketed runes, keeps properties, and supports Undo
    let magic_armor = manufacture_and_stash(
        &mut session,
        ManufactureItemSpec {
            code: "xrs".to_string(),
            kind: ManufactureKind::ManufactureMagic {
                prefix_id: Some(304),
                suffix_id: None,
            },
            roll: ManufactureRollPolicy::RollMaximum,
            item_level: Some(85),
            quantity: None,
            ethereal: false,
            sockets: Some(2),
            staffmods: Vec::new(),
            automagic_row_id: None,
            graphics: None,
        },
    );
    let magic_idx = magic_armor.index;
    assert!(session
        .apply_intent(UiIntent::InsertSocketedRune {
            item_index: magic_idx,
            rune_code: "r08".to_string(),
        })
        .ok);
    let lossy_env = session.apply_intent(UiIntent::SetItemIdentified {
        item_index: magic_idx,
        is_identified: false,
        lossy: true,
    });
    assert!(lossy_env.ok, "lossy unidentify on Magic socketed armor should succeed: {:?}", lossy_env.rejection);
    let magic_after = lossy_env
        .session
        .as_ref()
        .unwrap()
        .items
        .iter()
        .find(|c| c.index == magic_idx)
        .unwrap();
    assert!(!magic_after.is_identified);
    assert!(magic_after.socketed_items.is_empty());
    let undo_env = session.apply_intent(UiIntent::Undo);
    assert!(undo_env.ok);
    let magic_undone = undo_env
        .session
        .as_ref()
        .unwrap()
        .items
        .iter()
        .find(|c| c.index == magic_idx)
        .unwrap();
    assert!(magic_undone.is_identified);
    assert_eq!(magic_undone.socketed_items.len(), 1);

    // Sockets + runes + clear + overflow rejection
    assert!(session
        .apply_intent(UiIntent::SetItemSockets {
            item_index: armor_idx,
            sockets: 3,
        })
        .ok);
    assert!(session
        .apply_intent(UiIntent::InsertSocketedRune {
            item_index: armor_idx,
            rune_code: "r08".to_string(),
        })
        .ok);
    let with_r12 = session.apply_intent(UiIntent::InsertSocketedRune {
        item_index: armor_idx,
        rune_code: "r12".to_string(),
    });
    assert!(with_r12.ok);
    assert_eq!(
        with_r12
            .session
            .as_ref()
            .unwrap()
            .items
            .iter()
            .find(|c| c.index == armor_idx)
            .unwrap()
            .socketed_items
            .len(),
        2
    );
    assert!(session
        .apply_intent(UiIntent::ClearSocketedItems {
            item_index: armor_idx,
        })
        .ok);
    assert!(session
        .apply_intent(UiIntent::InsertSocketedRune {
            item_index: armor_idx,
            rune_code: "r08".to_string(),
        })
        .ok);
    let overflow_reject = session.apply_intent(UiIntent::SetItemSockets {
        item_index: armor_idx,
        sockets: armor.max_sockets + 1,
    });
    assert!(!overflow_reject.ok);
    assert_eq!(
        overflow_reject.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("sockets_out_of_range")
    );

    // Enhanced Damage 17 + 18 pair sync across Add/Mutate/Remove on weapon `7cr`
    let pb = manufacture_and_stash(
        &mut session,
        ManufactureItemSpec {
            code: "7cr".to_string(),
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
    );
    let after_ed_add = session.apply_intent(UiIntent::AddItemProperty {
        item_index: pb.index,
        stat_id: 17,
        value: 100,
        param: 0,
    });
    assert!(after_ed_add.ok);
    let pb_added = after_ed_add
        .session
        .as_ref()
        .unwrap()
        .items
        .iter()
        .find(|c| c.index == pb.index)
        .unwrap();
    assert!(pb_added.detailed_properties.iter().any(|p| p.stat_id == 17 && p.value == 100));
    assert!(pb_added.detailed_properties.iter().any(|p| p.stat_id == 18 && p.value == 100));

    let after_ed_mut = session.apply_intent(UiIntent::MutateItemProperty {
        item_index: pb.index,
        stat_id: 17,
        delta: 25,
    });
    assert!(after_ed_mut.ok);
    let pb_mut = after_ed_mut
        .session
        .as_ref()
        .unwrap()
        .items
        .iter()
        .find(|c| c.index == pb.index)
        .unwrap();
    assert!(pb_mut.detailed_properties.iter().any(|p| p.stat_id == 17 && p.value == 125));
    assert!(pb_mut.detailed_properties.iter().any(|p| p.stat_id == 18 && p.value == 125));

    let after_ed_rem = session.apply_intent(UiIntent::RemoveItemProperty {
        item_index: pb.index,
        stat_id: 18,
    });
    assert!(after_ed_rem.ok);
    let pb_rem = after_ed_rem
        .session
        .as_ref()
        .unwrap()
        .items
        .iter()
        .find(|c| c.index == pb.index)
        .unwrap();
    assert!(!pb_rem.detailed_properties.iter().any(|p| p.stat_id == 17 || p.stat_id == 18));

    // Re-add ED 17+18 at 150 so export verifies it survives roundtrip cleanly too
    assert!(session
        .apply_intent(UiIntent::AddItemProperty {
            item_index: pb.index,
            stat_id: 17,
            value: 150,
            param: 0,
        })
        .ok);

    // Single-skill bonus edit on staffmod `wnd`
    let wand = manufacture_and_stash(
        &mut session,
        ManufactureItemSpec {
            code: "wnd".to_string(),
            kind: ManufactureKind::ManufactureNormal,
            roll: ManufactureRollPolicy::RollMaximum,
            item_level: Some(85),
            quantity: None,
            ethereal: false,
            sockets: None,
            staffmods: vec![ManufactureStaffmodView {
                skill_id: 66,
                bonus: 2,
            }],
            automagic_row_id: None,
            graphics: None,
        },
    );
    assert!(session
        .apply_intent(UiIntent::SetItemSingleSkillBonus {
            item_index: wand.index,
            skill_id: 66,
            bonus: 3,
        })
        .ok);

    // Skill charges edit on Nord's Tenderizer (#384)
    let nords = manufacture_and_stash(
        &mut session,
        ManufactureItemSpec {
            code: String::new(),
            kind: ManufactureKind::ManufactureUnique { unique_id: 384 },
            roll: ManufactureRollPolicy::RollMaximum,
            item_level: Some(85),
            quantity: None,
            ethereal: false,
            sockets: None,
            staffmods: Vec::new(),
            automagic_row_id: None,
            graphics: None,
        },
    );
    let charge_prop = nords
        .detailed_properties
        .iter()
        .find(|p| p.stat_id == 204)
        .expect("Nord's Tenderizer charge prop 204");
    let skill_id = charge_prop.charge_skill_id.expect("charge_skill_id");
    let level = charge_prop.charge_level.expect("charge_level");
    let max_charges = charge_prop.charge_max.expect("charge_max");
    let updated_current = (max_charges - 4).max(0);
    assert!(session
        .apply_intent(UiIntent::SetItemSkillCharges {
            item_index: nords.index,
            skill_id,
            level,
            current: updated_current,
        })
        .ok);

    // Prefix / Suffix affix slot edit on Magic `cap` (add suffix #740, clear prefix, reject ineligible)
    let magic_cap = manufacture_and_stash(
        &mut session,
        ManufactureItemSpec {
            code: "cap".to_string(),
            kind: ManufactureKind::ManufactureMagic {
                prefix_id: Some(304),
                suffix_id: None,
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
    );
    assert_eq!(magic_cap.affix_slots.len(), 2);
    assert_eq!(magic_cap.affix_slots[0].affix_id, Some(304));
    let add_suffix = session.apply_intent(UiIntent::SetItemAffixSlot {
        item_index: magic_cap.index,
        slot_index: 1,
        affix_id: Some(740),
        apply_effects: true,
    });
    assert!(add_suffix.ok, "SetItemAffixSlot failed: {:?}", add_suffix.rejection);
    let cap_after = add_suffix
        .session
        .as_ref()
        .unwrap()
        .items
        .iter()
        .find(|c| c.index == magic_cap.index)
        .unwrap();
    assert_eq!(cap_after.affix_slots[1].affix_id, Some(740));
    let initial_stat = magic_cap
        .detailed_properties
        .first()
        .cloned()
        .expect("initial prefix stat on magic_cap");
    let target_stat_id = initial_stat.stat_id;
    let full_catalog = session.project().affix_catalog;
    let alt_prefix = full_catalog
        .iter()
        .find(|e| {
            e.is_prefix
                && e.id != 304
                && e.stat_ids.len() == 1
                && e.stat_ids[0] != target_stat_id
                && !cap_after.detailed_properties.iter().any(|p| p.stat_id == e.stat_ids[0])
                && (e.include_types.is_empty()
                    || e.include_types.iter().any(|t| cap_after.item_types.contains(t)))
                && !e.exclude_types.iter().any(|t| cap_after.item_types.contains(t))
        })
        .cloned()
        .expect("alternate eligible prefix in catalog");
    let alt_stat_id = alt_prefix.stat_ids[0];
    let replace_prefix = session.apply_intent(UiIntent::SetItemAffixSlot {
        item_index: magic_cap.index,
        slot_index: 0,
        affix_id: Some(alt_prefix.id),
        apply_effects: true,
    });
    assert!(replace_prefix.ok, "Replace prefix failed: {:?}", replace_prefix.rejection);
    let updated_props = &replace_prefix
        .session
        .as_ref()
        .unwrap()
        .items
        .iter()
        .find(|c| c.index == magic_cap.index)
        .unwrap()
        .detailed_properties;
    assert!(
        !updated_props.iter().any(|p| p.stat_id == target_stat_id),
        "replacing prefix #304 with #{} must remove old stat #{target_stat_id}",
        alt_prefix.id
    );
    assert!(
        updated_props.iter().any(|p| p.stat_id == alt_stat_id),
        "replacing prefix #304 with #{} must add new stat #{alt_stat_id}",
        alt_prefix.id
    );

    // Reload roundtrip check
    let saved = session.to_save_bytes().expect("export V3 item edits save");
    let reloaded = EditorSession::from_bytes(&saved, "v3-item-editor-symmetry.d2s")
        .expect("reload edited V3 save")
        .project();
    let armor_reloaded = reloaded
        .items
        .iter()
        .find(|c| c.code == "xrs" && c.quality == ItemQualityKind::QualityNormal && c.socket_count == 3)
        .expect("reloaded socketed xrs");
    assert_eq!(armor_reloaded.socket_count, 3);
    assert_eq!(armor_reloaded.socketed_items.len(), 1);
    let pb_reloaded = reloaded
        .items
        .iter()
        .find(|c| {
            c.code == "7cr"
                && c.detailed_properties.iter().any(|p| p.stat_id == 17 && p.value == 150)
                && c.detailed_properties.iter().any(|p| p.stat_id == 18 && p.value == 150)
        })
        .expect("reloaded 7cr with ED pair");
    assert!(pb_reloaded.detailed_properties.iter().any(|p| p.stat_id == 17 && p.value == 150));
    assert!(pb_reloaded.detailed_properties.iter().any(|p| p.stat_id == 18 && p.value == 150));
    let wand_reloaded = reloaded
        .items
        .iter()
        .find(|c| {
            c.code == "wnd"
                && c.detailed_properties
                    .iter()
                    .any(|p| p.stat_id == 107 && p.param == 66 && p.value == 3)
        })
        .expect("reloaded wnd staffmod");
    assert_eq!(wand_reloaded.code, "wnd");
    let nords_reloaded = reloaded
        .items
        .iter()
        .find(|c| c.code == "7cl" && c.quality == ItemQualityKind::QualityUnique)
        .expect("reloaded Nord's Tenderizer");
    let charge_reloaded = nords_reloaded
        .detailed_properties
        .iter()
        .find(|p| p.stat_id == 204)
        .unwrap();
    assert_eq!(charge_reloaded.charge_current, Some(updated_current));
    let cap_reloaded = reloaded
        .items
        .iter()
        .find(|c| c.code == "cap" && c.quality == ItemQualityKind::QualityMagic)
        .expect("reloaded magic cap");
    assert_eq!(cap_reloaded.affix_slots[0].affix_id, Some(alt_prefix.id));
    assert_eq!(cap_reloaded.affix_slots[1].affix_id, Some(740));
}

#[test]
fn save_wide_alignment_waypoints_warlock_merc_and_manufactured_items_roundtrip() {
    use d2r_core::projection::manufacture::{ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy};

    // 1. Nightmare waypoints + character attribute + manufactured item
    let nm_bytes = fixture_bytes(
        "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Start_NightmareEntered.d2s",
    );
    let mut nm_session = EditorSession::from_bytes(&nm_bytes, "NightmareEntered.d2s")
        .expect("open NightmareEntered");
    let nm_initial_str = nm_session.project().stats.strength_base;

    assert!(nm_session
        .apply_intent(UiIntent::SetWaypointsBatch {
            difficulty: DifficultyMode::Nightmare,
            bits: vec![0, 1, 2],
            active: true,
        })
        .ok);
    assert!(nm_session
        .apply_intent(UiIntent::SelectStatMode {
            mode: EditMode::Free,
        })
        .ok);
    assert!(nm_session
        .apply_intent(UiIntent::SetCharacterField {
            field: CharacterField::Strength,
            value: nm_initial_str + 5,
        })
        .ok);
    let pb = manufacture_and_stash(
        &mut nm_session,
        ManufactureItemSpec {
            code: "7cr".to_string(),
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
    );

    let nm_saved = nm_session.to_save_bytes().expect("export Nightmare save");
    let nm_reparse_save = d2r_core::save::Save::from_bytes(&nm_saved).expect("Save::from_bytes Nightmare");
    assert_eq!(nm_reparse_save.header.version, 105);
    assert!(d2r_core::save::map_core_sections(&nm_saved).is_ok());
    let nm_reloaded = EditorSession::from_bytes(&nm_saved, "NightmareEntered-reloaded.d2s")
        .expect("reload Nightmare session")
        .project();
    assert_eq!(nm_reloaded.stats.strength_base, nm_initial_str + 5);
    assert!(nm_reloaded.progression.nightmare_waypoints_active.contains(&1));
    assert!(nm_reloaded.items.iter().any(|c| c.code == pb.code && c.max_durability == Some(0)));

    // 2. Non-empty mercenary preservation + item manufacturing
    let merc_bytes = fixture_bytes(
        "tests/fixtures/savegames/gameplay/normal/act3/TESTASSASSIN_Act3_ColdMercLvl21.d2s",
    );
    let mut merc_session = EditorSession::from_bytes(&merc_bytes, "ColdMercLvl21.d2s")
        .expect("open ColdMercLvl21");
    let orig_merc_count = merc_session.project().merc_items.len();
    assert!(orig_merc_count > 0, "ColdMercLvl21 fixture must have equipped merc items");
    let _ = manufacture_and_stash(
        &mut merc_session,
        ManufactureItemSpec {
            code: "xrs".to_string(),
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
    );
    let merc_saved = merc_session.to_save_bytes().expect("export ColdMerc save");
    let merc_reloaded = EditorSession::from_bytes(&merc_saved, "ColdMercLvl21-reloaded.d2s")
        .expect("reload ColdMerc")
        .project();
    assert!(merc_reloaded.merc.hired);
    assert_eq!(merc_reloaded.merc_items.len(), orig_merc_count);

    // 3. Warlock Class 7 backend contract preserved
    assert_eq!(d2r_core::domain::contracts::class_base_skill_id(7), Some(373));
}

#[test]
fn forge_modal_draft_step_undo_redo_isolated_from_session_history() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/savegames/gameplay/normal/act3/TESTASSASSIN_Act3_ColdMercLvl21.d2s");
    let bytes = std::fs::read(&fixture).expect("read fixture");
    let mut session = EditorSession::from_bytes(&bytes, "TESTASSASSIN_Act3_ColdMercLvl21.d2s")
        .expect("load session");
    let initial = session.project();
    let target_item = initial
        .items
        .iter()
        .find(|it| !it.detailed_properties.is_empty())
        .expect("non-compact item");
    let chosen_stat = initial
        .stat_catalog
        .iter()
        .find(|s| {
            s.param_bits == 0
                && !target_item
                    .detailed_properties
                    .iter()
                    .any(|p| p.stat_id == s.stat_id)
                && s.max_value >= 25
        })
        .expect("unused stat");

    let open_env = session.apply_intent(UiIntent::OpenItemForgeDraft {
        item_index: target_item.index,
    });
    assert!(open_env.ok);
    let open_draft = open_env.session.unwrap().active_item_draft.unwrap();
    assert!(!open_draft.can_undo);
    assert!(!open_draft.can_redo);

    // Step 1: Add property (value 20)
    let step1 = session.apply_intent(UiIntent::AddItemProperty {
        item_index: target_item.index,
        stat_id: chosen_stat.stat_id,
        value: 20,
        param: 0,
    });
    assert!(step1.ok);
    let s1 = step1.session.unwrap();
    assert!(!s1.can_undo, "session undo stack must remain empty during draft");
    let d1 = s1.active_item_draft.unwrap();
    assert!(d1.dirty);
    assert!(d1.can_undo);
    assert!(!d1.can_redo);

    // Step 2: Mutate property (+5 -> 25)
    let step2 = session.apply_intent(UiIntent::MutateItemProperty {
        item_index: target_item.index,
        stat_id: chosen_stat.stat_id,
        delta: 5,
    });
    assert!(step2.ok);
    let s2 = step2.session.unwrap();
    let d2 = s2.active_item_draft.unwrap();
    assert!(d2.card.detailed_properties.iter().any(|p| p.stat_id == chosen_stat.stat_id && p.value == 25));

    // Draft Undo 1 -> reverts to step 1 (value 20), session.can_undo still false
    let undo1 = session.apply_intent(UiIntent::Undo);
    assert!(undo1.ok);
    let su1 = undo1.session.unwrap();
    assert!(!su1.can_undo);
    let du1 = su1.active_item_draft.unwrap();
    assert!(du1.dirty);
    assert!(du1.can_undo);
    assert!(du1.can_redo);
    assert!(du1.card.detailed_properties.iter().any(|p| p.stat_id == chosen_stat.stat_id && p.value == 20));

    // Draft Redo -> restores step 2 (value 25)
    let redo1 = session.apply_intent(UiIntent::Redo);
    assert!(redo1.ok);
    let sr1 = redo1.session.unwrap();
    let dr1 = sr1.active_item_draft.unwrap();
    assert!(dr1.can_undo);
    assert!(!dr1.can_redo);
    assert!(dr1.card.detailed_properties.iter().any(|p| p.stat_id == chosen_stat.stat_id && p.value == 25));

    // Draft Undo x2 -> restores initial clean draft state (dirty == false, can_undo == false)
    let undo_a = session.apply_intent(UiIntent::Undo);
    assert!(undo_a.ok);
    let undo_b = session.apply_intent(UiIntent::Undo);
    assert!(undo_b.ok);
    let sub = undo_b.session.unwrap();
    let dub = sub.active_item_draft.unwrap();
    assert!(!dub.dirty);
    assert!(!dub.can_undo);
    assert!(dub.can_redo);
    assert!(!dub.card.detailed_properties.iter().any(|p| p.stat_id == chosen_stat.stat_id));

    // Third Draft Undo must be rejected with nothing_to_undo
    let undo_empty = session.apply_intent(UiIntent::Undo);
    assert!(!undo_empty.ok);
    assert_eq!(
        undo_empty.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("nothing_to_undo")
    );
}

#[test]
fn forge_affix_origin_missing_warning_and_attach_symmetry() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/savegames/gameplay/normal/act3/TESTASSASSIN_Act3_ColdMercLvl21.d2s");
    let bytes = std::fs::read(&fixture).expect("read fixture");
    let mut session = EditorSession::from_bytes(&bytes, "TESTASSASSIN_Act3_ColdMercLvl21.d2s")
        .expect("load session");
    let initial = session.project();
    let magic_item = initial
        .items
        .iter()
        .find(|it| it.quality == ItemQualityKind::QualityMagic && !it.affix_slots.is_empty())
        .or_else(|| {
            initial
                .items
                .iter()
                .find(|it| !it.affix_slots.is_empty())
        })
        .expect("item with affix_slots");
    let item_index = magic_item.index;
    let first_slot = magic_item.affix_slots[0].clone();
    let candidate_affix = initial
        .affix_catalog
        .iter()
        .find(|a| {
            a.is_prefix == first_slot.is_prefix
                && !a.stat_ids.is_empty()
                && (magic_item.quality == ItemQualityKind::QualityMagic || a.rare)
                && (a.include_types.is_empty()
                    || a.include_types.iter().any(|t| magic_item.item_types.contains(t)))
                && !a.exclude_types.iter().any(|t| magic_item.item_types.contains(t))
                && !a
                    .stat_ids
                    .iter()
                    .any(|sid| magic_item.detailed_properties.iter().any(|p| p.stat_id == *sid))
        })
        .expect("eligible non-overlapping affix");

    // 1. Attach affix ID only (apply_effects = false) -> missing_options must be true
    let id_only = session.apply_intent(UiIntent::SetItemAffixSlot {
        item_index,
        slot_index: first_slot.slot_index,
        affix_id: Some(candidate_affix.id),
        apply_effects: false,
    });
    assert!(id_only.ok);
    let s_id_only = id_only.session.unwrap();
    let card_id_only = s_id_only
        .items
        .iter()
        .find(|it| it.index == item_index)
        .unwrap();
    let slot_id_only = card_id_only
        .affix_slots
        .iter()
        .find(|s| s.slot_index == first_slot.slot_index)
        .unwrap();
    assert!(
        slot_id_only.missing_options,
        "affix attached without stats must report missing_options = true"
    );

    // 2. Fill options (apply_effects = true) -> missing_options becomes false and affix_source is populated
    let filled = session.apply_intent(UiIntent::SetItemAffixSlot {
        item_index,
        slot_index: first_slot.slot_index,
        affix_id: Some(candidate_affix.id),
        apply_effects: true,
    });
    assert!(filled.ok);
    let s_filled = filled.session.unwrap();
    let card_filled = s_filled
        .items
        .iter()
        .find(|it| it.index == item_index)
        .unwrap();
    let slot_filled = card_filled
        .affix_slots
        .iter()
        .find(|s| s.slot_index == first_slot.slot_index)
        .unwrap();
    assert!(!slot_filled.missing_options);
    assert!(
        card_filled
            .detailed_properties
            .iter()
            .any(|p| candidate_affix.stat_ids.contains(&p.stat_id) && p.affix_source.is_some()),
        "stat granted by attached affix must report affix_source = Some(...)"
    );
}

#[test]
fn forge_rare_name_catalog_and_mutation_symmetry() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/savegames/gameplay/normal/act3/TESTASSASSIN_Act3_ColdMercLvl21.d2s");
    let bytes = std::fs::read(&fixture).expect("read fixture");
    let mut session = EditorSession::from_bytes(&bytes, "TESTASSASSIN_Act3_ColdMercLvl21.d2s")
        .expect("load session");
    let initial = session.project();
    assert!(!initial.rare_name_catalog.is_empty());
    let first_prefix = initial
        .rare_name_catalog
        .iter()
        .find(|e| e.is_prefix)
        .expect("rare prefix entry");
    let first_suffix = initial
        .rare_name_catalog
        .iter()
        .find(|e| !e.is_prefix)
        .expect("rare suffix entry");

    // Manufacture a Rare item so rare_name_1 / rare_name_2 can be mutated cleanly
    use d2r_core::projection::manufacture::{
        ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy,
    };
    let mfg = session.apply_intent(UiIntent::ManufactureItem {
        spec: ManufactureItemSpec {
            code: "cap".to_string(),
            kind: ManufactureKind::ManufactureRare {
                prefix_ids: vec![144, 304],
                suffix_ids: vec![740, 402],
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
        target_container: ShopSpawnTarget::SpawnAuto,
    });
    assert!(mfg.ok);
    let rare_card = mfg.session.unwrap().items.last().unwrap().clone();
    assert_eq!(rare_card.quality, ItemQualityKind::QualityRare);
    assert!(rare_card.rare_name_1.is_some());
    assert!(rare_card.rare_name_2.is_some());

    let alt_prefix = initial
        .rare_name_catalog
        .iter()
        .find(|e| e.is_prefix && Some(e.id) != rare_card.rare_name_1)
        .unwrap_or(first_prefix);
    let alt_suffix = initial
        .rare_name_catalog
        .iter()
        .find(|e| !e.is_prefix && Some(e.id) != rare_card.rare_name_2)
        .unwrap_or(first_suffix);

    let set_name = session.apply_intent(UiIntent::SetItemRareName {
        item_index: rare_card.index,
        rare_name_1: alt_prefix.id,
        rare_name_2: alt_suffix.id,
    });
    assert!(set_name.ok);
    let updated_card = set_name
        .session
        .unwrap()
        .items
        .into_iter()
        .find(|c| c.index == rare_card.index)
        .unwrap();
    assert_eq!(updated_card.rare_name_1, Some(alt_prefix.id));
    assert_eq!(updated_card.rare_name_2, Some(alt_suffix.id));
    assert!(updated_card.name_en.contains(&alt_prefix.name_en));
    assert!(updated_card.name_en.contains(&alt_suffix.name_en));

    // Invalid ID must be rejected cleanly
    let bad_name = session.apply_intent(UiIntent::SetItemRareName {
        item_index: rare_card.index,
        rare_name_1: 1,
        rare_name_2: alt_suffix.id,
    });
    assert!(!bad_name.ok);
}

#[test]
fn forge_affix_range_strict_and_free_override_symmetry() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/savegames/gameplay/normal/act3/TESTASSASSIN_Act3_ColdMercLvl21.d2s");
    let bytes = std::fs::read(&fixture).expect("read fixture");
    let mut session = EditorSession::from_bytes(&bytes, "TESTASSASSIN_Act3_ColdMercLvl21.d2s")
        .expect("load session");

    // Manufacture a Magic cap with Prefix #304 (Sturdy, ac% 20..30)
    use d2r_core::projection::manufacture::{
        ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy,
    };
    let mfg = session.apply_intent(UiIntent::ManufactureItem {
        spec: ManufactureItemSpec {
            code: "cap".to_string(),
            kind: ManufactureKind::ManufactureMagic {
                prefix_id: Some(304),
                suffix_id: None,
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
        target_container: ShopSpawnTarget::SpawnAuto,
    });
    assert!(mfg.ok);
    let magic_card = mfg.session.unwrap().items.last().unwrap().clone();
    let ac_prop = magic_card
        .detailed_properties
        .iter()
        .find(|p| p.affix_source.is_some() && p.affix_min_value.is_some() && p.affix_max_value.is_some())
        .expect("affix-backed property with bounds")
        .clone();
    let a_max = ac_prop.affix_max_value.unwrap();
    assert!(ac_prop.affix_range_strict);

    // 1. Strict mode rejects exceeding affix max
    let over_strict = session.apply_intent(UiIntent::MutateItemProperty {
        item_index: magic_card.index,
        stat_id: ac_prop.stat_id,
        delta: (a_max - ac_prop.value) + 10,
    });
    assert!(!over_strict.ok);
    assert_eq!(
        over_strict.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("affix_stat_value_out_of_range")
    );

    // 2. Switching this option to Free Range allows exceeding affix max (within bit-width bounds)
    let toggle = session.apply_intent(UiIntent::SetAffixRangeStrict {
        item_index: magic_card.index,
        stat_id: ac_prop.stat_id,
        param: ac_prop.param,
        strict: false,
    });
    assert!(toggle.ok);
    let toggled_card = toggle
        .session
        .unwrap()
        .items
        .into_iter()
        .find(|c| c.index == magic_card.index)
        .unwrap();
    let toggled_prop = toggled_card
        .detailed_properties
        .iter()
        .find(|p| p.stat_id == ac_prop.stat_id)
        .unwrap();
    assert!(!toggled_prop.affix_range_strict);

    let over_free = session.apply_intent(UiIntent::MutateItemProperty {
        item_index: magic_card.index,
        stat_id: ac_prop.stat_id,
        delta: (a_max - ac_prop.value) + 10,
    });
    assert!(over_free.ok);
}

#[test]
fn compact_items_project_immutable_policy_and_reject_mutations() {
    let fixture_bytes = std::fs::read("tests/fixtures/savegames/original/amazon_10_scrolls.d2s")
        .expect("read amazon_10_scrolls.d2s fixture");
    let mut session = EditorSession::from_bytes(&fixture_bytes, "amazon_10_scrolls.d2s")
        .expect("parse amazon_10_scrolls.d2s");
    let view = session.project();
    let compact_card = view
        .items
        .iter()
        .find(|c| c.edit_policy == d2r_core::projection::ItemEditPolicy::ImmutableCompact)
        .expect("amazon_10_scrolls.d2s should contain at least one compact item");

    let base_rej = session.apply_intent(UiIntent::MutateItemBase {
        item_index: compact_card.index,
        defense: None,
        current_durability: None,
        max_durability: None,
        quantity: None,
        is_ethereal: Some(true),
    });
    assert!(!base_rej.ok);
    assert_eq!(
        base_rej.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("compact_item_immutable")
    );

    let prop_rej = session.apply_intent(UiIntent::AddItemProperty {
        item_index: compact_card.index,
        stat_id: 0,
        value: 5,
        param: 0,
    });
    assert!(!prop_rej.ok);
    assert_eq!(
        prop_rej.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("compact_item_immutable")
    );

    let sock_rej = session.apply_intent(UiIntent::SetItemSockets {
        item_index: compact_card.index,
        sockets: 2,
    });
    assert!(!sock_rej.ok);
    assert_eq!(
        sock_rej.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("compact_item_immutable")
    );
}

#[test]
fn shop_reroll_generates_level_bounded_offers_without_runewords_and_buys_into_inventory() {
    let bytes = std::fs::read("tests/fixtures/savegames/original/amazon_10_scrolls.d2s")
        .expect("read amazon_10_scrolls.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "amazon_10_scrolls.d2s")
        .expect("parse amazon_10_scrolls.d2s");

    let reroll_env = session.apply_intent(UiIntent::RerollShop {
        ilvl_min: 15,
        ilvl_max: 25,
        quality: None,
    });
    assert!(reroll_env.ok);
    let view = reroll_env.session.expect("session after RerollShop");
    assert_eq!(view.shop_ilvl_min, 15);
    assert_eq!(view.shop_ilvl_max, 25);
    assert!(!view.shop_rolled_items.is_empty());
    assert!(
        view.shop_rolled_items
            .iter()
            .all(|o| o.item_level >= 15 && o.item_level <= 25 && o.quality != ItemQualityKind::QualityRuneword),
        "All rolled shop offers must respect 15..=25 iLvl bounds and exclude Runewords"
    );

    let rare_offer = view
        .shop_rolled_items
        .iter()
        .find(|o| o.quality == ItemQualityKind::QualityRare)
        .expect("reroll should produce Rare offers");
    assert!(!rare_offer.properties.is_empty());

    let legacy_seven = ["cap", "xrs", "xtp", "uap", "ci3", "ktr", "7cr"];
    assert!(
        view.shop_rolled_items
            .iter()
            .filter(|o| matches!(o.quality, ItemQualityKind::QualityMagic | ItemQualityKind::QualityRare))
            .any(|o| !legacy_seven.contains(&o.code.trim())),
        "Shop reroll should draw diverse bases from d2r-data BASE_ITEM_SPECS beyond the 7 legacy entries"
    );

    let before_count = view.items.len();
    let buy_env = session.apply_intent(UiIntent::BuyRolledShopItem {
        offer_id: rare_offer.offer_id.clone(),
        target_container: ShopSpawnTarget::SpawnAuto,
    });
    assert!(buy_env.ok, "BuyRolledShopItem should succeed: {:?}", buy_env.rejection);
    let after_view = buy_env.session.unwrap();
    assert_eq!(after_view.items.len(), before_count + 1);
}

#[test]
fn item_quality_conversion_supports_superior_rare_magic_and_crafted() {
    let bytes = std::fs::read("tests/fixtures/savegames/original/amazon_10_scrolls.d2s")
        .expect("read amazon_10_scrolls.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "amazon_10_scrolls.d2s")
        .expect("parse amazon_10_scrolls.d2s");

    // Spawn a Normal Heavy Gloves (`vgl`) into Temp Inventory — eligible for Low/Normal/Superior/Magic/Rare/Crafted.
    let spawn_env = session.apply_intent(UiIntent::ManufactureItem {
        spec: d2r_core::projection::manufacture::ManufactureItemSpec {
            code: "vgl".to_string(),
            kind: d2r_core::projection::manufacture::ManufactureKind::ManufactureNormal,
            roll: d2r_core::projection::manufacture::ManufactureRollPolicy::RollMinimum,
            item_level: Some(85),
            quantity: None,
            ethereal: false,
            sockets: None,
            staffmods: Vec::new(),
            automagic_row_id: None,
            graphics: None,
        },
        target_container: ShopSpawnTarget::SpawnTempInventory,
    });
    assert!(spawn_env.ok, "ManufactureItem vgl failed: {:?}", spawn_env.rejection);
    let view = spawn_env.session.unwrap();
    let vgl_card = view
        .items
        .iter()
        .rfind(|c| c.code.trim() == "vgl")
        .expect("spawned vgl item present");
    assert_eq!(vgl_card.quality, ItemQualityKind::QualityNormal);
    assert!(vgl_card.allowed_quality_targets.contains(&ItemQualityKind::QualitySuperior));
    assert!(vgl_card.allowed_quality_targets.contains(&ItemQualityKind::QualityMagic));
    assert!(vgl_card.allowed_quality_targets.contains(&ItemQualityKind::QualityRare));
    assert!(vgl_card.allowed_quality_targets.contains(&ItemQualityKind::QualityCrafted));

    // Convert White -> Superior
    let sup_env = session.apply_intent(UiIntent::SetItemQuality {
        item_index: vgl_card.index,
        quality: ItemQualityKind::QualitySuperior,
        allow_free_quality: false,
    });
    assert!(sup_env.ok, "White -> Superior failed: {:?}", sup_env.rejection);
    let sup_card = sup_env
        .session
        .unwrap()
        .items
        .into_iter()
        .find(|c| c.index == vgl_card.index)
        .unwrap();
    assert_eq!(sup_card.quality, ItemQualityKind::QualitySuperior);

    // Convert Superior -> Rare (exposes 6 affix slots + rare names)
    let rare_env = session.apply_intent(UiIntent::SetItemQuality {
        item_index: vgl_card.index,
        quality: ItemQualityKind::QualityRare,
        allow_free_quality: false,
    });
    assert!(rare_env.ok, "Superior -> Rare failed: {:?}", rare_env.rejection);
    let rare_card = rare_env
        .session
        .unwrap()
        .items
        .into_iter()
        .find(|c| c.index == vgl_card.index)
        .unwrap();
    assert_eq!(rare_card.quality, ItemQualityKind::QualityRare);
    assert!(rare_card.allowed_quality_targets.contains(&ItemQualityKind::QualityMagic));
    assert!(!rare_card.allowed_quality_targets.contains(&ItemQualityKind::QualitySet));
    assert_eq!(rare_card.affix_slots.len(), 6);
    assert!(rare_card.rare_name_1.is_some());
    assert!(rare_card.rare_name_2.is_some());

    // A target absent from the projection must also be rejected by the writer.
    let rej_env = session.apply_intent(UiIntent::SetItemQuality {
        item_index: vgl_card.index,
        quality: ItemQualityKind::QualitySet,
        allow_free_quality: false,
    });
    assert!(!rej_env.ok);
    assert_eq!(
        rej_env.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("quality_conversion_unsupported")
    );

    let magic_env = session.apply_intent(UiIntent::SetItemQuality {
        item_index: vgl_card.index,
        quality: ItemQualityKind::QualityMagic,
        allow_free_quality: false,
    });
    assert!(magic_env.ok, "Rare -> Magic failed: {:?}", magic_env.rejection);
    let magic_view = magic_env.session.unwrap();
    let magic_card = magic_view.items.iter().find(|card| card.index == vgl_card.index).unwrap();
    assert_eq!(magic_card.quality, ItemQualityKind::QualityMagic);

    // Restore the Superior state before checking the Crafted conversion.
    for _ in 0..2 {
        assert!(session.apply_intent(UiIntent::Undo).ok);
    }
    let craft_env = session.apply_intent(UiIntent::SetItemQuality {
        item_index: vgl_card.index,
        quality: ItemQualityKind::QualityCrafted,
        allow_free_quality: false,
    });
    assert!(craft_env.ok, "Superior -> Crafted failed: {:?}", craft_env.rejection);
    let craft_card = craft_env
        .session
        .unwrap()
        .items
        .into_iter()
        .find(|c| c.index == vgl_card.index)
        .unwrap();
    assert_eq!(craft_card.quality, ItemQualityKind::QualityCrafted);
    assert_eq!(craft_card.affix_slots.len(), 6);
}

#[test]
fn temp_inventory_forge_draft_save_preserves_temp_inventory_container() {
    let bytes = std::fs::read("tests/fixtures/savegames/original/amazon_10_scrolls.d2s")
        .expect("read amazon_10_scrolls.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "amazon_10_scrolls.d2s")
        .expect("parse amazon_10_scrolls.d2s");

    let spawn_env = session.apply_intent(UiIntent::SpawnShopItem {
        catalog_id: "base:cap".to_string(),
        target_container: ShopSpawnTarget::SpawnTempInventory,
    });
    assert!(spawn_env.ok);
    let cap_idx = spawn_env
        .session
        .unwrap()
        .items
        .iter()
        .rfind(|c| c.container == ContainerKind::TempInventory && c.code.trim() == "cap")
        .expect("spawned cap in TempInventory")
        .index;

    let open_env = session.apply_intent(UiIntent::OpenItemForgeDraft { item_index: cap_idx });
    assert!(open_env.ok);
    assert_eq!(
        open_env
            .session
            .unwrap()
            .active_item_draft
            .as_ref()
            .map(|d| d.card.container),
        Some(ContainerKind::TempInventory)
    );

    let magic_env = session.apply_intent(UiIntent::SetItemQuality {
        item_index: cap_idx,
        quality: ItemQualityKind::QualityMagic,
        allow_free_quality: false,
    });
    assert!(magic_env.ok);

    let save_env = session.apply_intent(UiIntent::ApplyItemForgeDraft);
    assert!(save_env.ok);
    let saved_card = save_env
        .session
        .unwrap()
        .items
        .into_iter()
        .find(|c| c.index == cap_idx)
        .expect("cap still present after Forge draft save");
    assert_eq!(saved_card.container, ContainerKind::TempInventory);
    assert_eq!(saved_card.quality, ItemQualityKind::QualityMagic);
}

#[test]
fn duplicate_picks_up_clone_blocks_reduplicate_while_held_and_places_in_inventory() {
    let bytes = std::fs::read("tests/fixtures/savegames/original/amazon_10_scrolls.d2s")
        .expect("read amazon_10_scrolls.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "amazon_10_scrolls.d2s")
        .expect("parse amazon_10_scrolls.d2s");
    let view = session.project();
    let src_idx = view
        .items
        .iter()
        .find(|c| c.container == ContainerKind::Inventory)
        .expect("inventory item")
        .index;

    let dup_env = session.apply_intent(UiIntent::DuplicateItem { item_index: src_idx });
    assert!(dup_env.ok, "DuplicateItem failed: {:?}", dup_env.rejection);
    let dup_view = dup_env.session.unwrap();
    let cloned_idx = dup_view.items.last().unwrap().index;
    assert_eq!(dup_view.selected_move_item_index, Some(cloned_idx));

    let redup_env = session.apply_intent(UiIntent::DuplicateItem { item_index: src_idx });
    assert!(!redup_env.ok);
    assert_eq!(
        redup_env.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("already_holding_item")
    );

    let place_env = session.apply_intent(UiIntent::QuickMoveItem {
        item_index: cloned_idx,
        target_container: ContainerKind::Inventory,
    });
    assert!(place_env.ok, "QuickMoveItem to Inventory failed: {:?}", place_env.rejection);
    let placed_view = place_env.session.unwrap();
    assert_eq!(placed_view.selected_move_item_index, None);
    let placed_card = placed_view.items.iter().find(|c| c.index == cloned_idx).unwrap();
    assert_eq!(placed_card.container, ContainerKind::Inventory);
}

#[test]
fn shop_reroll_by_quality_updates_only_requested_tier_and_rejects_static_tabs() {
    let bytes = std::fs::read("tests/fixtures/savegames/original/amazon_10_scrolls.d2s")
        .expect("read amazon_10_scrolls.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "amazon_10_scrolls.d2s")
        .expect("parse amazon_10_scrolls.d2s");
    let before = session.project();
    let before_rare_ids: Vec<String> = before
        .shop_rolled_items
        .iter()
        .filter(|o| o.quality == ItemQualityKind::QualityRare)
        .map(|o| o.offer_id.clone())
        .collect();
    let before_unique_ids: Vec<String> = before
        .shop_rolled_items
        .iter()
        .filter(|o| o.quality == ItemQualityKind::QualityUnique)
        .map(|o| o.offer_id.clone())
        .collect();

    let uniq_env = session.apply_intent(UiIntent::RerollShop {
        ilvl_min: 70,
        ilvl_max: 90,
        quality: Some(ItemQualityKind::QualityUnique),
    });
    assert!(uniq_env.ok, "Unique reroll failed: {:?}", uniq_env.rejection);
    let after = uniq_env.session.unwrap();
    let after_rare_ids: Vec<String> = after
        .shop_rolled_items
        .iter()
        .filter(|o| o.quality == ItemQualityKind::QualityRare)
        .map(|o| o.offer_id.clone())
        .collect();
    let after_unique_ids: Vec<String> = after
        .shop_rolled_items
        .iter()
        .filter(|o| o.quality == ItemQualityKind::QualityUnique)
        .map(|o| o.offer_id.clone())
        .collect();

    assert_eq!(before_rare_ids, after_rare_ids, "Rare offers must stay unchanged when rerolling Unique");
    assert_ne!(before_unique_ids, after_unique_ids, "Unique offers must update on Unique reroll");
    assert!(!after_unique_ids.is_empty());

    let set_rej = session.apply_intent(UiIntent::RerollShop {
        ilvl_min: 70,
        ilvl_max: 90,
        quality: Some(ItemQualityKind::QualitySet),
    });
    assert!(!set_rej.ok);
    assert_eq!(
        set_rej.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("shop_reroll_quality_unsupported")
    );
}

#[test]
fn forge_catalogs_and_item_properties_project_korean_labels() {
    let bytes = std::fs::read("tests/fixtures/savegames/original/amazon_10_scrolls.d2s")
        .expect("read amazon_10_scrolls.d2s");
    let session = EditorSession::from_bytes(&bytes, "amazon_10_scrolls.d2s")
        .expect("parse amazon_10_scrolls.d2s");
    let view = session.project();

    assert!(
        view.param_catalog
            .classes
            .iter()
            .any(|opt| opt.value == 0 && !opt.label_ko.is_empty()),
        "ParamOptionView.label_ko must be projected for classes"
    );
    assert!(
        view.param_catalog
            .skills
            .iter()
            .any(|opt| opt.value == 54 && !opt.label_ko.is_empty()),
        "ParamOptionView.label_ko must be projected for translated skills"
    );
    assert!(
        view.stat_catalog
            .iter()
            .any(|stat| stat.stat_id == 0 && !stat.label_ko.is_empty()),
        "StatCatalogEntryView.label_ko must be projected from descstrpos"
    );
    assert!(
        view.stat_catalog
            .iter()
            .any(|stat| stat.label_ko.is_empty()),
        "Untranslated stat entries must emit empty label_ko for Elm Opaque fallback"
    );
    assert!(
        view.affix_catalog
            .iter()
            .any(|affix| !affix.name_ko.is_empty()),
        "AffixCatalogEntryView.name_ko must be projected"
    );
    assert!(
        view.rune_catalog
            .iter()
            .any(|rune| rune.code == "r08" && !rune.name_ko.is_empty()),
        "RuneCatalogEntryView.name_ko must be projected"
    );

    let druid_bytes = std::fs::read(
        "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s",
    )
    .expect("read TESTDRUID fixture");
    let druid_session = EditorSession::from_bytes(&druid_bytes, "TESTDRUID_Quest3_AnyaRescued.d2s")
        .expect("parse TESTDRUID fixture");
    let druid_view = druid_session.project();
    assert!(
        druid_view
            .items
            .iter()
            .flat_map(|item| item.detailed_properties.iter())
            .any(|prop| !prop.label_ko.is_empty()),
        "ItemPropertyView.label_ko must be projected on items with magic properties"
    );
}

#[test]
fn accessory_quality_conversion_respects_legit_vs_free_mode_and_roundtrips() {
    let bytes = std::fs::read("tests/fixtures/savegames/original/amazon_10_scrolls.d2s")
        .expect("read amazon_10_scrolls.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "amazon_10_scrolls.d2s")
        .expect("parse amazon_10_scrolls.d2s");

    let spawn_env = session.apply_intent(UiIntent::SpawnShopItem {
        catalog_id: "base:cm1".to_string(),
        target_container: ShopSpawnTarget::SpawnInventory,
    });
    assert!(spawn_env.ok, "spawn cm1 failed: {:?}", spawn_env.rejection);
    let cm1_card = spawn_env
        .session
        .unwrap()
        .items
        .into_iter()
        .rfind(|c| c.container == ContainerKind::Inventory && c.code.trim() == "cm1")
        .expect("spawned cm1");

    assert_eq!(
        cm1_card.allowed_quality_targets,
        vec![ItemQualityKind::QualityMagic, ItemQualityKind::QualityUnique]
    );
    assert_eq!(
        cm1_card.allowed_free_quality_targets,
        vec![
            ItemQualityKind::QualityNormal,
            ItemQualityKind::QualityMagic,
            ItemQualityKind::QualityRare,
            ItemQualityKind::QualityCrafted,
            ItemQualityKind::QualityUnique,
        ]
    );

    // Legit mode rejects out-of-game Rare charm conversion with a Free mode hint.
    let legit_rej = session.apply_intent(UiIntent::ConvertItemQuality {
        item_index: cm1_card.index,
        quality: ItemQualityKind::QualityRare,
        preserve_options: false,
        allow_free_quality: false,
    });
    assert!(!legit_rej.ok);
    let rej_msg = legit_rej.rejection.expect("expected rejection").message;
    assert!(
        rej_msg.contains("Free mode"),
        "expected Free mode hint in '{rej_msg}'"
    );

    for target in [
        ItemQualityKind::QualityNormal,
        ItemQualityKind::QualityRare,
        ItemQualityKind::QualityCrafted,
    ] {
        let conv = session.apply_intent(UiIntent::ConvertItemQuality {
            item_index: cm1_card.index,
            quality: target,
            preserve_options: false,
            allow_free_quality: true,
        });
        assert!(conv.ok, "free convert to {target:?} failed: {:?}", conv.rejection);
        let saved = session
            .to_save_bytes()
            .unwrap_or_else(|e| panic!("to_save_bytes failed for {target:?}: {e}"));
        let reloaded = EditorSession::from_bytes(&saved, "roundtrip.d2s")
            .expect("reload saved bytes");
        let reloaded_items = reloaded.project().items;
        let reloaded_card = reloaded_items
            .iter()
            .rfind(|c| c.code.trim() == "cm1")
            .unwrap_or_else(|| {
                panic!(
                    "reloaded cm1 missing for {target:?}; last items: {:?}",
                    reloaded_items
                        .iter()
                        .rev()
                        .take(3)
                        .map(|c| (&c.code, c.container, c.x, c.y, c.quality))
                        .collect::<Vec<_>>()
                )
            });
        assert_eq!(reloaded_card.container, ContainerKind::Inventory);
        assert_eq!((reloaded_card.x, reloaded_card.y), (cm1_card.x, cm1_card.y));
        assert_eq!(reloaded_card.quality, target);
    }
}

#[test]
fn socket_held_item_into_moves_rune_gem_and_affixed_jewel_with_atomic_undo() {
    use d2r_core::projection::manufacture::{
        ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy,
    };

    let bytes = fixture_bytes("tests/fixtures/savegames/original/amazon_10_scrolls.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "socket-3types.d2s")
        .expect("parse amazon_10_scrolls.d2s");

    let host_card = manufacture_and_stash(
        &mut session,
        ManufactureItemSpec {
            code: "xrs".into(),
            kind: ManufactureKind::ManufactureNormal,
            roll: ManufactureRollPolicy::RollMinimum,
            item_level: Some(85),
            quantity: None,
            ethereal: false,
            sockets: Some(3),
            staffmods: Vec::new(),
            automagic_row_id: None,
            graphics: None,
        },
    );
    assert!(!host_card.is_socketable_insert);

    let view = session.project();
    let gem_catalog_id = view
        .shop_catalog
        .iter()
        .find(|entry| entry.category == "runes_gems" && !entry.code.starts_with('r'))
        .map(|entry| entry.catalog_id.clone())
        .expect("gem entry in shop catalog");

    let rune_env = session.apply_intent(UiIntent::SpawnShopItem {
        catalog_id: "base:r08".to_string(),
        target_container: ShopSpawnTarget::SpawnAuto,
    });
    assert!(rune_env.ok, "spawn rune failed: {:?}", rune_env.rejection);
    let rune_idx = rune_env.session.unwrap().items.last().unwrap().index;

    let gem_env = session.apply_intent(UiIntent::SpawnShopItem {
        catalog_id: gem_catalog_id,
        target_container: ShopSpawnTarget::SpawnAuto,
    });
    assert!(gem_env.ok, "spawn gem failed: {:?}", gem_env.rejection);
    let gem_idx = gem_env.session.unwrap().items.last().unwrap().index;

    let jewel_card = manufacture_and_stash(
        &mut session,
        ManufactureItemSpec {
            code: "jew".into(),
            kind: ManufactureKind::ManufactureMagic {
                prefix_id: Some(415),
                suffix_id: Some(232),
            },
            roll: ManufactureRollPolicy::RollMinimum,
            item_level: Some(15),
            quantity: None,
            ethereal: false,
            sockets: None,
            staffmods: Vec::new(),
            automagic_row_id: None,
            graphics: None,
        },
    );
    assert!(jewel_card.is_socketable_insert);
    assert!(!jewel_card.properties.is_empty());

    let view_before = session.project();
    assert!(view_before.items.iter().find(|c| c.index == rune_idx).unwrap().is_socketable_insert);
    assert!(view_before.items.iter().find(|c| c.index == gem_idx).unwrap().is_socketable_insert);
    let item_count_before = view_before.items.len();

    // Insert in descending index order so remaining source indices stay stable.
    let mut indices = vec![
        ("jewel", jewel_card.index),
        ("gem", gem_idx),
        ("rune", rune_idx),
    ];
    indices.sort_by(|a, b| b.1.cmp(&a.1));
    assert!(indices.iter().all(|(_, idx)| *idx > host_card.index));

    for (label, src_idx) in indices {
        let env = session.apply_intent(UiIntent::SocketHeldItemInto {
            source_item_index: src_idx,
            target_item_index: host_card.index,
            apply_runeword: false,
            runeword_version: None,
        });
        assert!(env.ok, "socketing {label} failed: {:?}", env.rejection);
    }

    let after_all = session.project();
    assert_eq!(after_all.items.len(), item_count_before - 3);
    let updated_host = after_all
        .items
        .iter()
        .find(|c| c.index == host_card.index)
        .expect("host armor");
    assert_eq!(updated_host.socketed_items.len(), 3);
    let socketed_jewel = updated_host
        .socketed_items
        .iter()
        .find(|c| c.code == "jew")
        .expect("socketed jewel child");
    assert_eq!(socketed_jewel.quality, ItemQualityKind::QualityMagic);
    assert!(!socketed_jewel.properties.is_empty());

    let saved = session.to_save_bytes().expect("save 3-socket mixed host");
    let reloaded = EditorSession::from_bytes(&saved, "reloaded-mixed.d2s")
        .expect("reload 3-socket mixed host");
    let reloaded_host = reloaded
        .project()
        .items
        .into_iter()
        .find(|c| c.code == "xrs" && c.socketed_items.len() == 3)
        .expect("reloaded mixed host");
    assert!(reloaded_host.socketed_items.iter().any(|c| c.code == "jew"));

    // One Undo restores both the last consumed child and the host's previous socket list.
    let undo_env = session.apply_intent(UiIntent::Undo);
    assert!(undo_env.ok, "undo failed: {:?}", undo_env.rejection);
    let after_undo = undo_env.session.unwrap();
    assert_eq!(after_undo.items.len(), item_count_before - 2);
    let host_after_undo = after_undo
        .items
        .iter()
        .find(|c| c.index == host_card.index)
        .expect("host after undo");
    assert_eq!(host_after_undo.socketed_items.len(), 2);
}

#[test]
fn socket_held_item_completes_runeword_or_marks_unapplied_based_on_flag() {
    use d2r_core::projection::manufacture::{
        ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy,
    };

    let bytes = fixture_bytes("tests/fixtures/savegames/original/amazon_10_scrolls.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "runeword-unapplied.d2s")
        .expect("parse amazon_10_scrolls.d2s");

    let catalog = session.project().runeword_catalog;
    let authority = catalog
        .iter()
        .find(|rw| rw.id == 2)
        .expect("Authority in runeword_catalog");
    assert_eq!(authority.name_en, "Authority");
    assert_eq!(authority.available_versions, vec!["d2r-v105".to_string()]);

    let host_card = manufacture_and_stash(
        &mut session,
        ManufactureItemSpec {
            code: "xrs".into(),
            kind: ManufactureKind::ManufactureNormal,
            roll: ManufactureRollPolicy::RollMinimum,
            item_level: Some(85),
            quantity: None,
            ethereal: false,
            sockets: Some(3),
            staffmods: Vec::new(),
            automagic_row_id: None,
            graphics: None,
        },
    );

    // Authority recipe: r15 (Thul), r13 (Shael), r08 (Ral)
    let mut rune_indices = Vec::new();
    for code in ["r15", "r13", "r08"] {
        let env = session.apply_intent(UiIntent::SpawnShopItem {
            catalog_id: format!("base:{code}"),
            target_container: ShopSpawnTarget::SpawnAuto,
        });
        assert!(env.ok, "spawn {code} failed: {:?}", env.rejection);
        rune_indices.push(env.session.unwrap().items.last().unwrap().index);
    }

    // Socket first two runes, then final rune with apply_runeword = false.
    // Note: each removal shifts higher indices down by 1, so always compute or insert in order
    // keeping track of the current index of the remaining runes.
    for step in 0..3 {
        let current_items = session.project().items;
        let expected_code = ["r15", "r13", "r08"][step];
        let src_idx = current_items
            .iter()
            .rfind(|c| c.code == expected_code)
            .expect("remaining rune")
            .index;
        let env = session.apply_intent(UiIntent::SocketHeldItemInto {
            source_item_index: src_idx,
            target_item_index: host_card.index,
            apply_runeword: false,
            runeword_version: None,
        });
        assert!(env.ok, "socket step {step} failed: {:?}", env.rejection);
    }

    let unapplied_host = session
        .project()
        .items
        .into_iter()
        .find(|c| c.index == host_card.index)
        .expect("unapplied host");
    assert_eq!(unapplied_host.quality, ItemQualityKind::QualityNormal);
    assert!(unapplied_host.is_runeword_unapplied);
    assert_eq!(unapplied_host.matched_runeword_id, Some(2));
    assert_eq!(
        unapplied_host.matched_runeword_name_en.as_deref(),
        Some("Authority")
    );
    assert_eq!(unapplied_host.socketed_items.len(), 3);
    assert!(session.to_save_bytes().is_ok());

    // Undo last rune, then re-socket it with apply_runeword = true.
    let undo_env = session.apply_intent(UiIntent::Undo);
    assert!(undo_env.ok);
    let r08_idx = undo_env
        .session
        .unwrap()
        .items
        .iter()
        .rfind(|c| c.code == "r08")
        .expect("restored r08")
        .index;

    let complete_env = session.apply_intent(UiIntent::SocketHeldItemInto {
        source_item_index: r08_idx,
        target_item_index: host_card.index,
        apply_runeword: true,
        runeword_version: Some("d2r-v105".to_string()),
    });
    assert!(
        complete_env.ok,
        "runeword completion failed: {:?}",
        complete_env.rejection
    );
    let rw_host = complete_env
        .session
        .unwrap()
        .items
        .into_iter()
        .find(|c| c.index == host_card.index)
        .expect("completed runeword host");
    assert_eq!(rw_host.quality, ItemQualityKind::QualityRuneword);
    assert!(!rw_host.is_runeword_unapplied);
    assert_eq!(rw_host.matched_runeword_id, Some(2));
    assert_eq!(rw_host.socketed_items.len(), 3);
    let saved = session.to_save_bytes().expect("save completed runeword");
    assert!(EditorSession::from_bytes(&saved, "rw-completed.d2s").is_ok());
}

#[test]
fn runeword_strict_and_free_apply_and_detach_preserve_socketed_children() {
    use d2r_core::projection::manufacture::{
        ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy,
    };

    let bytes = fixture_bytes("tests/fixtures/savegames/original/amazon_10_scrolls.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "runeword-strict-free.d2s")
        .expect("parse amazon_10_scrolls.d2s");

    let host_card = manufacture_and_stash(
        &mut session,
        ManufactureItemSpec {
            code: "xrs".into(),
            kind: ManufactureKind::ManufactureNormal,
            roll: ManufactureRollPolicy::RollMinimum,
            item_level: Some(85),
            quantity: None,
            ethereal: false,
            sockets: Some(3),
            staffmods: Vec::new(),
            automagic_row_id: None,
            graphics: None,
        },
    );

    for code in ["r15", "r13", "r08"] {
        let spawn = session.apply_intent(UiIntent::SpawnShopItem {
            catalog_id: format!("base:{code}"),
            target_container: ShopSpawnTarget::SpawnAuto,
        });
        assert!(spawn.ok);
        let src_idx = spawn.session.unwrap().items.last().unwrap().index;
        let sock = session.apply_intent(UiIntent::SocketHeldItemInto {
            source_item_index: src_idx,
            target_item_index: host_card.index,
            apply_runeword: true,
            runeword_version: Some("d2r-v105".to_string()),
        });
        assert!(sock.ok, "socketing {code} failed: {:?}", sock.rejection);
    }

    // Strict mode cannot replace an already-applied runeword without detaching first.
    let strict_replace = session.apply_intent(UiIntent::ApplyRunewordToItem {
        item_index: host_card.index,
        runeword_id: 7,
        free_mode: false,
        runeword_version: Some("d2r-v105".to_string()),
    });
    assert!(!strict_replace.ok);
    assert_eq!(
        strict_replace.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("runeword_already_applied_strict")
    );

    // Free mode can apply a different runeword while keeping socketed runes untouched.
    let free_replace = session.apply_intent(UiIntent::ApplyRunewordToItem {
        item_index: host_card.index,
        runeword_id: 7,
        free_mode: true,
        runeword_version: Some("d2r-v105".to_string()),
    });
    assert!(free_replace.ok, "free replace failed: {:?}", free_replace.rejection);
    let free_card = free_replace
        .session
        .unwrap()
        .items
        .into_iter()
        .find(|c| c.index == host_card.index)
        .expect("free replaced card");
    assert_eq!(free_card.quality, ItemQualityKind::QualityRuneword);
    assert_eq!(
        free_card.socketed_items.iter().map(|c| c.code.as_str()).collect::<Vec<_>>(),
        vec!["r15", "r13", "r08"]
    );
    assert!(session.to_save_bytes().is_ok());

    // Detach removes runeword state while preserving socketed runes.
    let detach_env = session.apply_intent(UiIntent::DetachRunewordFromItem {
        item_index: host_card.index,
    });
    assert!(detach_env.ok, "detach failed: {:?}", detach_env.rejection);
    let detached_card = detach_env
        .session
        .unwrap()
        .items
        .into_iter()
        .find(|c| c.index == host_card.index)
        .expect("detached card");
    assert_eq!(detached_card.quality, ItemQualityKind::QualityNormal);
    assert!(detached_card.is_runeword_unapplied);
    assert_eq!(detached_card.matched_runeword_id, Some(2));
    assert_eq!(
        detached_card.socketed_items.iter().map(|c| c.code.as_str()).collect::<Vec<_>>(),
        vec!["r15", "r13", "r08"]
    );
    assert!(session.to_save_bytes().is_ok());

    // After detach, Strict rejects mismatched recipe (7) and accepts matching recipe (2).
    let strict_mismatch = session.apply_intent(UiIntent::ApplyRunewordToItem {
        item_index: host_card.index,
        runeword_id: 7,
        free_mode: false,
        runeword_version: Some("d2r-v105".to_string()),
    });
    assert!(!strict_mismatch.ok);
    assert_eq!(
        strict_mismatch.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("runeword_recipe_mismatch")
    );

    let strict_match = session.apply_intent(UiIntent::ApplyRunewordToItem {
        item_index: host_card.index,
        runeword_id: 2,
        free_mode: false,
        runeword_version: Some("d2r-v105".to_string()),
    });
    assert!(strict_match.ok, "strict re-apply failed: {:?}", strict_match.rejection);
    let reapplied = strict_match
        .session
        .unwrap()
        .items
        .into_iter()
        .find(|c| c.index == host_card.index)
        .expect("reapplied card");
    assert_eq!(reapplied.quality, ItemQualityKind::QualityRuneword);
    assert!(!reapplied.is_runeword_unapplied);
    assert!(session.to_save_bytes().is_ok());
}

#[test]
fn socket_held_item_rejects_active_forge_draft() {
    use d2r_core::projection::manufacture::{
        ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy,
    };

    let bytes = fixture_bytes("tests/fixtures/savegames/original/amazon_10_scrolls.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "socket-draft-guard.d2s")
        .expect("parse amazon_10_scrolls.d2s");

    let host_card = manufacture_and_stash(
        &mut session,
        ManufactureItemSpec {
            code: "xrs".into(),
            kind: ManufactureKind::ManufactureNormal,
            roll: ManufactureRollPolicy::RollMinimum,
            item_level: Some(85),
            quantity: None,
            ethereal: false,
            sockets: Some(3),
            staffmods: Vec::new(),
            automagic_row_id: None,
            graphics: None,
        },
    );
    let spawn = session.apply_intent(UiIntent::SpawnShopItem {
        catalog_id: "base:r15".into(),
        target_container: ShopSpawnTarget::SpawnAuto,
    });
    assert!(spawn.ok, "spawn r15 failed: {:?}", spawn.rejection);
    let rune_idx = spawn.session.unwrap().items.last().unwrap().index;
    let baseline = session.to_save_bytes().expect("baseline bytes");

    // Active Forge draft on target host must block socketing.
    let open_host = session.apply_intent(UiIntent::OpenItemForgeDraft {
        item_index: host_card.index,
    });
    assert!(open_host.ok);
    let host_err = session.apply_intent(UiIntent::SocketHeldItemInto {
        source_item_index: rune_idx,
        target_item_index: host_card.index,
        apply_runeword: false,
        runeword_version: None,
    });
    assert!(!host_err.ok);
    assert_eq!(
        host_err.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("forge_draft_active_on_socket_item")
    );
    assert!(session.apply_intent(UiIntent::DiscardItemForgeDraft).ok);

    // Active Forge draft on source rune must also block socketing.
    let open_src = session.apply_intent(UiIntent::OpenItemForgeDraft {
        item_index: rune_idx,
    });
    assert!(open_src.ok);
    let src_err = session.apply_intent(UiIntent::SocketHeldItemInto {
        source_item_index: rune_idx,
        target_item_index: host_card.index,
        apply_runeword: false,
        runeword_version: None,
    });
    assert!(!src_err.ok);
    assert_eq!(
        src_err.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("forge_draft_active_on_socket_item")
    );
    assert!(session.apply_intent(UiIntent::DiscardItemForgeDraft).ok);

    let after = session.project();
    let host_after = after
        .items
        .iter()
        .find(|c| c.index == host_card.index)
        .expect("host remains");
    assert!(host_after.socketed_items.is_empty());
    assert!(after.items.iter().any(|c| c.index == rune_idx && c.code == "r15"));
    assert_eq!(session.to_save_bytes().expect("after bytes"), baseline);
}

#[test]
fn runeword_strict_free_and_detach_full_d2s_reparse_and_undo_symmetry() {
    use d2r_core::domain::item::stream::PlayerItemStream;
    use d2r_core::item::HuffmanTree;
    use d2r_core::projection::manufacture::{
        ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy,
    };

    let bytes = fixture_bytes("tests/fixtures/savegames/original/amazon_10_scrolls.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "rw-full-symmetry.d2s")
        .expect("parse amazon_10_scrolls.d2s");
    let huffman = HuffmanTree::new();

    let host_card = manufacture_and_stash(
        &mut session,
        ManufactureItemSpec {
            code: "xrs".into(),
            kind: ManufactureKind::ManufactureNormal,
            roll: ManufactureRollPolicy::RollMinimum,
            item_level: Some(85),
            quantity: None,
            ethereal: false,
            sockets: Some(3),
            staffmods: Vec::new(),
            automagic_row_id: None,
            graphics: None,
        },
    );
    for code in ["r15", "r13", "r08"] {
        let spawn = session.apply_intent(UiIntent::SpawnShopItem {
            catalog_id: format!("base:{code}"),
            target_container: ShopSpawnTarget::SpawnAuto,
        });
        assert!(spawn.ok);
        let src_idx = spawn.session.unwrap().items.last().unwrap().index;
        let sock = session.apply_intent(UiIntent::SocketHeldItemInto {
            source_item_index: src_idx,
            target_item_index: host_card.index,
            apply_runeword: true,
            runeword_version: Some("d2r-v105".to_string()),
        });
        assert!(sock.ok, "socketing {code} failed: {:?}", sock.rejection);
    }

    // 1. Initial completed runeword (Authority id=2, saved_id=20509) reparses cleanly.
    let initial_rw_bytes = session.to_save_bytes().expect("save initial runeword");
    let initial_reparsed = EditorSession::from_bytes(&initial_rw_bytes, "reparse-init.d2s")
        .expect("reparse initial runeword")
        .project();
    let init_card = initial_reparsed
        .items
        .iter()
        .find(|c| c.code == "xrs" && c.socket_count == 3)
        .expect("reparsed initial host");
    assert_eq!(init_card.quality, ItemQualityKind::QualityRuneword);
    assert_eq!(init_card.matched_runeword_id, Some(2));
    assert!(!init_card.is_runeword_unapplied);
    assert_eq!(
        init_card
            .socketed_items
            .iter()
            .map(|c| c.code.as_str())
            .collect::<Vec<_>>(),
        vec!["r15", "r13", "r08"]
    );
    let init_stream = PlayerItemStream::read(&initial_rw_bytes, &huffman).expect("stream init");
    let init_raw = init_stream
        .items
        .iter()
        .find(|i| i.code.trim() == "xrs" && i.sockets == Some(3))
        .expect("raw init host");
    assert!(init_raw.header.is_runeword);
    assert!(!init_raw.runeword_attributes.is_empty());

    // 2. Free-mode replace (runeword_id=7) reparses cleanly and Undo/Redo are 0-diff.
    let free_res = session.apply_intent(UiIntent::ApplyRunewordToItem {
        item_index: host_card.index,
        runeword_id: 7,
        free_mode: true,
        runeword_version: Some("d2r-v105".to_string()),
    });
    assert!(free_res.ok, "free replace failed: {:?}", free_res.rejection);
    let free_bytes = session.to_save_bytes().expect("save free runeword");
    let free_reparsed = EditorSession::from_bytes(&free_bytes, "reparse-free.d2s")
        .expect("reparse free runeword")
        .project();
    let free_card = free_reparsed
        .items
        .iter()
        .find(|c| c.code == "xrs" && c.socket_count == 3)
        .expect("reparsed free host");
    assert_eq!(free_card.quality, ItemQualityKind::QualityRuneword);
    assert_eq!(
        free_card
            .socketed_items
            .iter()
            .map(|c| c.code.as_str())
            .collect::<Vec<_>>(),
        vec!["r15", "r13", "r08"]
    );
    let free_stream = PlayerItemStream::read(&free_bytes, &huffman).expect("stream free");
    let free_raw = free_stream
        .items
        .iter()
        .find(|i| i.code.trim() == "xrs" && i.sockets == Some(3))
        .expect("raw free host");
    assert!(free_raw.header.is_runeword);
    assert_ne!(free_raw.runeword_id, init_raw.runeword_id);
    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert_eq!(
        session.to_save_bytes().expect("undo free bytes"),
        initial_rw_bytes
    );
    assert!(session.apply_intent(UiIntent::Redo).ok);
    assert_eq!(
        session.to_save_bytes().expect("redo free bytes"),
        free_bytes
    );

    // 3. Detach removes runeword state, preserves socketed runes, and Undo/Redo are 0-diff.
    let detach_res = session.apply_intent(UiIntent::DetachRunewordFromItem {
        item_index: host_card.index,
    });
    assert!(detach_res.ok, "detach failed: {:?}", detach_res.rejection);
    let detached_bytes = session.to_save_bytes().expect("save detached runeword");
    let detached_reparsed = EditorSession::from_bytes(&detached_bytes, "reparse-detached.d2s")
        .expect("reparse detached runeword")
        .project();
    let detached_card = detached_reparsed
        .items
        .iter()
        .find(|c| c.code == "xrs" && c.socket_count == 3)
        .expect("reparsed detached host");
    assert_eq!(detached_card.quality, ItemQualityKind::QualityNormal);
    assert!(detached_card.is_runeword_unapplied);
    assert_eq!(detached_card.matched_runeword_id, Some(2));
    assert_eq!(
        detached_card
            .socketed_items
            .iter()
            .map(|c| c.code.as_str())
            .collect::<Vec<_>>(),
        vec!["r15", "r13", "r08"]
    );
    let det_stream = PlayerItemStream::read(&detached_bytes, &huffman).expect("stream detached");
    let det_raw = det_stream
        .items
        .iter()
        .find(|i| i.code.trim() == "xrs" && i.sockets == Some(3))
        .expect("raw detached host");
    assert!(!det_raw.header.is_runeword);
    assert!(det_raw.runeword_id.is_none());
    assert!(det_raw.runeword_attributes.is_empty());
    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert_eq!(
        session.to_save_bytes().expect("undo detach bytes"),
        free_bytes
    );
    assert!(session.apply_intent(UiIntent::Redo).ok);
    assert_eq!(
        session.to_save_bytes().expect("redo detach bytes"),
        detached_bytes
    );

    // 4. Re-apply Strict Authority (id=2) and verify full reparse.
    let reapply_res = session.apply_intent(UiIntent::ApplyRunewordToItem {
        item_index: host_card.index,
        runeword_id: 2,
        free_mode: false,
        runeword_version: Some("d2r-v105".to_string()),
    });
    assert!(
        reapply_res.ok,
        "strict reapply failed: {:?}",
        reapply_res.rejection
    );
    let reapplied_bytes = session.to_save_bytes().expect("save reapplied runeword");
    let reapplied_reparsed = EditorSession::from_bytes(&reapplied_bytes, "reparse-reapplied.d2s")
        .expect("reparse reapplied runeword")
        .project();
    let reapplied_card = reapplied_reparsed
        .items
        .iter()
        .find(|c| c.code == "xrs" && c.socket_count == 3)
        .expect("reparsed reapplied host");
    assert_eq!(reapplied_card.quality, ItemQualityKind::QualityRuneword);
    assert!(!reapplied_card.is_runeword_unapplied);
    assert_eq!(reapplied_card.matched_runeword_id, Some(2));
    assert_eq!(
        reapplied_card
            .socketed_items
            .iter()
            .map(|c| c.code.as_str())
            .collect::<Vec<_>>(),
        vec!["r15", "r13", "r08"]
    );

    if let Some(dir) = std::env::var_os("ORTHO_RUNEWORD_DROP_PROOF_DIR") {
        std::fs::create_dir_all(&dir).expect("create proof dir");
        std::fs::write(
            std::path::Path::new(&dir).join("01_runeword_strict_free_detach_symmetry.d2s"),
            &reapplied_bytes,
        )
        .expect("write reapplied witness");
        std::fs::write(
            std::path::Path::new(&dir).join("02_runeword_detached_unapplied_symmetry.d2s"),
            &detached_bytes,
        )
        .expect("write detached witness");
    }
}

#[test]
fn legit_stat_reduction_rejects_unspent_overflow_and_preserves_roundtrip_symmetry() {
    let bytes = fixture_bytes("tests/fixtures/savegames/original/amazon_10_scrolls.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "legit-stat-cap.d2s")
        .expect("parse amazon_10_scrolls.d2s");

    assert!(
        session
            .apply_intent(UiIntent::SelectStatMode {
                mode: EditMode::Free,
            })
            .ok
    );
    assert!(
        session
            .apply_intent(UiIntent::SetCharacterField {
                field: CharacterField::Strength,
                value: 100,
            })
            .ok
    );
    assert!(
        session
            .apply_intent(UiIntent::SetCharacterField {
                field: CharacterField::StatPoints,
                value: 1000,
            })
            .ok
    );
    assert!(
        session
            .apply_intent(UiIntent::SelectStatMode {
                mode: EditMode::Legit,
            })
            .ok
    );
    let baseline_bytes = session.to_save_bytes().expect("baseline bytes");

    // Reducing Strength 100 -> 50 would refund 50 points (1050 > 1023) and must reject.
    let overflow = session.apply_intent(UiIntent::SetCharacterField {
        field: CharacterField::Strength,
        value: 50,
    });
    assert!(!overflow.ok);
    assert_eq!(
        overflow.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("stat_points_overflow")
    );
    assert_eq!(
        session.to_save_bytes().expect("bytes after overflow reject"),
        baseline_bytes
    );

    // Exact boundary reduction 100 -> 77 refunds 23 points (1023 == max).
    let at_cap = session.apply_intent(UiIntent::SetCharacterField {
        field: CharacterField::Strength,
        value: 77,
    });
    assert!(at_cap.ok, "boundary reduction failed: {:?}", at_cap.rejection);
    let live_cap = at_cap.session.unwrap();
    assert_eq!(live_cap.stats.strength_base, 77);
    assert_eq!(live_cap.stats.unspent_stat_points, 1023);

    let cap_bytes = session.to_save_bytes().expect("save at cap");
    let reparsed_cap = EditorSession::from_bytes(&cap_bytes, "reparse-cap.d2s")
        .expect("reparse at cap")
        .project();
    assert_eq!(reparsed_cap.stats.strength_base, 77);
    assert_eq!(reparsed_cap.stats.unspent_stat_points, 1023);

    if let Some(dir) = std::env::var_os("ORTHO_CYCLE177_PROOF_DIR") {
        std::fs::create_dir_all(&dir).expect("create proof dir");
        std::fs::write(
            std::path::Path::new(&dir).join("01_legit_stat_cap_symmetry.d2s"),
            &cap_bytes,
        )
        .expect("write stat cap witness");
    }

    // Reversing 77 -> 100 restores exact pre-reduction bytes (0-diff symmetry).
    let reversed = session.apply_intent(UiIntent::SetCharacterField {
        field: CharacterField::Strength,
        value: 100,
    });
    assert!(reversed.ok, "reverse failed: {:?}", reversed.rejection);
    let live_rev = reversed.session.unwrap();
    assert_eq!(live_rev.stats.strength_base, 100);
    assert_eq!(live_rev.stats.unspent_stat_points, 1000);
    assert_eq!(
        session.to_save_bytes().expect("reversed bytes"),
        baseline_bytes
    );
}

#[test]
fn duplicate_item_rejects_active_forge_draft() {
    let bytes = fixture_bytes("tests/fixtures/savegames/original/amazon_10_scrolls.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "dup-draft-guard.d2s")
        .expect("parse amazon_10_scrolls.d2s");
    let orig_count = session.project().items.len();
    let target_idx = session
        .project()
        .items
        .into_iter()
        .find(|c| c.edit_policy != d2r_core::projection::ItemEditPolicy::ImmutableCompact)
        .expect("non-compact item")
        .index;
    let baseline = session.to_save_bytes().expect("baseline bytes");

    assert!(
        session
            .apply_intent(UiIntent::OpenItemForgeDraft {
                item_index: target_idx,
            })
            .ok
    );
    let dup_err = session.apply_intent(UiIntent::DuplicateItem {
        item_index: target_idx,
    });
    assert!(!dup_err.ok);
    assert_eq!(
        dup_err.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("forge_draft_active_on_duplicate_item")
    );
    assert!(session.apply_intent(UiIntent::DiscardItemForgeDraft).ok);
    assert_eq!(session.project().items.len(), orig_count);
    assert_eq!(session.to_save_bytes().expect("after bytes"), baseline);
}

#[test]
fn legit_skill_prereq_decrement_guard_and_zero_delta_noop_history() {
    let bytes =
        fixture_bytes("tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "TESTDRUID_Quest3_AnyaRescued.d2s")
        .expect("open TESTDRUID_Quest3_AnyaRescued");

    assert!(
        session
            .apply_intent(UiIntent::SelectSkillMode {
                mode: EditMode::Legit,
            })
            .ok
    );
    assert!(session.apply_intent(UiIntent::ResetSkills).ok);
    let after_reset = session.project();
    assert!(
        after_reset.stats.unspent_skill_points >= 3,
        "expected at least 3 unspent skill points after reset"
    );

    let dependent = after_reset
        .skills
        .iter()
        .find(|sk| {
            sk.prereq_ids.len() == 1
                && sk.req_level <= after_reset.char_level
                && after_reset
                    .skills
                    .iter()
                    .any(|p| p.skill_id == sk.prereq_ids[0] && p.prereq_ids.is_empty())
        })
        .expect("tier-1 -> tier-2 skill pair within char_level")
        .clone();
    let prereq_id = dependent.prereq_ids[0];
    let dep_id = dependent.skill_id;

    // Invest prereq to rank 2 and dependent to rank 1 in Legit mode.
    assert!(
        session
            .apply_intent(UiIntent::AdjustSkillRank {
                skill_id: prereq_id,
                delta: 1,
            })
            .ok
    );
    assert!(
        session
            .apply_intent(UiIntent::AdjustSkillRank {
                skill_id: prereq_id,
                delta: 1,
            })
            .ok
    );
    assert!(
        session
            .apply_intent(UiIntent::AdjustSkillRank {
                skill_id: dep_id,
                delta: 1,
            })
            .ok
    );

    // Reducing prereq 2 -> 1 must succeed because rank stays >= 1.
    assert!(
        session
            .apply_intent(UiIntent::AdjustSkillRank {
                skill_id: prereq_id,
                delta: -1,
            })
            .ok
    );
    let locked_bytes = session.to_save_bytes().expect("locked state bytes");

    // Reducing prereq 1 -> 0 while dependent has rank 1 must reject atomically.
    let lock_err = session.apply_intent(UiIntent::AdjustSkillRank {
        skill_id: prereq_id,
        delta: -1,
    });
    assert!(!lock_err.ok);
    assert_eq!(
        lock_err.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("skill_prereq_required_by_dependent")
    );
    assert_eq!(
        session.to_save_bytes().expect("bytes after lock reject"),
        locked_bytes
    );

    // Reducing dependent 1 -> 0 unlocks prereq 1 -> 0.
    assert!(
        session
            .apply_intent(UiIntent::AdjustSkillRank {
                skill_id: dep_id,
                delta: -1,
            })
            .ok
    );
    assert!(
        session
            .apply_intent(UiIntent::AdjustSkillRank {
                skill_id: prereq_id,
                delta: -1,
            })
            .ok
    );

    // Two undos restore exact prereq=1, dependent=1 bytes (0-diff).
    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert_eq!(session.to_save_bytes().expect("undo restored bytes"), locked_bytes);

    // delta == 0 must not push a phantom undo entry or wipe redo_stack.
    let before_noop = session.project();
    assert!(before_noop.can_undo);
    assert!(before_noop.can_redo);
    let noop_env = session.apply_intent(UiIntent::AdjustSkillRank {
        skill_id: prereq_id,
        delta: 0,
    });
    assert!(noop_env.ok);
    let after_noop = noop_env.session.unwrap();
    assert_eq!(after_noop.can_undo, before_noop.can_undo);
    assert_eq!(after_noop.can_redo, before_noop.can_redo);
    assert_eq!(
        session.to_save_bytes().expect("bytes after zero-delta noop"),
        locked_bytes
    );
}

#[test]
fn legit_reset_stats_overflow_and_empty_batch_noop_history_symmetry() {
    let bytes =
        fixture_bytes("tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "TESTDRUID_Quest3_AnyaRescued.d2s")
        .expect("open TESTDRUID_Quest3_AnyaRescued");

    let initial_view = session.project();
    let base_str = initial_view.schema.class_base_str;
    let base_dex = initial_view.schema.class_base_dex;
    let base_vit = initial_view.schema.class_base_vit;
    let base_ene = initial_view.schema.class_base_ene;

    // Seed base stats + 50 STR and 1000 unspent points in Free mode.
    assert!(
        session
            .apply_intent(UiIntent::SelectStatMode {
                mode: EditMode::Free,
            })
            .ok
    );
    for (field, value) in [
        (CharacterField::Strength, base_str + 50),
        (CharacterField::Dexterity, base_dex),
        (CharacterField::Vitality, base_vit),
        (CharacterField::Energy, base_ene),
        (CharacterField::StatPoints, 1000),
    ] {
        let env = session.apply_intent(UiIntent::SetCharacterField { field, value });
        assert!(env.ok, "seed {field:?}={value} failed: {:?}", env.rejection);
    }

    assert!(
        session
            .apply_intent(UiIntent::SelectStatMode {
                mode: EditMode::Legit,
            })
            .ok
    );
    let baseline_bytes = session.to_save_bytes().expect("baseline bytes");

    // Legit ResetStats must reject atomically when 1000 + 50 > 1023.
    let overflow_env = session.apply_intent(UiIntent::ResetStats);
    assert!(!overflow_env.ok);
    assert_eq!(
        overflow_env.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("stat_points_overflow")
    );
    assert_eq!(
        session.to_save_bytes().expect("bytes after overflow reject"),
        baseline_bytes
    );

    // Free ResetStats remains permissive and clamps to 1023; Undo restores exact bytes.
    assert!(
        session
            .apply_intent(UiIntent::SelectStatMode {
                mode: EditMode::Free,
            })
            .ok
    );
    let free_reset = session.apply_intent(UiIntent::ResetStats);
    assert!(free_reset.ok, "free reset failed: {:?}", free_reset.rejection);
    assert_eq!(free_reset.session.unwrap().stats.unspent_stat_points, 1023);
    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert_eq!(
        session.to_save_bytes().expect("bytes after undo free reset"),
        baseline_bytes
    );

    // Exact boundary (973 + 50 == 1023) succeeds in Legit mode and reparses cleanly.
    assert!(
        session
            .apply_intent(UiIntent::SetCharacterField {
                field: CharacterField::StatPoints,
                value: 973,
            })
            .ok
    );
    assert!(
        session
            .apply_intent(UiIntent::SelectStatMode {
                mode: EditMode::Legit,
            })
            .ok
    );
    let pre_cap_bytes = session.to_save_bytes().expect("pre-cap bytes");
    let at_cap = session.apply_intent(UiIntent::ResetStats);
    assert!(at_cap.ok, "boundary reset failed: {:?}", at_cap.rejection);
    let live_cap = at_cap.session.unwrap();
    assert_eq!(live_cap.stats.strength_base, base_str);
    assert_eq!(live_cap.stats.unspent_stat_points, 1023);

    let cap_bytes = session.to_save_bytes().expect("cap save bytes");
    let reparsed_cap = EditorSession::from_bytes(&cap_bytes, "reparse-reset-cap.d2s")
        .expect("reparse reset cap")
        .project();
    assert_eq!(reparsed_cap.stats.strength_base, base_str);
    assert_eq!(reparsed_cap.stats.unspent_stat_points, 1023);

    if let Some(dir) = std::env::var_os("ORTHO_CYCLE179_PROOF_DIR") {
        std::fs::create_dir_all(&dir).expect("create proof dir");
        std::fs::write(
            std::path::Path::new(&dir).join("01_legit_reset_stats_cap_symmetry.d2s"),
            &cap_bytes,
        )
        .expect("write reset stats symmetry witness");
    }

    // Undo restores exact pre-cap bytes and leaves both undo and redo available.
    assert!(session.apply_intent(UiIntent::Undo).ok);
    let after_undo_bytes = session.to_save_bytes().expect("after undo bytes");
    assert_eq!(after_undo_bytes, pre_cap_bytes);
    let before_noop = session.project();
    assert!(before_noop.can_undo);
    assert!(before_noop.can_redo);

    // Empty quest/waypoint batches must not push phantom undo entries or wipe redo_stack.
    let q_noop = session.apply_intent(UiIntent::SetQuestsBatch {
        difficulty: DifficultyMode::Normal,
        keys: vec![],
        completed: true,
    });
    assert!(q_noop.ok, "{:?}", q_noop.rejection);
    let after_q = q_noop.session.unwrap();
    assert_eq!(after_q.can_undo, before_noop.can_undo);
    assert_eq!(after_q.can_redo, before_noop.can_redo);
    assert_eq!(
        session.to_save_bytes().expect("bytes after empty quest batch"),
        after_undo_bytes
    );

    let wp_noop = session.apply_intent(UiIntent::SetWaypointsBatch {
        difficulty: DifficultyMode::Normal,
        bits: vec![],
        active: true,
    });
    assert!(wp_noop.ok, "{:?}", wp_noop.rejection);
    let after_wp = wp_noop.session.unwrap();
    assert_eq!(after_wp.can_undo, before_noop.can_undo);
    assert_eq!(after_wp.can_redo, before_noop.can_redo);
    assert_eq!(
        session.to_save_bytes().expect("bytes after empty wp batch"),
        after_undo_bytes
    );
}

#[test]
fn clean_forge_draft_apply_and_empty_temp_clear_preserve_history_and_selection_symmetry() {
    let bytes =
        fixture_bytes("tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "TESTDRUID_Quest3_AnyaRescued.d2s")
        .expect("open TESTDRUID_Quest3_AnyaRescued");

    let target_idx = session
        .project()
        .items
        .into_iter()
        .find(|c| {
            c.edit_policy != d2r_core::projection::ItemEditPolicy::ImmutableCompact
                && !matches!(c.container, ContainerKind::Cursor | ContainerKind::MercReplaced)
        })
        .expect("editable non-compact item")
        .index;

    // Make two real edits then Undo once so both can_undo and can_redo are true.
    assert!(
        session
            .apply_intent(UiIntent::ToggleQuest {
                difficulty: DifficultyMode::Normal,
                key: "a1q1".to_string(),
            })
            .ok
    );
    assert!(
        session
            .apply_intent(UiIntent::ToggleQuest {
                difficulty: DifficultyMode::Normal,
                key: "a1q2".to_string(),
            })
            .ok
    );
    assert!(session.apply_intent(UiIntent::Undo).ok);
    let after_undo_bytes = session.to_save_bytes().expect("after undo bytes");
    let before_noop = session.project();
    assert!(before_noop.can_undo);
    assert!(before_noop.can_redo);

    // Clean ApplyItemForgeDraft (unmodified draft) must preserve undo/redo history and bytes.
    let open_env = session.apply_intent(UiIntent::OpenItemForgeDraft {
        item_index: target_idx,
    });
    assert!(open_env.ok, "open draft failed: {:?}", open_env.rejection);
    let apply_clean = session.apply_intent(UiIntent::ApplyItemForgeDraft);
    assert!(
        apply_clean.ok,
        "clean draft apply failed: {:?}",
        apply_clean.rejection
    );
    let after_clean = apply_clean.session.unwrap();
    assert!(after_clean.active_item_draft.is_none());
    assert_eq!(after_clean.can_undo, before_noop.can_undo);
    assert_eq!(after_clean.can_redo, before_noop.can_redo);
    assert_eq!(
        session.to_save_bytes().expect("bytes after clean draft apply"),
        after_undo_bytes
    );

    // Empty ClearTempInventory must preserve undo/redo history, selected move item, and bytes.
    let sel_env = session.apply_intent(UiIntent::SelectItemForMove {
        item_index: Some(target_idx),
    });
    assert!(sel_env.ok, "select item failed: {:?}", sel_env.rejection);
    assert_eq!(
        sel_env.session.unwrap().selected_move_item_index,
        Some(target_idx)
    );
    let clear_noop = session.apply_intent(UiIntent::ClearTempInventory);
    assert!(
        clear_noop.ok,
        "empty clear temp failed: {:?}",
        clear_noop.rejection
    );
    let after_clear = clear_noop.session.unwrap();
    assert_eq!(after_clear.can_undo, before_noop.can_undo);
    assert_eq!(after_clear.can_redo, before_noop.can_redo);
    assert_eq!(after_clear.selected_move_item_index, Some(target_idx));
    assert_eq!(
        session.to_save_bytes().expect("bytes after empty temp clear"),
        after_undo_bytes
    );

    // Redo restores the second quest edit, reparses cleanly, writes witness, and Undo restores 0-diff.
    assert!(session.apply_intent(UiIntent::Redo).ok);
    let redone_bytes = session.to_save_bytes().expect("redone bytes");
    assert!(EditorSession::from_bytes(&redone_bytes, "reparse-cycle180.d2s").is_ok());
    if let Some(dir) = std::env::var_os("ORTHO_CYCLE180_PROOF_DIR") {
        std::fs::create_dir_all(&dir).expect("create proof dir");
        std::fs::write(
            std::path::Path::new(&dir).join("01_forge_draft_noop_symmetry.d2s"),
            &redone_bytes,
        )
        .expect("write cycle 180 witness");
    }
    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert_eq!(
        session.to_save_bytes().expect("restored bytes after undo"),
        after_undo_bytes
    );
}

#[test]
fn active_forge_draft_blocks_move_quick_move_displacement_and_delete_symmetry() {
    let bytes =
        fixture_bytes("tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "TESTDRUID_Quest3_AnyaRescued.d2s")
        .expect("open TESTDRUID_Quest3_AnyaRescued");

    // Guarantee a 1x1 mover item for swap-displacement testing.
    let spawn = session.apply_intent(UiIntent::SpawnShopItem {
        catalog_id: "base:r01".to_string(),
        target_container: ShopSpawnTarget::SpawnAuto,
    });
    assert!(spawn.ok, "spawn r01 failed: {:?}", spawn.rejection);
    let mover_idx = spawn.session.unwrap().items.last().unwrap().index;

    let target = session
        .project()
        .items
        .into_iter()
        .find(|c| {
            c.index != mover_idx
                && c.edit_policy != d2r_core::projection::ItemEditPolicy::ImmutableCompact
                && matches!(c.container, ContainerKind::Inventory | ContainerKind::Stash)
        })
        .expect("editable item in Inventory or Stash");
    let baseline_bytes = session.to_save_bytes().expect("baseline bytes");

    assert!(
        session
            .apply_intent(UiIntent::OpenItemForgeDraft {
                item_index: target.index,
            })
            .ok
    );

    let move_err = session.apply_intent(UiIntent::MoveItem {
        item_index: target.index,
        target_container: ContainerKind::TempInventory,
        x: 0,
        y: 0,
    });
    assert!(!move_err.ok);
    assert_eq!(
        move_err.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("forge_draft_active_on_move_item")
    );

    let qmove_err = session.apply_intent(UiIntent::QuickMoveItem {
        item_index: target.index,
        target_container: ContainerKind::TempInventory,
    });
    assert!(!qmove_err.ok);
    assert_eq!(
        qmove_err.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("forge_draft_active_on_move_item")
    );

    let disp_err = session.apply_intent(UiIntent::MoveItem {
        item_index: mover_idx,
        target_container: target.container,
        x: target.x,
        y: target.y,
    });
    assert!(!disp_err.ok);
    assert_eq!(
        disp_err.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("forge_draft_active_on_displaced_item")
    );

    let del_err = session.apply_intent(UiIntent::DeleteItem {
        item_index: target.index,
    });
    assert!(!del_err.ok);
    assert_eq!(
        del_err.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("forge_draft_active_on_delete_item")
    );

    assert!(session.project().active_item_draft.is_some());
    assert_eq!(
        session.to_save_bytes().expect("bytes after blocked ops"),
        baseline_bytes
    );

    // Discard draft, move target to the opposite permanent container, verify reparse & Undo 0-diff.
    assert!(session.apply_intent(UiIntent::DiscardItemForgeDraft).ok);
    let dest = if target.container == ContainerKind::Inventory {
        ContainerKind::Stash
    } else {
        ContainerKind::Inventory
    };
    let moved = session.apply_intent(UiIntent::QuickMoveItem {
        item_index: target.index,
        target_container: dest,
    });
    assert!(moved.ok, "move after discard failed: {:?}", moved.rejection);
    let moved_bytes = session.to_save_bytes().expect("moved save bytes");
    let reparsed = EditorSession::from_bytes(&moved_bytes, "reparse-cycle181.d2s")
        .expect("reparse moved save")
        .project();
    assert!(reparsed
        .items
        .iter()
        .any(|c| c.index == target.index && c.container == dest));

    if let Some(dir) = std::env::var_os("ORTHO_CYCLE181_PROOF_DIR") {
        std::fs::create_dir_all(&dir).expect("create proof dir");
        std::fs::write(
            std::path::Path::new(&dir).join("01_forge_draft_move_delete_isolation.d2s"),
            &moved_bytes,
        )
        .expect("write cycle 181 witness");
    }

    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert_eq!(
        session.to_save_bytes().expect("restored bytes after undo"),
        baseline_bytes
    );
}

#[test]
fn clear_temp_inventory_blocks_active_forge_draft_and_noop_char_merc_intents_preserve_history() {
    let bytes =
        fixture_bytes("tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "TESTDRUID_Quest3_AnyaRescued.d2s")
        .expect("open TESTDRUID_Quest3_AnyaRescued");

    // Two real edits then one Undo so both can_undo and can_redo are true.
    let set_merc = session.apply_intent(UiIntent::SetMercLevel { level: 30 });
    assert!(set_merc.ok, "SetMercLevel(30) failed: {:?}", set_merc.rejection);
    let set_name = session.apply_intent(UiIntent::SetCharacterName {
        name: "CycleHero".to_string(),
    });
    assert!(set_name.ok, "SetCharacterName failed: {:?}", set_name.rejection);
    assert!(session.apply_intent(UiIntent::Undo).ok);

    let after_undo_bytes = session.to_save_bytes().expect("after undo bytes");
    let before_noop = session.project();
    assert!(before_noop.can_undo);
    assert!(before_noop.can_redo);

    // Exact no-ops must preserve undo/redo history and exact save bytes.
    let merc_noop = session.apply_intent(UiIntent::SetMercLevel { level: 30 });
    assert!(merc_noop.ok, "{:?}", merc_noop.rejection);
    let name_noop = session.apply_intent(UiIntent::SetCharacterName {
        name: format!("  {}  ", before_noop.char_name),
    });
    assert!(name_noop.ok, "{:?}", name_noop.rejection);
    let xp_noop = session.apply_intent(UiIntent::RestoreOriginalExperience);
    assert!(xp_noop.ok, "{:?}", xp_noop.rejection);

    let after_noops = session.project();
    assert_eq!(after_noops.can_undo, before_noop.can_undo);
    assert_eq!(after_noops.can_redo, before_noop.can_redo);
    assert_eq!(
        session.to_save_bytes().expect("bytes after noops"),
        after_undo_bytes
    );

    // Move an editable item into TempInventory and open a Forge draft on it.
    let target_idx = after_noops
        .items
        .into_iter()
        .find(|c| {
            c.edit_policy != d2r_core::projection::ItemEditPolicy::ImmutableCompact
                && matches!(c.container, ContainerKind::Inventory | ContainerKind::Stash)
        })
        .expect("editable item in Inventory or Stash")
        .index;
    let moved_temp = session.apply_intent(UiIntent::MoveItem {
        item_index: target_idx,
        target_container: ContainerKind::TempInventory,
        x: 0,
        y: 0,
    });
    assert!(moved_temp.ok, "move to temp failed: {:?}", moved_temp.rejection);
    assert!(
        session
            .apply_intent(UiIntent::OpenItemForgeDraft {
                item_index: target_idx,
            })
            .ok
    );
    let before_clear = session.project();

    // ClearTempInventory must reject atomically while a TempInventory item has an active draft.
    let clear_err = session.apply_intent(UiIntent::ClearTempInventory);
    assert!(!clear_err.ok);
    assert_eq!(
        clear_err.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("forge_draft_active_on_clear_temp_inventory")
    );
    let after_err = session.project();
    assert!(after_err.active_item_draft.is_some());
    assert!(after_err
        .items
        .iter()
        .any(|c| c.index == target_idx && c.container == ContainerKind::TempInventory));
    assert_eq!(after_err.can_undo, before_clear.can_undo);
    assert_eq!(after_err.can_redo, before_clear.can_redo);

    // Discarding the draft unblocks ClearTempInventory; verify reparse & witness & Undo 0-diff.
    assert!(session.apply_intent(UiIntent::DiscardItemForgeDraft).ok);
    let cleared = session.apply_intent(UiIntent::ClearTempInventory);
    assert!(cleared.ok, "clear temp after discard failed: {:?}", cleared.rejection);
    let cleared_view = cleared.session.unwrap();
    assert!(cleared_view
        .items
        .iter()
        .all(|c| c.container != ContainerKind::TempInventory));

    let cleared_bytes = session.to_save_bytes().expect("cleared save bytes");
    assert!(EditorSession::from_bytes(&cleared_bytes, "reparse-cycle182.d2s").is_ok());

    if let Some(dir) = std::env::var_os("ORTHO_CYCLE182_PROOF_DIR") {
        std::fs::create_dir_all(&dir).expect("create proof dir");
        std::fs::write(
            std::path::Path::new(&dir).join("01_clear_temp_draft_and_noop_symmetry.d2s"),
            &cleared_bytes,
        )
        .expect("write cycle 182 witness");
    }

    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert_eq!(
        session.to_save_bytes().expect("restored bytes after two undos"),
        after_undo_bytes
    );
}

#[test]
fn merc_switch_blocks_active_forge_draft_and_noop_xp_quest_status_preserve_history() {
    let bytes =
        fixture_bytes("tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "TESTDRUID_Quest3_AnyaRescued.d2s")
        .expect("open TESTDRUID_Quest3_AnyaRescued");

    // Two real edits then one Undo so both can_undo and can_redo are true.
    assert!(
        session
            .apply_intent(UiIntent::SetMercLevel { level: 30 })
            .ok
    );
    assert!(
        session
            .apply_intent(UiIntent::ToggleQuest {
                difficulty: DifficultyMode::Normal,
                key: "a1q1".to_string(),
            })
            .ok
    );
    assert!(session.apply_intent(UiIntent::Undo).ok);

    let after_undo_bytes = session.to_save_bytes().expect("after undo bytes");
    let before_noop = session.project();
    assert!(before_noop.can_undo);
    assert!(before_noop.can_redo);

    let a1q1_status = before_noop
        .progression
        .normal_quest_states
        .iter()
        .find(|q| q.key == "a1q1")
        .expect("normal a1q1 quest state")
        .status;

    // Exact no-ops must preserve undo/redo history and exact save bytes.
    let xp_noop = session.apply_intent(UiIntent::SetCharacterExperience {
        experience: before_noop.experience,
    });
    assert!(xp_noop.ok, "{:?}", xp_noop.rejection);
    let q_noop = session.apply_intent(UiIntent::SetQuestSemanticStatus {
        difficulty: DifficultyMode::Normal,
        key: "a1q1".to_string(),
        status: a1q1_status,
    });
    assert!(q_noop.ok, "{:?}", q_noop.rejection);

    let after_noops = session.project();
    assert_eq!(after_noops.can_undo, before_noop.can_undo);
    assert_eq!(after_noops.can_redo, before_noop.can_redo);
    assert_eq!(
        session.to_save_bytes().expect("bytes after xp/quest noops"),
        after_undo_bytes
    );

    // Ensure the active mercenary has an equipped item (check both merc_items and items).
    let merc_item_idx = if let Some(card) = after_noops
        .merc_items
        .iter()
        .chain(after_noops.items.iter())
        .find(|c| c.container == ContainerKind::MercEquipment)
    {
        card.index
    } else {
        let spawn = session.apply_intent(UiIntent::SpawnShopItem {
            catalog_id: "base:cap".to_string(),
            target_container: ShopSpawnTarget::SpawnAuto,
        });
        assert!(spawn.ok, "spawn cap failed: {:?}", spawn.rejection);
        let idx = spawn.session.unwrap().items.last().unwrap().index;
        let equip = session.apply_intent(UiIntent::MoveItem {
            item_index: idx,
            target_container: ContainerKind::MercEquipment,
            x: 1,
            y: 0,
        });
        assert!(equip.ok, "equip cap on merc failed: {:?}", equip.rejection);
        idx
    };
    let merc_baseline_bytes = session.to_save_bytes().expect("merc baseline bytes");
    let current_act = session.project().merc.act_index;
    let other_act = if current_act == 2 { 1 } else { 2 };
    let other_subtype = i32::from(
        d2r_core::data::merc_subtypes::merc_subtypes_for_act(other_act)[0].subtype_id,
    );

    // Opening a Forge draft on a MercEquipment item must block act switch & cross-act subtype switch.
    assert!(
        session
            .apply_intent(UiIntent::OpenItemForgeDraft {
                item_index: merc_item_idx,
            })
            .ok
    );
    let act_err = session.apply_intent(UiIntent::SelectMercAct {
        act_index: other_act,
    });
    assert!(!act_err.ok);
    assert_eq!(
        act_err.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("forge_draft_active_on_merc_switch")
    );
    let sub_err = session.apply_intent(UiIntent::SelectMercSubtype {
        act_index: other_act,
        subtype_id: other_subtype,
    });
    assert!(!sub_err.ok);
    assert_eq!(
        sub_err.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("forge_draft_active_on_merc_switch")
    );
    let after_reject = session.project();
    assert!(after_reject.active_item_draft.is_some());
    assert!(after_reject
        .merc_items
        .iter()
        .chain(after_reject.items.iter())
        .any(|c| c.index == merc_item_idx && c.container == ContainerKind::MercEquipment));
    assert_eq!(
        session.to_save_bytes().expect("bytes after merc switch rejects"),
        merc_baseline_bytes
    );

    // Discard draft, switch act (staging old merc gear), equip a helm on the new merc,
    // and verify RestoreReplacedMerc also blocks while the new merc's item has an active draft.
    assert!(session.apply_intent(UiIntent::DiscardItemForgeDraft).ok);
    let switched = session.apply_intent(UiIntent::SelectMercAct {
        act_index: other_act,
    });
    assert!(switched.ok, "switch merc act failed: {:?}", switched.rejection);
    let spawn2 = session.apply_intent(UiIntent::SpawnShopItem {
        catalog_id: "base:cap".to_string(),
        target_container: ShopSpawnTarget::SpawnAuto,
    });
    assert!(spawn2.ok, "spawn second cap failed: {:?}", spawn2.rejection);
    let merc2_item_idx = spawn2.session.unwrap().items.last().unwrap().index;
    let equip2 = session.apply_intent(UiIntent::MoveItem {
        item_index: merc2_item_idx,
        target_container: ContainerKind::MercEquipment,
        x: 1,
        y: 0,
    });
    assert!(equip2.ok, "equip second cap failed: {:?}", equip2.rejection);
    assert!(
        session
            .apply_intent(UiIntent::OpenItemForgeDraft {
                item_index: merc2_item_idx,
            })
            .ok
    );
    let restore_err = session.apply_intent(UiIntent::RestoreReplacedMerc);
    assert!(!restore_err.ok);
    assert_eq!(
        restore_err.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("forge_draft_active_on_merc_switch")
    );

    // Discard draft and Undo back to merc_baseline_bytes (0-diff, no MercReplaced staging).
    assert!(session.apply_intent(UiIntent::DiscardItemForgeDraft).ok);
    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert!(session.apply_intent(UiIntent::Undo).ok);
    let restored_bytes = session.to_save_bytes().expect("restored merc baseline bytes");
    assert_eq!(restored_bytes, merc_baseline_bytes);
    assert!(EditorSession::from_bytes(&restored_bytes, "reparse-cycle183.d2s").is_ok());

    if let Some(dir) = std::env::var_os("ORTHO_CYCLE183_PROOF_DIR") {
        std::fs::create_dir_all(&dir).expect("create proof dir");
        std::fs::write(
            std::path::Path::new(&dir).join("01_merc_switch_draft_and_noop_symmetry.d2s"),
            &restored_bytes,
        )
        .expect("write cycle 183 witness");
    }
}

#[test]
fn noop_reset_stats_skills_sync_and_same_cell_move_preserve_history_symmetry() {
    let bytes =
        fixture_bytes("tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "TESTDRUID_Quest3_AnyaRescued.d2s")
        .expect("open TESTDRUID_Quest3_AnyaRescued");

    // Put stats at class base, unspent points synced to rules, all skills at 0,
    // then make one more real edit and Undo it so both can_undo and can_redo are true.
    assert!(session.apply_intent(UiIntent::ResetStats).ok);
    assert!(session.apply_intent(UiIntent::SyncStatPointsToRules).ok);
    assert!(session.apply_intent(UiIntent::ResetSkills).ok);
    assert!(session.apply_intent(UiIntent::SetMercLevel { level: 30 }).ok);
    assert!(session.apply_intent(UiIntent::Undo).ok);

    let baseline_bytes = session.to_save_bytes().expect("baseline bytes");
    let before = session.project();
    assert!(before.can_undo);
    assert!(before.can_redo);

    let card = before
        .items
        .iter()
        .find(|c| {
            c.edit_policy != d2r_core::projection::ItemEditPolicy::ImmutableCompact
                && matches!(c.container, ContainerKind::Inventory | ContainerKind::Stash)
        })
        .expect("editable item in Inventory or Stash")
        .clone();

    assert!(
        session
            .apply_intent(UiIntent::SelectItemForMove {
                item_index: Some(card.index),
            })
            .ok
    );

    // Apply all 4 exact no-ops.
    assert!(session.apply_intent(UiIntent::ResetStats).ok);
    assert!(session.apply_intent(UiIntent::SyncStatPointsToRules).ok);
    assert!(session.apply_intent(UiIntent::ResetSkills).ok);
    let drop_in_place = session.apply_intent(UiIntent::MoveItem {
        item_index: card.index,
        target_container: card.container,
        x: card.x,
        y: card.y,
    });
    assert!(drop_in_place.ok, "{:?}", drop_in_place.rejection);

    let after_noops = drop_in_place.session.unwrap();
    assert_eq!(after_noops.can_undo, before.can_undo);
    assert_eq!(after_noops.can_redo, before.can_redo);
    assert_eq!(after_noops.selected_move_item_index, None);
    assert_eq!(
        session.to_save_bytes().expect("bytes after noops"),
        baseline_bytes
    );

    // Draft guard must take precedence over same-cell no-op.
    assert!(
        session
            .apply_intent(UiIntent::OpenItemForgeDraft {
                item_index: card.index,
            })
            .ok
    );
    let draft_move_err = session.apply_intent(UiIntent::MoveItem {
        item_index: card.index,
        target_container: card.container,
        x: card.x,
        y: card.y,
    });
    assert!(!draft_move_err.ok);
    assert_eq!(
        draft_move_err.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("forge_draft_active_on_move_item")
    );
    assert!(session.apply_intent(UiIntent::DiscardItemForgeDraft).ok);

    // Redo re-applies SetMercLevel(30), reparses cleanly, writes witness, and Undo restores 0-diff.
    assert!(session.apply_intent(UiIntent::Redo).ok);
    let redone_bytes = session.to_save_bytes().expect("redone bytes");
    assert!(EditorSession::from_bytes(&redone_bytes, "reparse-cycle184.d2s").is_ok());

    if let Some(dir) = std::env::var_os("ORTHO_CYCLE184_PROOF_DIR") {
        std::fs::create_dir_all(&dir).expect("create proof dir");
        std::fs::write(
            std::path::Path::new(&dir).join("01_noop_reset_sync_move_symmetry.d2s"),
            &redone_bytes,
        )
        .expect("write cycle 184 witness");
    }

    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert_eq!(
        session.to_save_bytes().expect("restored bytes after undo"),
        baseline_bytes
    );
}

#[test]
fn noop_char_field_quick_move_and_set_sockets_preserve_history_and_raw_bits_symmetry() {
    let bytes =
        fixture_bytes("tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "TESTDRUID_Quest3_AnyaRescued.d2s")
        .expect("open TESTDRUID_Quest3_AnyaRescued");

    // Two real edits then Undo once so both can_undo and can_redo are true.
    assert!(session.apply_intent(UiIntent::SetMercLevel { level: 30 }).ok);
    assert!(
        session
            .apply_intent(UiIntent::ToggleQuest {
                difficulty: DifficultyMode::Normal,
                key: "a1q1".to_string(),
            })
            .ok
    );
    assert!(session.apply_intent(UiIntent::Undo).ok);

    let baseline_bytes = session.to_save_bytes().expect("baseline bytes");
    let before = session.project();
    assert!(before.can_undo);
    assert!(before.can_redo);

    // 1. Exact no-op SetCharacterField calls must preserve history and bytes.
    for (field, value) in [
        (CharacterField::Level, before.char_level),
        (CharacterField::Strength, before.stats.strength_base),
        (CharacterField::GoldCharacter, before.stats.gold_inventory),
    ] {
        let env = session.apply_intent(UiIntent::SetCharacterField { field, value });
        assert!(env.ok, "noop {field:?}={value} failed: {:?}", env.rejection);
    }
    // Legit StatPoints lock must take precedence over no-op equality.
    let locked_stat_pts = session.apply_intent(UiIntent::SetCharacterField {
        field: CharacterField::StatPoints,
        value: before.stats.unspent_stat_points,
    });
    assert!(!locked_stat_pts.ok);
    assert_eq!(
        locked_stat_pts.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("stat_points_locked_in_legit_mode")
    );

    // 2. Same-container held QuickMoveItem no-op and active draft precedence.
    let move_card = before
        .items
        .iter()
        .find(|c| {
            c.edit_policy != d2r_core::projection::ItemEditPolicy::ImmutableCompact
                && matches!(c.container, ContainerKind::Inventory | ContainerKind::Stash)
        })
        .expect("editable item in Inventory or Stash")
        .clone();
    assert!(
        session
            .apply_intent(UiIntent::SelectItemForMove {
                item_index: Some(move_card.index),
            })
            .ok
    );
    let qmove_noop = session.apply_intent(UiIntent::QuickMoveItem {
        item_index: move_card.index,
        target_container: move_card.container,
    });
    assert!(qmove_noop.ok, "{:?}", qmove_noop.rejection);
    let after_qmove = qmove_noop.session.unwrap();
    assert_eq!(after_qmove.selected_move_item_index, None);
    assert_eq!(after_qmove.can_undo, before.can_undo);
    assert_eq!(after_qmove.can_redo, before.can_redo);

    assert!(
        session
            .apply_intent(UiIntent::OpenItemForgeDraft {
                item_index: move_card.index,
            })
            .ok
    );
    assert!(
        session
            .apply_intent(UiIntent::SelectItemForMove {
                item_index: Some(move_card.index),
            })
            .ok
    );
    let qmove_draft_err = session.apply_intent(UiIntent::QuickMoveItem {
        item_index: move_card.index,
        target_container: move_card.container,
    });
    assert!(!qmove_draft_err.ok);
    assert_eq!(
        qmove_draft_err.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("forge_draft_active_on_move_item")
    );
    assert!(session.apply_intent(UiIntent::DiscardItemForgeDraft).ok);
    assert!(
        session
            .apply_intent(UiIntent::SelectItemForMove { item_index: None })
            .ok
    );

    // 3. Exact no-op SetItemSockets preserves history and exact raw bytes.
    let sock_card = before
        .items
        .iter()
        .find(|c| {
            c.max_sockets > 0
                && c.is_identified
                && c.quality != ItemQualityKind::QualityRuneword
                && c.edit_policy != d2r_core::projection::ItemEditPolicy::ImmutableCompact
                && !matches!(c.container, ContainerKind::Cursor | ContainerKind::MercReplaced)
        })
        .expect("identified socketable non-runeword item")
        .clone();
    let sock_noop = session.apply_intent(UiIntent::SetItemSockets {
        item_index: sock_card.index,
        sockets: sock_card.socket_count,
    });
    assert!(sock_noop.ok, "{:?}", sock_noop.rejection);
    let after_sock = sock_noop.session.unwrap();
    assert_eq!(after_sock.can_undo, before.can_undo);
    assert_eq!(after_sock.can_redo, before.can_redo);
    assert_eq!(
        session.to_save_bytes().expect("bytes after noops"),
        baseline_bytes
    );

    // 4. Redo re-applies second edit, reparses cleanly, writes witness, and Undo restores 0-diff.
    assert!(session.apply_intent(UiIntent::Redo).ok);
    let redone_bytes = session.to_save_bytes().expect("redone bytes");
    assert!(EditorSession::from_bytes(&redone_bytes, "reparse-cycle185.d2s").is_ok());

    if let Some(dir) = std::env::var_os("ORTHO_CYCLE185_PROOF_DIR") {
        std::fs::create_dir_all(&dir).expect("create proof dir");
        std::fs::write(
            std::path::Path::new(&dir).join("01_noop_field_qmove_sockets_symmetry.d2s"),
            &redone_bytes,
        )
        .expect("write cycle 185 witness");
    }

    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert_eq!(
        session.to_save_bytes().expect("restored bytes after undo"),
        baseline_bytes
    );
}

#[test]
fn noop_set_item_identified_and_progression_batches_preserve_history_and_raw_bits_symmetry() {
    let bytes =
        fixture_bytes("tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "TESTDRUID_Quest3_AnyaRescued.d2s")
        .expect("open TESTDRUID_Quest3_AnyaRescued");

    assert!(
        session
            .apply_intent(UiIntent::SelectWaypointMode {
                mode: EditMode::Free,
            })
            .ok
    );
    assert!(
        session
            .apply_intent(UiIntent::SetAllDiffQuests { completed: true })
            .ok
    );
    assert!(
        session
            .apply_intent(UiIntent::SetAllDiffWaypoints { active: true })
            .ok
    );
    assert!(session.apply_intent(UiIntent::SetMercLevel { level: 30 }).ok);
    assert!(session.apply_intent(UiIntent::Undo).ok);

    let baseline_bytes = session.to_save_bytes().expect("baseline bytes");
    let before = session.project();
    assert!(before.can_undo);
    assert!(before.can_redo);

    let stored_item = before
        .items
        .iter()
        .find(|c| {
            matches!(
                c.container,
                ContainerKind::Inventory
                    | ContainerKind::Stash
                    | ContainerKind::Cube
                    | ContainerKind::TempInventory
            ) && c.is_identified
                && c.edit_policy != d2r_core::projection::ItemEditPolicy::ImmutableCompact
        })
        .expect("stored identified editable item")
        .clone();

    // All 5 exact no-ops must preserve undo/redo history and exact raw save bytes.
    for intent in [
        UiIntent::SetAllDiffQuests { completed: true },
        UiIntent::SetQuestsBatch {
            difficulty: DifficultyMode::Normal,
            keys: vec!["a1q1".to_string(), "a1q2".to_string()],
            completed: true,
        },
        UiIntent::SetAllDiffWaypoints { active: true },
        UiIntent::SetWaypointsBatch {
            difficulty: DifficultyMode::Normal,
            bits: vec![0, 1, 2],
            active: true,
        },
        UiIntent::SetItemIdentified {
            item_index: stored_item.index,
            is_identified: true,
            lossy: false,
        },
    ] {
        let env = session.apply_intent(intent);
        assert!(env.ok, "noop failed: {:?}", env.rejection);
        let view = env.session.unwrap();
        assert_eq!(view.can_undo, before.can_undo);
        assert_eq!(view.can_redo, before.can_redo);
    }
    assert_eq!(
        session.to_save_bytes().expect("bytes after 5 noops"),
        baseline_bytes
    );

    // Rejection precedence must still fire for invalid quest keys and waypoint bits.
    let bad_quest = session.apply_intent(UiIntent::SetQuestsBatch {
        difficulty: DifficultyMode::Normal,
        keys: vec!["a9q9".to_string()],
        completed: true,
    });
    assert!(!bad_quest.ok);
    assert_eq!(
        bad_quest.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("unknown_quest_batch")
    );
    let bad_wp = session.apply_intent(UiIntent::SetWaypointsBatch {
        difficulty: DifficultyMode::Normal,
        bits: vec![99],
        active: true,
    });
    assert!(!bad_wp.ok);
    assert_eq!(
        bad_wp.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("waypoint_bit_out_of_range")
    );

    // Redo re-applies SetMercLevel(30), reparses cleanly, writes witness, and Undo restores 0-diff.
    assert!(session.apply_intent(UiIntent::Redo).ok);
    let redone_bytes = session.to_save_bytes().expect("redone bytes");
    assert!(EditorSession::from_bytes(&redone_bytes, "reparse-cycle186.d2s").is_ok());

    if let Some(dir) = std::env::var_os("ORTHO_CYCLE186_PROOF_DIR") {
        std::fs::create_dir_all(&dir).expect("create proof dir");
        std::fs::write(
            std::path::Path::new(&dir).join("01_noop_identified_and_progression_symmetry.d2s"),
            &redone_bytes,
        )
        .expect("write cycle 186 witness");
    }

    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert_eq!(
        session.to_save_bytes().expect("restored bytes after undo"),
        baseline_bytes
    );
}

#[test]
fn noop_item_forge_base_and_property_edits_preserve_history_draft_and_raw_bits_symmetry() {
    use d2r_core::projection::{ItemEditPolicy, ItemPropertyEdit};

    let bytes =
        fixture_bytes("tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s");
    let mut session = EditorSession::from_bytes(&bytes, "TESTDRUID_Quest3_AnyaRescued.d2s")
        .expect("open TESTDRUID_Quest3_AnyaRescued");

    // Establish both undo and redo availability before baseline capture.
    assert!(session.apply_intent(UiIntent::SetMercLevel { level: 29 }).ok);
    assert!(session.apply_intent(UiIntent::SetMercLevel { level: 30 }).ok);
    assert!(session.apply_intent(UiIntent::Undo).ok);

    let initial_view = session.project();
    let is_editable_identified = |c: &d2r_core::projection::ItemCardView| {
        c.is_identified
            && c.edit_policy == ItemEditPolicy::Editable
            && !matches!(
                c.container,
                ContainerKind::Cursor | ContainerKind::MercReplaced
            )
    };

    let base_item = initial_view
        .items
        .iter()
        .find(|c| {
            is_editable_identified(c)
                && c.defense.is_some()
                && c.detailed_properties.iter().any(|p| {
                    p.param_bits == 0
                        && p.stat_id != 17
                        && p.stat_id != 18
                        && p.stat_id != 511
                        && p.value >= p.min_value
                        && p.value <= p.max_value
                        && p.affix_source.is_none()
                })
        })
        .or_else(|| {
            initial_view.items.iter().find(|c| {
                is_editable_identified(c)
                    && (c.defense.is_some() || c.max_durability.is_some())
                    && c.detailed_properties.iter().any(|p| {
                        p.param_bits == 0
                            && p.stat_id != 17
                            && p.stat_id != 18
                            && p.stat_id != 511
                            && p.value >= p.min_value
                            && p.value <= p.max_value
                    })
            })
        })
        .expect("identified editable item with base field and non-param property")
        .clone();

    let non_param_prop = base_item
        .detailed_properties
        .iter()
        .find(|p| {
            p.param_bits == 0
                && p.stat_id != 17
                && p.stat_id != 18
                && p.stat_id != 511
                && p.value >= p.min_value
                && p.value <= p.max_value
                && p.affix_source.is_none()
        })
        .or_else(|| {
            base_item.detailed_properties.iter().find(|p| {
                p.param_bits == 0
                    && p.stat_id != 17
                    && p.stat_id != 18
                    && p.stat_id != 511
                    && p.value >= p.min_value
                    && p.value <= p.max_value
            })
        })
        .expect("writable non-param property")
        .clone();

    let natural_param_target = initial_view.items.iter().find_map(|c| {
        if !is_editable_identified(c) {
            return None;
        }
        c.detailed_properties.iter().find_map(|p| {
            let count = c
                .detailed_properties
                .iter()
                .filter(|other| other.stat_id == p.stat_id)
                .count();
            if p.param_bits > 0
                && p.stat_id != 511
                && count == 1
                && p.value >= p.min_value
                && p.value <= p.max_value
            {
                Some((c.index, p.stat_id, p.param))
            } else {
                None
            }
        })
    });

    let (param_item_index, param_stat_id, param_value) = if let Some(found) = natural_param_target
    {
        found
    } else {
        // Fallback: attach a single-skill property (stat 107) before baseline capture.
        let env = session.apply_intent(UiIntent::AddItemProperty {
            item_index: base_item.index,
            stat_id: 107,
            value: 1,
            param: 221,
        });
        assert!(env.ok, "add fallback param stat failed: {:?}", env.rejection);
        assert!(session.apply_intent(UiIntent::SetMercLevel { level: 30 }).ok);
        assert!(session.apply_intent(UiIntent::Undo).ok);
        (base_item.index, 107, 221)
    };

    let baseline_bytes = session.to_save_bytes().expect("baseline bytes");
    let before = session.project();
    assert!(before.can_undo);
    assert!(before.can_redo);

    // 1. Direct session exact no-ops preserve undo/redo and exact raw save bytes.
    for intent in [
        UiIntent::MutateItemBase {
            item_index: base_item.index,
            defense: None,
            current_durability: None,
            max_durability: None,
            quantity: None,
            is_ethereal: None,
        },
        UiIntent::MutateItemBase {
            item_index: base_item.index,
            defense: base_item.defense,
            current_durability: base_item.current_durability,
            max_durability: base_item.max_durability,
            quantity: base_item.quantity,
            is_ethereal: Some(base_item.is_ethereal),
        },
        UiIntent::MutateItemProperty {
            item_index: base_item.index,
            stat_id: non_param_prop.stat_id,
            delta: 0,
        },
        UiIntent::SetItemPropertyParam {
            item_index: param_item_index,
            stat_id: param_stat_id,
            param: param_value,
        },
        UiIntent::EditItemProperty {
            item_index: param_item_index,
            stat_id: param_stat_id,
            param: param_value,
            edit: ItemPropertyEdit::AdjustPropertyValue { delta: 0 },
        },
        UiIntent::EditItemProperty {
            item_index: param_item_index,
            stat_id: param_stat_id,
            param: param_value,
            edit: ItemPropertyEdit::ChangePropertyParam {
                new_param: param_value,
            },
        },
    ] {
        let env = session.apply_intent(intent);
        assert!(env.ok, "direct noop failed: {:?}", env.rejection);
        let view = env.session.unwrap();
        assert_eq!(view.can_undo, before.can_undo);
        assert_eq!(view.can_redo, before.can_redo);
    }
    assert_eq!(
        session.to_save_bytes().expect("bytes after direct noops"),
        baseline_bytes
    );

    // 2. Active Item Forge draft exact no-ops keep draft clean and preserve outer history/bytes.
    assert!(
        session
            .apply_intent(UiIntent::OpenItemForgeDraft {
                item_index: base_item.index,
            })
            .ok
    );
    for intent in [
        UiIntent::MutateItemBase {
            item_index: base_item.index,
            defense: base_item.defense,
            current_durability: base_item.current_durability,
            max_durability: base_item.max_durability,
            quantity: base_item.quantity,
            is_ethereal: Some(base_item.is_ethereal),
        },
        UiIntent::MutateItemProperty {
            item_index: base_item.index,
            stat_id: non_param_prop.stat_id,
            delta: 0,
        },
    ] {
        let env = session.apply_intent(intent);
        assert!(env.ok, "draft noop on base_item failed: {:?}", env.rejection);
        let draft = env
            .session
            .unwrap()
            .active_item_draft
            .expect("draft still open");
        assert!(!draft.dirty);
        assert!(!draft.can_undo);
    }
    let applied = session.apply_intent(UiIntent::ApplyItemForgeDraft);
    assert!(applied.ok, "apply clean draft failed: {:?}", applied.rejection);
    let after_base_draft = applied.session.unwrap();
    assert!(after_base_draft.active_item_draft.is_none());
    assert_eq!(after_base_draft.can_undo, before.can_undo);
    assert_eq!(after_base_draft.can_redo, before.can_redo);

    assert!(
        session
            .apply_intent(UiIntent::OpenItemForgeDraft {
                item_index: param_item_index,
            })
            .ok
    );
    for intent in [
        UiIntent::SetItemPropertyParam {
            item_index: param_item_index,
            stat_id: param_stat_id,
            param: param_value,
        },
        UiIntent::EditItemProperty {
            item_index: param_item_index,
            stat_id: param_stat_id,
            param: param_value,
            edit: ItemPropertyEdit::AdjustPropertyValue { delta: 0 },
        },
        UiIntent::EditItemProperty {
            item_index: param_item_index,
            stat_id: param_stat_id,
            param: param_value,
            edit: ItemPropertyEdit::ChangePropertyParam {
                new_param: param_value,
            },
        },
    ] {
        let env = session.apply_intent(intent);
        assert!(env.ok, "draft noop on param_item failed: {:?}", env.rejection);
        let draft = env
            .session
            .unwrap()
            .active_item_draft
            .expect("param draft still open");
        assert!(!draft.dirty);
        assert!(!draft.can_undo);
    }
    let applied_param = session.apply_intent(UiIntent::ApplyItemForgeDraft);
    assert!(
        applied_param.ok,
        "apply clean param draft failed: {:?}",
        applied_param.rejection
    );
    assert_eq!(
        session.to_save_bytes().expect("bytes after draft noops"),
        baseline_bytes
    );

    // 3. Rejection precedence negative controls must still reject.
    if base_item.defense.is_some() {
        let bad_def = session.apply_intent(UiIntent::MutateItemBase {
            item_index: base_item.index,
            defense: Some(-1),
            current_durability: None,
            max_durability: None,
            quantity: None,
            is_ethereal: None,
        });
        assert!(!bad_def.ok);
        assert_eq!(
            bad_def.rejection.as_ref().map(|r| r.raw_code.as_str()),
            Some("defense_out_of_range")
        );
    }
    let missing_stat_id = [127i32, 99, 93, 105]
        .into_iter()
        .find(|sid| !base_item.detailed_properties.iter().any(|p| p.stat_id == *sid))
        .expect("missing stat id");
    let bad_prop = session.apply_intent(UiIntent::MutateItemProperty {
        item_index: base_item.index,
        stat_id: missing_stat_id,
        delta: 0,
    });
    assert!(!bad_prop.ok);
    assert_eq!(
        bad_prop.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("stat_not_found_on_item")
    );
    let bad_param = session.apply_intent(UiIntent::SetItemPropertyParam {
        item_index: base_item.index,
        stat_id: non_param_prop.stat_id,
        param: 0,
    });
    assert!(!bad_param.ok);
    assert_eq!(
        bad_param.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("stat_param_not_applicable")
    );

    // 4. Redo re-applies SetMercLevel(30), reparses cleanly, writes witness, and Undo restores 0-diff.
    assert!(session.apply_intent(UiIntent::Redo).ok);
    let redone_bytes = session.to_save_bytes().expect("redone bytes");
    assert!(EditorSession::from_bytes(&redone_bytes, "reparse-cycle187.d2s").is_ok());

    if let Some(dir) = std::env::var_os("ORTHO_CYCLE187_PROOF_DIR") {
        std::fs::create_dir_all(&dir).expect("create proof dir");
        std::fs::write(
            std::path::Path::new(&dir).join("01_noop_forge_base_and_prop_symmetry.d2s"),
            &redone_bytes,
        )
        .expect("write cycle 187 witness");
    }

    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert_eq!(
        session.to_save_bytes().expect("restored bytes after undo"),
        baseline_bytes
    );
}

#[test]
fn weapon_swap_slots_11_12_roundtrip_and_parse_distinct_labels() {
    use d2r_core::domain::item::HuffmanTree;
    use d2r_core::domain::item::stream::{ItemContainer, ItemStreamDialect, PlayerItemStream};

    let bytes = fixture_bytes(
        "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Start_NightmareEntered.d2s",
    );
    let mut session =
        EditorSession::from_bytes(&bytes, "TESTDRUID_Start_NightmareEntered.d2s")
            .expect("parse fixture");
    let initial = session.project();
    assert_eq!(initial.active_weapon_set, 1);

    let weapon1 = initial
        .items
        .iter()
        .find(|it| {
            it.container == ContainerKind::Equipment && it.slot_label.as_deref() == Some("Weapon1")
        })
        .expect("find equipped Weapon1")
        .clone();
    let weapon2 = initial
        .items
        .iter()
        .find(|it| {
            it.container == ContainerKind::Equipment && it.slot_label.as_deref() == Some("Weapon2")
        })
        .expect("find equipped Weapon2")
        .clone();

    let move_w1 = session.apply_intent(UiIntent::MoveItem {
        item_index: weapon1.index,
        target_container: ContainerKind::Equipment,
        x: 11,
        y: 0,
    });
    assert!(move_w1.ok, "Move Weapon1 to Weapon1Swap failed: {:?}", move_w1.rejection);

    let move_w2 = session.apply_intent(UiIntent::MoveItem {
        item_index: weapon2.index,
        target_container: ContainerKind::Equipment,
        x: 12,
        y: 0,
    });
    assert!(move_w2.ok, "Move Weapon2 to Weapon2Swap failed: {:?}", move_w2.rejection);

    let mut exported = session.to_save_bytes().expect("export save with swap weapons");

    // Verify raw D2R v3 stream placement keeps swap slots distinct.
    let stream =
        PlayerItemStream::read(&exported, &HuffmanTree::new()).expect("re-parse exported stream");
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);

    let stream_w1_swap = stream
        .items
        .iter()
        .find(|it| it.location == 11)
        .expect("find location 11 item in re-parsed stream");
    assert_eq!(stream_w1_swap.code.trim(), weapon1.code.trim());
    let placed_w1_swap = stream.placement(stream_w1_swap);
    assert_eq!(placed_w1_swap.container, ItemContainer::Equipment);
    assert_eq!(placed_w1_swap.equipment_slot, Some("Weapon1Swap"));

    let stream_w2_swap = stream
        .items
        .iter()
        .find(|it| it.location == 12)
        .expect("find location 12 item in re-parsed stream");
    assert_eq!(stream_w2_swap.code.trim(), weapon2.code.trim());
    let placed_w2_swap = stream.placement(stream_w2_swap);
    assert_eq!(placed_w2_swap.container, ItemContainer::Equipment);
    assert_eq!(placed_w2_swap.equipment_slot, Some("Weapon2Swap"));

    // Verify EditorSession projection preserves Weapon1Swap / Weapon2Swap labels.
    let reloaded = EditorSession::from_bytes(&exported, "reloaded-swap.d2s")
        .expect("reload session with swap weapons");
    let reloaded_view = reloaded.project();
    assert_eq!(reloaded_view.active_weapon_set, 1);

    let w1_swap_cards: Vec<_> = reloaded_view
        .items
        .iter()
        .filter(|it| {
            it.container == ContainerKind::Equipment
                && it.slot_label.as_deref() == Some("Weapon1Swap")
        })
        .collect();
    let w2_swap_cards: Vec<_> = reloaded_view
        .items
        .iter()
        .filter(|it| {
            it.container == ContainerKind::Equipment
                && it.slot_label.as_deref() == Some("Weapon2Swap")
        })
        .collect();
    assert_eq!(w1_swap_cards.len(), 1);
    assert_eq!(w2_swap_cards.len(), 1);
    assert_eq!(w1_swap_cards[0].code.trim(), weapon1.code.trim());
    assert_eq!(w2_swap_cards[0].code.trim(), weapon2.code.trim());
    assert!(
        !reloaded_view.items.iter().any(|it| {
            it.container == ContainerKind::Equipment
                && matches!(it.slot_label.as_deref(), Some("Weapon1") | Some("Weapon2"))
        }),
        "Swap weapons must not collapse into Weapon1/Weapon2"
    );

    // Verify active_weapon=1 maps physical inactive slots 11/12 to logical Set I
    // and maps logical Set II moves (x=11) back to physical active-hand slot 4.
    exported[16..20].copy_from_slice(&1u32.to_le_bytes());
    let mut reloaded_set2 = EditorSession::from_bytes(&exported, "reloaded-swap-set2.d2s")
        .expect("reload session with active_weapon=1");
    let set2_view = reloaded_set2.project();
    assert_eq!(set2_view.active_weapon_set, 2);

    let logical_w1 = set2_view
        .items
        .iter()
        .find(|it| {
            it.container == ContainerKind::Equipment && it.slot_label.as_deref() == Some("Weapon1")
        })
        .expect("physical loc 11 should project as logical Weapon1 when active_weapon=1")
        .clone();
    let logical_w2 = set2_view
        .items
        .iter()
        .find(|it| {
            it.container == ContainerKind::Equipment && it.slot_label.as_deref() == Some("Weapon2")
        })
        .expect("physical loc 12 should project as logical Weapon2 when active_weapon=1")
        .clone();
    assert_eq!(logical_w1.code.trim(), weapon1.code.trim());
    assert_eq!(logical_w2.code.trim(), weapon2.code.trim());

    let move_to_active_set2 = reloaded_set2.apply_intent(UiIntent::MoveItem {
        item_index: logical_w1.index,
        target_container: ContainerKind::Equipment,
        x: 11,
        y: 0,
    });
    assert!(
        move_to_active_set2.ok,
        "Move logical Weapon1 to logical Weapon1Swap failed: {:?}",
        move_to_active_set2.rejection
    );

    let exported_active_set2 = reloaded_set2
        .to_save_bytes()
        .expect("export save after moving to logical Weapon1Swap on active_weapon=1 save");
    let stream_active_set2 = PlayerItemStream::read(&exported_active_set2, &HuffmanTree::new())
        .expect("re-parse exported active_weapon=1 stream");
    let phys_active_item = stream_active_set2
        .items
        .iter()
        .find(|it| it.code.trim() == weapon1.code.trim() && it.mode == 1)
        .expect("find moved weapon in re-parsed stream");
    assert_eq!(
        phys_active_item.location, 4,
        "Logical Weapon1Swap on an active_weapon=1 save must serialize to physical active-hand slot 4"
    );

    let reloaded_again =
        EditorSession::from_bytes(&exported_active_set2, "reloaded-swap-set2-again.d2s")
            .expect("reload session after logical Weapon1Swap move");
    let reloaded_again_view = reloaded_again.project();
    assert_eq!(reloaded_again_view.active_weapon_set, 2);
    assert!(
        reloaded_again_view.items.iter().any(|it| {
            it.container == ContainerKind::Equipment
                && it.slot_label.as_deref() == Some("Weapon1Swap")
                && it.code.trim() == weapon1.code.trim()
        }),
        "Reloaded active_weapon=1 session must display physical slot 4 item as logical Weapon1Swap"
    );
}
