use d2r_core::domain::item::builder::AffixRoll;
use d2r_core::domain::item::entity::D2rV3AuxiliaryData;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{HuffmanTree, Item, ItemBuilder, ItemHeader, ItemQuality};
use d2r_core::domain::stats::ItemProperty;
use d2r_core::engine::checksum::recalculate_checksum;
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy,
};
use d2r_core::projection::{
    EditorSession, ItemEditPolicy, SessionEnvelope, ShopSpawnTarget, UiIntent,
};
use d2r_core::save::rebuild_item_section;
use std::path::{Path, PathBuf};

const FIXTURE: &str = "tests/fixtures/savegames/retail/amazon_initial.d2s";
const NATIVE_JEWEL_CAP: &str =
    "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_Rogue_Stats_Verify.d2s";
const NATIVE_WEAR: &str =
    "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_BloodRavenKilled_PreKashya.d2s";
const NATIVE_NIGHTMARE: &str =
    "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Start_NightmareEntered.d2s";
const COLDKILL: &str = "tests/fixtures/savegames/gameplay/items/NEC_ITEM_Unique_Coldkill_9ha.d2s";

fn fixture_bytes(rel: &str) -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(rel))
        .unwrap_or_else(|e| panic!("read fixture {rel}: {e}"))
}

fn apply(session: &mut EditorSession, intent: UiIntent) -> SessionEnvelope {
    let envelope = session.apply_intent(intent);
    assert!(envelope.ok, "{:?}", envelope.rejection);
    envelope
}

