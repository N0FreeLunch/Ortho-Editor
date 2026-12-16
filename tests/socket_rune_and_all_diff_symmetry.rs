use d2r_core::domain::contracts::{
    ItemBoundaryValidator, ItemContractError, ItemTarget, ItemWireDto, SaveMutationDto,
    SaveMutationValidator,
};
use d2r_core::domain::item::HuffmanTree;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::engine::checksum::recalculate_checksum;
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy,
};
use d2r_core::projection::{
    EditMode, EditorSession, QuestSemanticStatusView, SessionEnvelope, ShopSpawnTarget, UiIntent,
};
use d2r_core::save::map_core_sections;
use std::path::{Path, PathBuf};

const FIXTURE: &str = "tests/fixtures/savegames/retail/amazon_initial.d2s";
const NATIVE_JEWEL_CAP: &str =
    "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_Rogue_Stats_Verify.d2s";
const NATIVE_DRUID_NM: &str =
    "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Start_NightmareEntered.d2s";

fn fixture_bytes(rel: &str) -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(rel))
        .unwrap_or_else(|e| panic!("read fixture {rel}: {e}"))
}

fn maybe_export_cycle163_witness(filename: &str, bytes: &[u8]) {
    if let Ok(dir) = std::env::var("D2R_CYCLE163_WITNESS_DIR") {
        let path = PathBuf::from(dir).join(filename);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create cycle 163 witness dir");
        }
        std::fs::write(&path, bytes).expect("write cycle 163 witness save");
    }
    if let Ok(dir) = std::env::var("D2R_CYCLE164_WITNESS_DIR") {
        let path = PathBuf::from(dir).join(filename);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create cycle 164 witness dir");
        }
        std::fs::write(&path, bytes).expect("write cycle 164 witness save");
    }
}

fn apply(session: &mut EditorSession, intent: UiIntent) -> SessionEnvelope {
    let envelope = session.apply_intent(intent);
    assert!(envelope.ok, "{:?}", envelope.rejection);
    envelope
}

fn read_items(bytes: &[u8]) -> Vec<d2r_core::domain::item::Item> {
    let stream =
        PlayerItemStream::read(bytes, &HuffmanTree::new()).expect("parse saved player list");
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    assert!(stream.diagnostics.is_empty(), "{:?}", stream.diagnostics);
    stream.items
}

fn bits(bytes: &[u8], start: u64, end: u64) -> Vec<u8> {
    assert!(start < end);
    (start..end)
        .map(|bit| (bytes[bit as usize / 8] >> (bit % 8)) & 1)
        .collect()
}

fn payload_end(host: &d2r_core::domain::item::Item) -> u64 {
    host.socketed_items
        .last()
        .map_or(host.range.end, |child| host.range.end.max(child.range.end))
}

fn assert_only_host_changed(
    before: &[u8],
    after: &[u8],
    host: &d2r_core::domain::item::Item,
    changed: &d2r_core::domain::item::Item,
) {
    assert_eq!(&before[..8], &after[..8]);
    assert_eq!(
        u32::from_le_bytes(after[8..12].try_into().unwrap()) as usize,
        after.len()
    );
    assert_eq!(
        u32::from_le_bytes(after[12..16].try_into().unwrap()),
        recalculate_checksum(after).unwrap()
    );
    assert_eq!(
        bits(before, 16 * 8, host.range.start),
        bits(after, 16 * 8, changed.range.start)
    );
    assert_eq!(
        bits(before, payload_end(host), before.len() as u64 * 8),
        bits(after, payload_end(changed), after.len() as u64 * 8)
    );
}

fn maybe_export_proof(filename: &str, bytes: &[u8]) {
    let Ok(dir) = std::env::var("ORTHO_CYCLE106_PROOF_DIR") else {
        return;
    };
    let path = PathBuf::from(dir).join(filename);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create proof dir");
    }
    std::fs::write(&path, bytes).expect("write proof save");
}