fn read_items(bytes: &[u8]) -> Vec<Item> {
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

fn payload_end(host: &Item) -> u64 {
    host.socketed_items
        .last()
        .map_or(host.range.end, |child| host.range.end.max(child.range.end))
}

fn assert_only_host_changed(before: &[u8], after: &[u8], host: &Item, changed: &Item) {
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
    let Ok(dir) = std::env::var("ORTHO_UNIQUE_CONVERSION_PROOF_DIR") else {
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
    graphics: Option<i32>,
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
        graphics,
        roll: ManufactureRollPolicy::RollMinimum,
    }
}

#[test]
fn unique_conversion_preserves_graphics_identity_and_collateral_across_direct_and_draft() {
    let native = fixture_bytes(NATIVE_WEAR);
    let carrier = fixture_bytes(FIXTURE);

    let mut prep_zero = EditorSession::from_bytes(&carrier, "ring_zero.d2s").unwrap();
    apply(
        &mut prep_zero,
        UiIntent::ManufactureItem {
            spec: manufacture_spec(
                "rin",
                ManufactureKind::ManufactureMagic {
                    prefix_id: None,
                    suffix_id: Some(740),
                },
                None,
                Some(0),
            ),
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    );
    let controlled_zero = prep_zero.to_save_bytes().unwrap();

    let mut prep_four = EditorSession::from_bytes(&carrier, "ring_four.d2s").unwrap();
    apply(
        &mut prep_four,
        UiIntent::ManufactureItem {
            spec: manufacture_spec(
                "rin",
                ManufactureKind::ManufactureMagic {
                    prefix_id: None,
                    suffix_id: Some(740),
                },
                None,
                Some(4),
            ),
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    );
    let controlled_four = prep_four.to_save_bytes().unwrap();

    let carrier_new_idx = read_items(&carrier).len();
    let native_items = read_items(&native);
    let native_idx14_is_rin = native_items[14].code.trim() == "rin";

    let cases: Vec<(&[u8], usize, Option<u8>, i32, bool)> = vec![
        (native.as_slice(), 11, None, 71, false),
        (native.as_slice(), 14, Some(0), 120, !native_idx14_is_rin),
        (
            controlled_zero.as_slice(),
            carrier_new_idx,
            Some(0),
            120,
            false,
        ),
        (
            controlled_four.as_slice(),
            carrier_new_idx,
            Some(4),
            120,
            false,
        ),
    ];

    for (case_i, (input, index, expected_graphic, unique_id, allow_any_base)) in
        cases.into_iter().enumerate()
    {
        let before = read_items(input);
        let original = &before[index];
        assert_eq!(original.multi_graphics_bits, expected_graphic);
        assert_eq!(original.has_multiple_graphics, expected_graphic.is_some());

        // Discard draft negative control: leaves memory, saved bytes, and dirty intact.
        {
            let mut discard_session = EditorSession::from_bytes(input, "discard.d2s").unwrap();
            apply(
                &mut discard_session,
                UiIntent::OpenItemForgeDraft {
                    item_index: index as i32,
                },
            );
            apply(
                &mut discard_session,
                UiIntent::ConvertItemToUnique {
                    item_index: index as i32,
                    unique_id,
                    allow_any_base,
                },
            );
            apply(&mut discard_session, UiIntent::DiscardItemForgeDraft);
            assert!(!discard_session.project().dirty);
            assert_eq!(discard_session.to_save_bytes().unwrap(), input);
        }

        for draft in [false, true] {
            let mut session = EditorSession::from_bytes(input, "unique_conv.d2s").unwrap();
            if draft {
                apply(
                    &mut session,
                    UiIntent::OpenItemForgeDraft {
                        item_index: index as i32,
                    },
                );
            }
            apply(
                &mut session,
                UiIntent::ConvertItemToUnique {
                    item_index: index as i32,
                    unique_id,
                    allow_any_base,
                },
            );
            if draft {
                apply(&mut session, UiIntent::ApplyItemForgeDraft);
            }

            let output = session.to_save_bytes().unwrap();
            let after = read_items(&output);
            assert_eq!(after.len(), before.len());
            let changed = &after[index];
            assert_eq!(changed.header.quality, Some(ItemQuality::Unique));
            assert_eq!(changed.unique_id, Some(unique_id as u16));
            assert_eq!(
                changed.header.id, original.header.id,
                "saved header.id drifted during ConvertItemToUnique"
            );
            assert_eq!(
                changed.id, original.header.id,
                "mirror id drifted during ConvertItemToUnique"
            );
            assert_eq!(
                changed.has_multiple_graphics,
                expected_graphic.is_some(),
                "has_multiple_graphics changed for graphic {expected_graphic:?}"
            );
            assert_eq!(
                changed.multi_graphics_bits, expected_graphic,
                "multi_graphics_bits lost for graphic {expected_graphic:?}"
            );
            assert_only_host_changed(input, &output, original, changed);

            if case_i == 3 && !draft {
                maybe_export_proof("01_unique_ring_graphics.d2s", &output);
            }

            apply(&mut session, UiIntent::Undo);
            assert_eq!(session.to_save_bytes().unwrap(), input);
            apply(&mut session, UiIntent::Redo);
            assert_eq!(session.to_save_bytes().unwrap(), output);
        }
    }
}

#[test]
fn unique_conversion_preserves_sockets_and_rejects_overflowed_children() {
    // 1. Native filled-socket host (cap with 2 socketed jewels) -> Biggin's Bonnet (id 71).
    let native_cap = fixture_bytes(NATIVE_JEWEL_CAP);
    let before_native = read_items(&native_cap);
    let cap_pos = 6;
    let host_native = &before_native[cap_pos];
    assert_eq!(host_native.code.trim(), "cap");
    assert_eq!(host_native.sockets, Some(2));
    assert_eq!(host_native.socketed_items.len(), 2);

    for draft in [false, true] {
        let mut session = EditorSession::from_bytes(&native_cap, "native_cap.d2s").unwrap();
        if draft {
            apply(
                &mut session,
                UiIntent::OpenItemForgeDraft {
                    item_index: cap_pos as i32,
                },
            );
        }
        apply(
            &mut session,
            UiIntent::ConvertItemToUnique {
                item_index: cap_pos as i32,
                unique_id: 71,
                allow_any_base: false,
            },
        );
        if draft {
            apply(&mut session, UiIntent::ApplyItemForgeDraft);
        }
        let output = session.to_save_bytes().unwrap();
        let after = read_items(&output);
        let changed = &after[cap_pos];
        assert_eq!(changed.header.quality, Some(ItemQuality::Unique));
        assert_eq!(changed.unique_id, Some(71));
        assert_eq!(changed.header.id, host_native.header.id);
        assert_eq!(changed.sockets, Some(2));
        assert_eq!(changed.socketed_items.len(), 2);
        assert_eq!(
            changed
                .body
                .d2r_v3_auxiliary
                .as_ref()
                .unwrap()
                .filled_sockets,
            2
        );
        for (left, right) in host_native
            .socketed_items
            .iter()
            .zip(&changed.socketed_items)
        {
            assert_eq!(left.code.trim(), "jew");
            assert_eq!(right.code.trim(), "jew");
            assert_eq!(
                bits(&native_cap, left.range.start, left.range.end),
                bits(&output, right.range.start, right.range.end)
            );
        }
        assert_only_host_changed(&native_cap, &output, host_native, changed);

        if !draft {
            maybe_export_proof("02_unique_filled_sockets.d2s", &output);
        }

        apply(&mut session, UiIntent::Undo);
        assert_eq!(session.to_save_bytes().unwrap(), native_cap);
        apply(&mut session, UiIntent::Redo);
        assert_eq!(session.to_save_bytes().unwrap(), output);
    }

    // 2. Empty 2-socket cap -> Unique 71 retains 2 sockets.
    let carrier = fixture_bytes(FIXTURE);
    let idx = read_items(&carrier).len() as i32;
    let mut prep_empty = EditorSession::from_bytes(&carrier, "empty_sock.d2s").unwrap();
    apply(
        &mut prep_empty,
        UiIntent::ManufactureItem {
            spec: manufacture_spec("cap", ManufactureKind::ManufactureNormal, Some(2), None),
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    );
    let empty_input = prep_empty.to_save_bytes().unwrap();
    let mut empty_session = EditorSession::from_bytes(&empty_input, "empty_sock.d2s").unwrap();
    apply(
        &mut empty_session,
        UiIntent::ConvertItemToUnique {
            item_index: idx,
            unique_id: 71,
            allow_any_base: false,
        },
    );
    let empty_output = empty_session.to_save_bytes().unwrap();
    let empty_after = read_items(&empty_output);
    assert_eq!(empty_after[idx as usize].sockets, Some(2));
    assert_eq!(empty_after[idx as usize].socketed_items.len(), 0);

    // 3. 0-socket Ataghan (7sm) -> Djinn Slayer (id 290, 1..2 template sockets) preserves template sockets.
    let mut prep_djinn = EditorSession::from_bytes(&carrier, "djinn.d2s").unwrap();
    apply(
        &mut prep_djinn,
        UiIntent::ManufactureItem {
            spec: manufacture_spec("7sm", ManufactureKind::ManufactureNormal, None, None),
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    );
    let djinn_input = prep_djinn.to_save_bytes().unwrap();
    let mut djinn_session = EditorSession::from_bytes(&djinn_input, "djinn.d2s").unwrap();
    apply(
        &mut djinn_session,
        UiIntent::ConvertItemToUnique {
            item_index: idx,
            unique_id: 290,
            allow_any_base: false,
        },
    );
    let djinn_output = djinn_session.to_save_bytes().unwrap();
    let djinn_after = read_items(&djinn_output);
    assert_eq!(djinn_after[idx as usize].unique_id, Some(290));
    assert_eq!(djinn_after[idx as usize].sockets, Some(1));

    // 4. Overflowed filled-socket invariant: a cap (max_sock = 2) carrying 3 socketed
    //    children must be rejected atomically without mutating memory, bytes, or Undo.
    let mut items_with_overflow = read_items(&carrier);
    let mut bad_cap = ItemBuilder::new()
        .header(ItemHeader {
            flags: 0x0080_0810,
            version: 101,
            is_identified: true,
            is_socketed: true,
            save_is_alpha: false,
            ..Default::default()
        })
        .code("cap ")
        .identity(0x1234_5678, 85)
        .placement(0, 0, 2, 0, 0)
        .quality(ItemQuality::Normal)
        .properties(vec![ItemProperty::new(
            511,
            "terminator".into(),
            0,
            0,
            0,
            Default::default(),
        )])
        .properties_complete(true)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(1),
            filled_sockets: 3,
            ..Default::default()
        })
        .generated_base_physical(None, Some(10))
        .unwrap()
        .build();
    for slot in 0..3_u8 {
        let child_rune = ItemBuilder::new()
            .header(ItemHeader {
                flags: 0x0020_0010,
                version: 101,
                is_compact: true,
                is_identified: true,
                save_is_alpha: false,
                ..Default::default()
            })
            .code("r08 ")
            .placement(6, 0, slot, 0, 0)
            .d2r_v3_auxiliary(D2rV3AuxiliaryData {
                save_version: 105,
                stored_in: Some(0),
                advanced_stash_quantity: Some(0),
                ..Default::default()
            })
            .build();
        bad_cap.socketed_items.push(child_rune);
    }
    bad_cap.sockets = Some(3);
    bad_cap.sync_socket_payload();
    items_with_overflow.push(bad_cap);
    let overflow_bytes =
        rebuild_item_section(&carrier, &items_with_overflow, &HuffmanTree::new(), false).unwrap();
    let mut overflow_session = EditorSession::from_bytes(&overflow_bytes, "overflow.d2s").unwrap();
    let rej = overflow_session.apply_intent(UiIntent::ConvertItemToUnique {
        item_index: idx,
        unique_id: 71,
        allow_any_base: false,
    });
    assert!(
        !rej.ok,
        "overflowed socket children on cap must be rejected"
    );
    assert_eq!(
        rej.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("unique_conversion_socket_capacity_exceeded")
    );
    assert!(!overflow_session.project().dirty);
    assert_eq!(overflow_session.to_save_bytes().unwrap(), overflow_bytes);

    // 5. Base mismatch rejected when allow_any_base = false; allowed when allow_any_base = true.
    let mut mismatch_session = EditorSession::from_bytes(&empty_input, "mismatch.d2s").unwrap();
    let mismatch_rej = mismatch_session.apply_intent(UiIntent::ConvertItemToUnique {
        item_index: idx,
        unique_id: 120,
        allow_any_base: false,
    });
    assert!(!mismatch_rej.ok);
    assert_eq!(
        mismatch_rej.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("unique_base_mismatch")
    );
    assert!(!mismatch_session.project().dirty);
    assert_eq!(mismatch_session.to_save_bytes().unwrap(), empty_input);

    apply(
        &mut mismatch_session,
        UiIntent::ConvertItemToUnique {
            item_index: idx,
            unique_id: 120,
            allow_any_base: true,
        },
    );
    let free_output = mismatch_session.to_save_bytes().unwrap();
    let free_after = read_items(&free_output);
    assert_eq!(free_after[idx as usize].code.trim(), "cap");
    assert_eq!(free_after[idx as usize].unique_id, Some(120));
    assert_eq!(free_after[idx as usize].sockets, Some(2));
}

#[test]
fn unique_conversion_and_restore_reject_unidentified_and_immutable_targets() {
    let carrier = fixture_bytes(FIXTURE);
    let mut prep = EditorSession::from_bytes(&carrier, "guards.d2s").unwrap();

    // Prepare: compact item (existing), runeword ("xrs"), unidentified normal/unique cap, identified unique cap.
    let compact_idx = prep
        .project()
        .items
        .iter()
        .find(|c| c.edit_policy == ItemEditPolicy::ImmutableCompact)
        .expect("compact item in amazon_initial")
        .index;

    let runeword_idx = apply(
        &mut prep,
        UiIntent::ManufactureItem {
            spec: manufacture_spec(
                "xrs",
                ManufactureKind::ManufactureRuneword { runeword_id: 2 },
                None,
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

    let unident_normal_idx = apply(
        &mut prep,
        UiIntent::ManufactureItem {
            spec: manufacture_spec("cap", ManufactureKind::ManufactureNormal, None, None),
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
            item_index: unident_normal_idx,
            is_identified: false,
            lossy: false,
        },
    );

    let unident_unique_idx = apply(
        &mut prep,
        UiIntent::ManufactureItem {
            spec: manufacture_spec(
                "cap",
                ManufactureKind::ManufactureUnique { unique_id: 71 },
                None,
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
    apply(
        &mut prep,
        UiIntent::SetItemIdentified {
            item_index: unident_unique_idx,
            is_identified: false,
            lossy: false,
        },
    );

    let ident_unique_idx = apply(
        &mut prep,
        UiIntent::ManufactureItem {
            spec: manufacture_spec(
                "cap",
                ManufactureKind::ManufactureUnique { unique_id: 71 },
                None,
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

    let base_bytes = prep.to_save_bytes().unwrap();

    // Verify native quest item ("box") rejection in TESTDRUID_Start_NightmareEntered.d2s.
    {
        let nm_bytes = fixture_bytes(NATIVE_NIGHTMARE);
        let mut nm_session = EditorSession::from_bytes(&nm_bytes, "nm_quest.d2s").unwrap();
        let quest_idx = nm_session
            .project()
            .items
            .iter()
            .find(|c| c.edit_policy == ItemEditPolicy::ImmutableQuest)
            .expect("native quest item (box)")
            .index;
        let res = nm_session.apply_intent(UiIntent::ConvertItemToUnique {
            item_index: quest_idx,
            unique_id: 71,
            allow_any_base: true,
        });
        assert!(!res.ok, "expected quest item conversion rejection");
        assert_eq!(
            res.rejection.as_ref().map(|r| r.raw_code.as_str()),
            Some("quest_item_immutable")
        );
        assert!(!nm_session.project().dirty);
        assert_eq!(nm_session.to_save_bytes().unwrap(), nm_bytes);
    }

    for (intent, expected_code) in [
        (
            UiIntent::ConvertItemToUnique {
                item_index: compact_idx,
                unique_id: 71,
                allow_any_base: true,
            },
            "compact_item_immutable",
        ),
        (
            UiIntent::ConvertItemToUnique {
                item_index: runeword_idx,
                unique_id: 71,
                allow_any_base: true,
            },
            "unique_conversion_unsupported",
        ),
        (
            UiIntent::ConvertItemToUnique {
                item_index: ident_unique_idx,
                unique_id: 999_999,
                allow_any_base: true,
            },
            "unknown_unique_template",
        ),
        (
            UiIntent::ConvertItemToUnique {
                item_index: unident_normal_idx,
                unique_id: 71,
                allow_any_base: false,
            },
            "unidentified_v3_item_immutable",
        ),
        (
            UiIntent::RestoreUniqueEffect {
                item_index: compact_idx,
                stat_id: None,
                param: None,
            },
            "compact_item_immutable",
        ),
        (
            UiIntent::RestoreUniqueEffect {
                item_index: unident_normal_idx,
                stat_id: None,
                param: None,
            },
            "unidentified_v3_item_immutable",
        ),
        (
            UiIntent::RestoreUniqueEffect {
                item_index: unident_unique_idx,
                stat_id: Some(7),
                param: Some(0),
            },
            "unidentified_v3_item_immutable",
        ),
        (
            UiIntent::RestoreUniqueEffect {
                item_index: ident_unique_idx,
                stat_id: Some(9999),
                param: Some(0),
            },
            "unknown_unique_effect",
        ),
    ] {
        let mut session = EditorSession::from_bytes(&base_bytes, "guard_check.d2s").unwrap();
        let res = session.apply_intent(intent);
        assert!(!res.ok, "expected rejection {expected_code} but succeeded");
        assert_eq!(
            res.rejection.as_ref().map(|r| r.raw_code.as_str()),
            Some(expected_code)
        );
        assert!(!session.project().dirty);
        assert_eq!(session.to_save_bytes().unwrap(), base_bytes);
        let undo_res = session.apply_intent(UiIntent::Undo);
        assert!(!undo_res.ok);
    }
}

#[test]
fn restore_unique_effect_symmetry_across_direct_and_draft() {
    let native = fixture_bytes(COLDKILL);
    let before_native = read_items(&native);
    assert_eq!(before_native.len(), 1);
    assert_eq!(before_native[0].unique_id, Some(129));
    assert!(before_native[0]
        .properties
        .iter()
        .any(|p| p.stat_id == 44 && p.value == 15));

    // Remove stat 44 (maxcoldresist) and stat 43 (coldresist) to create a damaged native Unique save.
    let mut prep = EditorSession::from_bytes(&native, "coldkill.d2s").unwrap();
    apply(
        &mut prep,
        UiIntent::RemoveItemProperty {
            item_index: 0,
            stat_id: 44,
        },
    );
    apply(
        &mut prep,
        UiIntent::RemoveItemProperty {
            item_index: 0,
            stat_id: 43,
        },
    );
    let damaged = prep.to_save_bytes().unwrap();
    let damaged_items = read_items(&damaged);
    let host_damaged = &damaged_items[0];
    assert!(!host_damaged.properties.iter().any(|p| p.stat_id == 44));
    assert!(!host_damaged.properties.iter().any(|p| p.stat_id == 43));

    for draft in [false, true] {
        for (stat_id, param) in [(Some(44), Some(0)), (None, None)] {
            let mut session = EditorSession::from_bytes(&damaged, "coldkill_restore.d2s").unwrap();
            if draft {
                apply(&mut session, UiIntent::OpenItemForgeDraft { item_index: 0 });
            }
            apply(
                &mut session,
                UiIntent::RestoreUniqueEffect {
                    item_index: 0,
                    stat_id,
                    param,
                },
            );
            // Repeat invocation on already-present unique effect must be idempotent.
            apply(
                &mut session,
                UiIntent::RestoreUniqueEffect {
                    item_index: 0,
                    stat_id,
                    param,
                },
            );
            if draft {
                apply(&mut session, UiIntent::ApplyItemForgeDraft);
            }

            let output = session.to_save_bytes().unwrap();
            let after = read_items(&output);
            assert_eq!(after.len(), 1);
            let restored = &after[0];
            assert!(restored
                .properties
                .iter()
                .any(|p| p.stat_id == 44 && p.value == 15));
            if stat_id.is_none() {
                assert!(restored
                    .properties
                    .iter()
                    .any(|p| p.stat_id == 43 && p.value == 15));
                if !draft {
                    maybe_export_proof("03_unique_restored_effect.d2s", &output);
                }
            } else {
                assert!(!restored.properties.iter().any(|p| p.stat_id == 43));
            }
            assert_only_host_changed(&damaged, &output, host_damaged, restored);

            apply(&mut session, UiIntent::Undo);
            if !draft {
                // Direct path had 2 RestoreUniqueEffect intents, second was idempotent so undo once
                // may land on the first restore if it pushed a snapshot; undo until clean.
                while session.project().dirty {
                    apply(&mut session, UiIntent::Undo);
                }
            }
            assert_eq!(session.to_save_bytes().unwrap(), damaged);
        }
    }

    // Verify AffixRoll import stays unused-free for test hygiene.
    let _ = AffixRoll::Minimum;
}