fn manufacture_spec(
    code: &str,
    kind: ManufactureKind,
    sockets: Option<i32>,
) -> ManufactureItemSpec {
    ManufactureItemSpec {
        code: code.into(),
        kind,
        item_level: Some(85),
        ethereal: false,
        sockets,
        quantity: None,
        staffmods: Vec::new(),
        automagic_row_id: None,
        graphics: None,
        roll: ManufactureRollPolicy::RollMinimum,
    }
}

#[test]
fn socket_rune_insert_and_clear_roundtrip_across_direct_and_draft() {
    let carrier = fixture_bytes(FIXTURE);
    let idx = read_items(&carrier).len() as i32;

    let mut prep = EditorSession::from_bytes(&carrier, "empty_socket_cap.d2s").unwrap();
    apply(
        &mut prep,
        UiIntent::ManufactureItem {
            spec: manufacture_spec("cap", ManufactureKind::ManufactureNormal, Some(2)),
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    );
    let prepared_empty = prep.to_save_bytes().unwrap();
    let before_items = read_items(&prepared_empty);
    let host_empty = &before_items[idx as usize];
    assert_eq!(host_empty.sockets, Some(2));
    assert!(host_empty.socketed_items.is_empty());

    // Discard draft negative control: leaves memory, saved bytes, and dirty intact.
    {
        let mut discard = EditorSession::from_bytes(&prepared_empty, "discard.d2s").unwrap();
        apply(
            &mut discard,
            UiIntent::OpenItemForgeDraft { item_index: idx },
        );
        apply(
            &mut discard,
            UiIntent::InsertSocketedRune {
                item_index: idx,
                rune_code: "r08".into(),
            },
        );
        apply(&mut discard, UiIntent::DiscardItemForgeDraft);
        assert!(!discard.project().dirty);
        assert_eq!(discard.to_save_bytes().unwrap(), prepared_empty);
    }

    for draft in [false, true] {
        let mut session = EditorSession::from_bytes(&prepared_empty, "insert_runes.d2s").unwrap();
        if draft {
            apply(
                &mut session,
                UiIntent::OpenItemForgeDraft { item_index: idx },
            );
        }
        for rune_code in ["r08", "r09"] {
            apply(
                &mut session,
                UiIntent::InsertSocketedRune {
                    item_index: idx,
                    rune_code: rune_code.into(),
                },
            );
        }
        if draft {
            apply(&mut session, UiIntent::ApplyItemForgeDraft);
        }

        let after_insert = session.to_save_bytes().unwrap();
        let after_items = read_items(&after_insert);
        assert_eq!(after_items.len(), before_items.len());
        let host_filled = &after_items[idx as usize];
        assert_eq!(host_filled.sockets, Some(2));
        assert_eq!(host_filled.socketed_items.len(), 2);
        assert_eq!(host_filled.socketed_items[0].code.trim(), "r08");
        assert_eq!(host_filled.socketed_items[1].code.trim(), "r09");
        assert_eq!(
            host_filled
                .body
                .d2r_v3_auxiliary
                .as_ref()
                .unwrap()
                .filled_sockets,
            2
        );
        assert_only_host_changed(&prepared_empty, &after_insert, host_empty, host_filled);

        if !draft {
            maybe_export_proof("01_socketed_two_runes.d2s", &after_insert);
        }

        // Undo back to empty-socket baseline, Redo back to 2-rune state.
        if draft {
            apply(&mut session, UiIntent::Undo);
        } else {
            apply(&mut session, UiIntent::Undo);
            apply(&mut session, UiIntent::Undo);
        }
        assert_eq!(session.to_save_bytes().unwrap(), prepared_empty);
        if draft {
            apply(&mut session, UiIntent::Redo);
        } else {
            apply(&mut session, UiIntent::Redo);
            apply(&mut session, UiIntent::Redo);
        }
        assert_eq!(session.to_save_bytes().unwrap(), after_insert);

        // Reopen the 2-rune save and clear socketed runes via direct/draft -> 0-diff inverse!
        let mut clear_session =
            EditorSession::from_bytes(&after_insert, "clear_runes.d2s").unwrap();
        if draft {
            apply(
                &mut clear_session,
                UiIntent::OpenItemForgeDraft { item_index: idx },
            );
        }
        apply(
            &mut clear_session,
            UiIntent::ClearSocketedItems { item_index: idx },
        );
        if draft {
            apply(&mut clear_session, UiIntent::ApplyItemForgeDraft);
        }
        let after_clear = clear_session.to_save_bytes().unwrap();
        assert_eq!(
            after_clear, prepared_empty,
            "ClearSocketedItems must restore exact original empty-socket save bytes"
        );
        apply(&mut clear_session, UiIntent::Undo);
        assert_eq!(clear_session.to_save_bytes().unwrap(), after_insert);
    }
}

#[test]
fn socket_rune_insert_and_clear_reject_full_invalid_unidentified_and_runeword() {
    // 1. Native filled-socket host (2 jewels on cap): Insert rejects; Clear succeeds & Undo restores exact bytes.
    let native_cap = fixture_bytes(NATIVE_JEWEL_CAP);
    let native_items = read_items(&native_cap);
    let cap_pos = 6;
    let host_native = &native_items[cap_pos];
    assert_eq!(host_native.sockets, Some(2));
    assert_eq!(host_native.socketed_items.len(), 2);

    let mut native_session = EditorSession::from_bytes(&native_cap, "native_cap.d2s").unwrap();
    let full_rej = native_session.apply_intent(UiIntent::InsertSocketedRune {
        item_index: cap_pos as i32,
        rune_code: "r08".into(),
    });
    assert!(!full_rej.ok);
    assert_eq!(
        full_rej.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("no_empty_socket")
    );
    assert!(!native_session.project().dirty);
    assert_eq!(native_session.to_save_bytes().unwrap(), native_cap);

    apply(
        &mut native_session,
        UiIntent::ClearSocketedItems {
            item_index: cap_pos as i32,
        },
    );
    let cleared_native = native_session.to_save_bytes().unwrap();
    let cleared_items = read_items(&cleared_native);
    assert_eq!(cleared_items[cap_pos].sockets, Some(2));
    assert!(cleared_items[cap_pos].socketed_items.is_empty());
    assert_only_host_changed(
        &native_cap,
        &cleared_native,
        host_native,
        &cleared_items[cap_pos],
    );
    maybe_export_proof("02_cleared_native_jewel_cap.d2s", &cleared_native);

    apply(&mut native_session, UiIntent::Undo);
    assert_eq!(native_session.to_save_bytes().unwrap(), native_cap);

    // 2. Empty socket, invalid rune, unidentified V3, and Runeword rejections.
    let carrier = fixture_bytes(FIXTURE);
    let mut prep = EditorSession::from_bytes(&carrier, "socket_guards.d2s").unwrap();

    let empty_cap_idx = apply(
        &mut prep,
        UiIntent::ManufactureItem {
            spec: manufacture_spec("cap", ManufactureKind::ManufactureNormal, Some(2)),
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    )
    .session
    .unwrap()
    .items
    .last()
    .unwrap()
    .index;

    let unident_cap_idx = apply(
        &mut prep,
        UiIntent::ManufactureItem {
            spec: manufacture_spec("cap", ManufactureKind::ManufactureNormal, Some(2)),
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    )
    .session
    .unwrap()
    .items
    .last()
    .unwrap()
    .index;
    apply(
        &mut prep,
        UiIntent::SetItemIdentified {
            item_index: unident_cap_idx,
            is_identified: false,
            lossy: false,
        },
    );

    let runeword_idx = apply(
        &mut prep,
        UiIntent::ManufactureItem {
            spec: manufacture_spec(
                "xrs",
                ManufactureKind::ManufactureRuneword { runeword_id: 2 },
                None,
            ),
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    )
    .session
    .unwrap()
    .items
    .last()
    .unwrap()
    .index;

    let guard_bytes = prep.to_save_bytes().unwrap();

    for (intent, expected_code) in [
        (
            UiIntent::ClearSocketedItems {
                item_index: empty_cap_idx,
            },
            "no_socketed_items",
        ),
        (
            UiIntent::InsertSocketedRune {
                item_index: empty_cap_idx,
                rune_code: "cap".into(),
            },
            "invalid_socket_rune",
        ),
        (
            UiIntent::InsertSocketedRune {
                item_index: empty_cap_idx,
                rune_code: "zzz".into(),
            },
            "invalid_socket_rune",
        ),
        (
            UiIntent::InsertSocketedRune {
                item_index: unident_cap_idx,
                rune_code: "r08".into(),
            },
            "unidentified_v3_item_immutable",
        ),
        (
            UiIntent::ClearSocketedItems {
                item_index: unident_cap_idx,
            },
            "unidentified_v3_item_immutable",
        ),
        (
            UiIntent::ClearSocketedItems {
                item_index: runeword_idx,
            },
            "runeword_sockets_immutable",
        ),
        (
            UiIntent::SetItemSockets {
                item_index: runeword_idx,
                sockets: 3,
            },
            "runeword_sockets_immutable",
        ),
        (
            UiIntent::SetItemSockets {
                item_index: runeword_idx,
                sockets: 2,
            },
            "runeword_sockets_immutable",
        ),
        (
            UiIntent::InsertSocketedRune {
                item_index: runeword_idx,
                rune_code: "r08".into(),
            },
            "runeword_sockets_immutable",
        ),
    ] {
        let mut session = EditorSession::from_bytes(&guard_bytes, "guard.d2s").unwrap();
        let res = session.apply_intent(intent);
        assert!(!res.ok, "expected rejection {expected_code} but succeeded");
        assert_eq!(
            res.rejection.as_ref().map(|r| r.raw_code.as_str()),
            Some(expected_code)
        );
        assert!(!session.project().dirty);
        assert_eq!(session.to_save_bytes().unwrap(), guard_bytes);
        assert!(!session.apply_intent(UiIntent::Undo).ok);
    }

    // Forge Draft must enforce the same Runeword socket immutability guard.
    let mut draft_session = EditorSession::from_bytes(&guard_bytes, "guard_draft.d2s").unwrap();
    apply(
        &mut draft_session,
        UiIntent::OpenItemForgeDraft {
            item_index: runeword_idx,
        },
    );
    let draft_set = draft_session.apply_intent(UiIntent::SetItemSockets {
        item_index: runeword_idx,
        sockets: 3,
    });
    assert!(!draft_set.ok);
    assert_eq!(
        draft_set.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("runeword_sockets_immutable")
    );
    let draft_insert = draft_session.apply_intent(UiIntent::InsertSocketedRune {
        item_index: runeword_idx,
        rune_code: "r08".into(),
    });
    assert!(!draft_insert.ok);
    assert_eq!(
        draft_insert.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("runeword_sockets_immutable")
    );
    apply(&mut draft_session, UiIntent::DiscardItemForgeDraft);
    assert_eq!(draft_session.to_save_bytes().unwrap(), guard_bytes);

    // Boundary validator & SaveMutationValidator must also reject socket edits on completed Runewords.
    let h = HuffmanTree::new();
    let guard_items = read_items(&guard_bytes);
    let runeword_item = &guard_items[runeword_idx as usize];
    assert!(runeword_item.is_runeword || runeword_item.header.is_runeword);
    for requested_sockets in [2u8, 3u8] {
        let dto = ItemWireDto {
            target: ItemTarget::by_index(runeword_idx as usize),
            sockets: Some(requested_sockets),
            ..Default::default()
        };
        match ItemBoundaryValidator::validate(&dto, Some(runeword_item)) {
            Err(ItemContractError::FieldViolations(map)) => {
                let violations = map.get("item.sockets").expect("item.sockets violation");
                assert!(
                    violations
                        .iter()
                        .any(|v| v.code == "runeword_sockets_immutable"),
                    "expected runeword_sockets_immutable, got: {violations:?}"
                );
            }
            other => panic!(
                "expected FieldViolations on runeword sockets={requested_sockets}, got: {other:?}"
            ),
        }

        let save_req = SaveMutationDto {
            items: vec![dto],
            ..Default::default()
        };
        match SaveMutationValidator::validate(&save_req, &guard_bytes, &h) {
            Err(err) => {
                assert!(
                    err.errors
                        .values()
                        .flatten()
                        .any(|v| v.code == "runeword_sockets_immutable"),
                    "expected runeword_sockets_immutable in SaveMutationValidator, got: {err:?}"
                );
            }
            other => {
                panic!("expected SaveMutationValidator ValidationErrorResponse, got: {other:?}")
            }
        }
    }
    maybe_export_cycle163_witness("01_runeword_socket_guard_witness.d2s", &guard_bytes);
}

#[test]
fn set_all_diff_quests_symmetry_and_section_isolation() {
    let input = fixture_bytes(NATIVE_DRUID_NM);
    let b_map = map_core_sections(&input).unwrap();
    let woo = b_map.woo_pos.unwrap();
    let ws = b_map.ws_pos.unwrap();

    let mut session = EditorSession::from_bytes(&input, "all_quests.d2s").unwrap();
    let before_view = session.project();
    let act5_completed_before: Vec<String> = before_view
        .progression
        .normal_quests_completed
        .iter()
        .filter(|k| k.starts_with("a5"))
        .cloned()
        .collect();
    let mem_true = apply(&mut session, UiIntent::SetAllDiffQuests { completed: true })
        .session
        .unwrap();
    let total_q = mem_true.progression.total_quests_per_difficulty as usize;
    assert_eq!(mem_true.progression.normal_quest_states.len(), total_q);
    assert!(
        mem_true
            .progression
            .normal_quest_states
            .iter()
            .all(|q| q.status == QuestSemanticStatusView::QuestCompleted)
    );
    assert!(
        mem_true
            .progression
            .nightmare_quest_states
            .iter()
            .all(|q| q.status == QuestSemanticStatusView::QuestCompleted)
    );
    assert!(
        mem_true
            .progression
            .hell_quest_states
            .iter()
            .all(|q| q.status == QuestSemanticStatusView::QuestCompleted)
    );
    assert_eq!(
        mem_true.progression.nightmare_quests_completed.len(),
        total_q
    );
    assert_eq!(mem_true.progression.hell_quests_completed.len(), total_q);
    assert_eq!(
        mem_true
            .progression
            .normal_quests_completed
            .iter()
            .filter(|k| k.starts_with("a5"))
            .cloned()
            .collect::<Vec<_>>(),
        act5_completed_before
    );

    let true_bytes = session.to_save_bytes().unwrap();
    assert_eq!(true_bytes.len(), input.len());
    assert_eq!(
        u32::from_le_bytes(true_bytes[12..16].try_into().unwrap()),
        recalculate_checksum(&true_bytes).unwrap()
    );
    assert_eq!(input[..12], true_bytes[..12]);
    assert_eq!(input[16..woo], true_bytes[16..woo]);
    assert_eq!(input[ws..], true_bytes[ws..]);

    let reload_true = EditorSession::from_bytes(&true_bytes, "all_quests_true.d2s")
        .unwrap()
        .project();
    assert_eq!(
        reload_true.progression.normal_quest_states,
        mem_true.progression.normal_quest_states
    );
    assert_eq!(
        reload_true.progression.nightmare_quests_completed.len(),
        total_q
    );
    assert_eq!(reload_true.progression.hell_quests_completed.len(), total_q);

    let mem_false = apply(
        &mut session,
        UiIntent::SetAllDiffQuests { completed: false },
    )
    .session
    .unwrap();
    assert!(
        mem_false
            .progression
            .normal_quest_states
            .iter()
            .all(|q| q.status == QuestSemanticStatusView::QuestUnstarted)
    );
    assert!(mem_false.progression.nightmare_quests_completed.is_empty());
    assert!(mem_false.progression.hell_quests_completed.is_empty());

    let false_bytes = session.to_save_bytes().unwrap();
    assert_eq!(false_bytes.len(), input.len());
    assert_eq!(input[..12], false_bytes[..12]);
    assert_eq!(input[16..woo], false_bytes[16..woo]);
    assert_eq!(input[ws..], false_bytes[ws..]);

    let reload_false = EditorSession::from_bytes(&false_bytes, "all_quests_false.d2s")
        .unwrap()
        .project();
    assert_eq!(
        reload_false.progression.normal_quest_states,
        mem_false.progression.normal_quest_states
    );
    assert!(
        reload_false
            .progression
            .nightmare_quests_completed
            .is_empty()
    );
    assert!(reload_false.progression.hell_quests_completed.is_empty());

    apply(&mut session, UiIntent::Undo);
    assert_eq!(session.to_save_bytes().unwrap(), true_bytes);
    apply(&mut session, UiIntent::Undo);
    assert_eq!(session.to_save_bytes().unwrap(), input);
    apply(&mut session, UiIntent::Redo);
    assert_eq!(session.to_save_bytes().unwrap(), true_bytes);
    apply(&mut session, UiIntent::Redo);
    assert_eq!(session.to_save_bytes().unwrap(), false_bytes);
}

#[test]
fn set_all_diff_waypoints_symmetry_and_section_isolation() {
    let input = fixture_bytes(NATIVE_DRUID_NM);
    let b_map = map_core_sections(&input).unwrap();
    let ws = b_map.ws_pos.unwrap();
    let w4 = b_map.w4_pos.unwrap();

    let mut session = EditorSession::from_bytes(&input, "all_wp.d2s").unwrap();
    assert_eq!(session.project().progression.waypoint_mode, EditMode::Legit);

    // 1. Legit mode: SetAllDiffWaypoints(true) beyond reached NM Act 1 is rejected cleanly.
    let legit_true_rej = session.apply_intent(UiIntent::SetAllDiffWaypoints { active: true });
    assert!(
        !legit_true_rej.ok,
        "Legit SetAllDiffWaypoints(true) must reject locked acts/diffs"
    );
    assert_eq!(
        legit_true_rej
            .rejection
            .as_ref()
            .map(|r| r.raw_code.as_str()),
        Some("waypoint_invariant_violation")
    );
    assert!(!session.project().dirty);
    assert_eq!(session.to_save_bytes().unwrap(), input);
    assert!(!session.apply_intent(UiIntent::Undo).ok);

    // 2. Legit mode: SetAllDiffWaypoints(false) preserves mandatory unlocked Town waypoints.
    let legit_false = apply(
        &mut session,
        UiIntent::SetAllDiffWaypoints { active: false },
    )
    .session
    .unwrap();
    assert_eq!(
        legit_false.progression.normal_waypoints_active,
        vec![0, 9, 18, 27, 30]
    );
    assert_eq!(legit_false.progression.nightmare_waypoints_active, vec![0]);
    assert!(legit_false.progression.hell_waypoints_active.is_empty());

    let legit_false_bytes = session.to_save_bytes().unwrap();
    assert_eq!(legit_false_bytes.len(), input.len());
    assert_eq!(
        u32::from_le_bytes(legit_false_bytes[12..16].try_into().unwrap()),
        recalculate_checksum(&legit_false_bytes).unwrap()
    );
    assert_eq!(input[..12], legit_false_bytes[..12]);
    assert_eq!(input[16..ws], legit_false_bytes[16..ws]);
    assert_eq!(input[w4..], legit_false_bytes[w4..]);

    let reload_legit_false = EditorSession::from_bytes(&legit_false_bytes, "legit_wp_false.d2s")
        .unwrap()
        .project();
    assert_eq!(
        reload_legit_false.progression.normal_waypoints_active,
        vec![0, 9, 18, 27, 30]
    );
    assert_eq!(
        reload_legit_false.progression.nightmare_waypoints_active,
        vec![0]
    );
    assert!(
        reload_legit_false
            .progression
            .hell_waypoints_active
            .is_empty()
    );

    apply(&mut session, UiIntent::Undo);
    assert_eq!(session.to_save_bytes().unwrap(), input);

    // 3. Free mode: SetAllDiffWaypoints(true) and (false) symmetry + Undo/Redo.
    apply(
        &mut session,
        UiIntent::SelectWaypointMode {
            mode: EditMode::Free,
        },
    );
    let mem_true = apply(&mut session, UiIntent::SetAllDiffWaypoints { active: true })
        .session
        .unwrap();
    let total_wp = mem_true.progression.total_waypoints_per_difficulty as usize;
    assert_eq!(mem_true.progression.normal_waypoints_active.len(), total_wp);
    assert_eq!(
        mem_true.progression.nightmare_waypoints_active.len(),
        total_wp
    );
    assert_eq!(mem_true.progression.hell_waypoints_active.len(), total_wp);

    let true_bytes = session.to_save_bytes().unwrap();
    assert_eq!(true_bytes.len(), input.len());
    assert_eq!(
        u32::from_le_bytes(true_bytes[12..16].try_into().unwrap()),
        recalculate_checksum(&true_bytes).unwrap()
    );
    assert_eq!(input[..12], true_bytes[..12]);
    assert_eq!(input[16..ws], true_bytes[16..ws]);
    assert_eq!(input[w4..], true_bytes[w4..]);

    let reload_true = EditorSession::from_bytes(&true_bytes, "all_wp_true.d2s")
        .unwrap()
        .project();
    assert_eq!(
        reload_true.progression.normal_waypoints_active.len(),
        total_wp
    );
    assert_eq!(
        reload_true.progression.nightmare_waypoints_active.len(),
        total_wp
    );
    assert_eq!(
        reload_true.progression.hell_waypoints_active.len(),
        total_wp
    );

    let mem_false = apply(
        &mut session,
        UiIntent::SetAllDiffWaypoints { active: false },
    )
    .session
    .unwrap();
    assert_eq!(mem_false.progression.normal_waypoints_active, vec![30]);
    assert!(mem_false.progression.nightmare_waypoints_active.is_empty());
    assert!(mem_false.progression.hell_waypoints_active.is_empty());

    let false_bytes = session.to_save_bytes().unwrap();
    assert_eq!(false_bytes.len(), input.len());
    assert_eq!(
        u32::from_le_bytes(false_bytes[12..16].try_into().unwrap()),
        recalculate_checksum(&false_bytes).unwrap()
    );
    assert_eq!(input[..12], false_bytes[..12]);
    assert_eq!(input[16..ws], false_bytes[16..ws]);
    assert_eq!(input[w4..], false_bytes[w4..]);

    let reload_false = EditorSession::from_bytes(&false_bytes, "all_wp_false.d2s")
        .unwrap()
        .project();
    assert_eq!(reload_false.progression.normal_waypoints_active, vec![30]);
    assert!(
        reload_false
            .progression
            .nightmare_waypoints_active
            .is_empty()
    );
    assert!(reload_false.progression.hell_waypoints_active.is_empty());

    // Combined SetAllDiffQuests(true) + Free-mode SetAllDiffWaypoints(true) proof export.
    let mut combo = EditorSession::from_bytes(&input, "all_prog_combo.d2s").unwrap();
    apply(
        &mut combo,
        UiIntent::SelectWaypointMode {
            mode: EditMode::Free,
        },
    );
    apply(&mut combo, UiIntent::SetAllDiffQuests { completed: true });
    apply(&mut combo, UiIntent::SetAllDiffWaypoints { active: true });
    let combo_bytes = combo.to_save_bytes().unwrap();
    assert_eq!(input[w4..], combo_bytes[w4..]);
    maybe_export_proof("03_all_diff_quests_and_waypoints.d2s", &combo_bytes);
    maybe_export_cycle163_witness("01_all_diff_quests_and_waypoints_free.d2s", &combo_bytes);

    apply(&mut session, UiIntent::Undo);
    assert_eq!(session.to_save_bytes().unwrap(), true_bytes);
    apply(&mut session, UiIntent::Undo);
    assert_eq!(session.to_save_bytes().unwrap(), input);
    apply(&mut session, UiIntent::Redo);
    assert_eq!(session.to_save_bytes().unwrap(), true_bytes);
    apply(&mut session, UiIntent::Redo);
    assert_eq!(session.to_save_bytes().unwrap(), false_bytes);
}
