use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{HuffmanTree, Item};
use d2r_core::projection::manufacture::{
    ManufactureAffixRoll, ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy,
    manufacture_v3_item,
};
use d2r_core::projection::{EditorSession, ShopSpawnTarget, UiIntent};
use d2r_macros::{invariant_test, settled_contract_test};
use std::io::Write;

const CARRIER: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/savegames/retail/amazon_initial.d2s"
));

#[derive(Clone, Copy, Debug)]
struct Case {
    code: &'static str,
    quality: u8,
    suffix: i32,
    lower: i32,
    upper: i32,
    middle: i32,
}

const CASES: &[Case] = &[
    Case {
        code: "mac",
        quality: 0,
        suffix: 159,
        lower: -40,
        upper: -25,
        middle: -33,
    },
    Case {
        code: "spr",
        quality: 0,
        suffix: 160,
        lower: -20,
        upper: -10,
        middle: -15,
    },
    Case {
        code: "mac",
        quality: 1,
        suffix: 159,
        lower: -40,
        upper: -25,
        middle: -33,
    },
    Case {
        code: "ktr",
        quality: 1,
        suffix: 160,
        lower: -20,
        upper: -10,
        middle: -15,
    },
    Case {
        code: "mac",
        quality: 2,
        suffix: 159,
        lower: -40,
        upper: -25,
        middle: -33,
    },
];

fn recipe(case: Case, suffix: Option<i32>, roll: ManufactureRollPolicy) -> ManufactureItemSpec {
    let kind = match case.quality {
        0 => ManufactureKind::ManufactureMagic {
            prefix_id: Some(189),
            suffix_id: suffix,
        },
        1 => ManufactureKind::ManufactureRare {
            prefix_ids: vec![189],
            suffix_ids: suffix.into_iter().collect(),
        },
        2 => ManufactureKind::ManufactureCrafted {
            recipe_id: 72,
            prefix_ids: vec![238],
            suffix_ids: suffix.into_iter().collect(),
        },
        _ => unreachable!(),
    };
    ManufactureItemSpec {
        code: case.code.into(),
        kind,
        roll,
        item_level: Some(85),
        quantity: None,
        ethereal: false,
        sockets: None,
        staffmods: vec![],
        automagic_row_id: None,
        graphics: None,
    }
}

fn explicit(value: i32) -> ManufactureRollPolicy {
    ManufactureRollPolicy::RollAffixes {
        maximum: true,
        slots: vec![ManufactureAffixRoll {
            slot: 1,
            values: vec![(1, value)],
        }],
    }
}

fn read(bytes: &[u8]) -> Vec<Item> {
    let stream = PlayerItemStream::read(bytes, &HuffmanTree::new()).unwrap();
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    assert!(stream.diagnostics.is_empty());
    stream.items
}

fn bits(bytes: &[u8], start: u64, end: u64) -> Vec<bool> {
    (start..end)
        .map(|bit| bytes[bit as usize / 8] & (1 << (bit % 8)) != 0)
        .collect()
}

fn scalar(item: &Item) -> Option<(i32, i32)> {
    let mut properties = item
        .properties
        .iter()
        .filter(|p| p.stat_id == 120 && p.param == 0);
    let property = properties.next()?;
    assert!(properties.next().is_none());
    assert!(property.is_verified() && !property.is_opaque && property.opaque_bits.is_none());
    Some((property.value, property.raw_value))
}

fn apply(session: &mut EditorSession, intent: UiIntent) {
    let result = session.apply_intent(intent);
    assert!(result.ok, "{:?}", result.rejection);
}

fn manufactured(spec: ManufactureItemSpec) -> (usize, Vec<u8>) {
    let mut session = EditorSession::from_bytes(CARRIER, "signed-carrier.d2s").unwrap();
    let index = read(CARRIER).len();
    apply(
        &mut session,
        UiIntent::ManufactureItem {
            spec,
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    );
    (index, session.to_save_bytes().unwrap())
}

fn affix(index: usize, id: Option<i32>) -> UiIntent {
    UiIntent::SetItemAffixSlot {
        item_index: index as i32,
        slot_index: 1,
        affix_id: id,
        apply_effects: true,
    }
}

fn collateral(bytes: &[u8]) {
    let before = read(CARRIER);
    let after = read(bytes);
    assert_eq!(after.len(), before.len() + 1);
    for (old, new) in before.iter().zip(&after) {
        assert_eq!(
            bits(CARRIER, old.range.start, old.range.end),
            bits(bytes, new.range.start, new.range.end)
        );
    }
    for bit in 0..before[0].range.start - 16 {
        if !(64..128).contains(&bit) {
            assert_eq!(bits(CARRIER, bit, bit + 1), bits(bytes, bit, bit + 1));
        }
    }
    assert_eq!(
        bits(
            CARRIER,
            before.last().unwrap().range.end,
            CARRIER.len() as u64 * 8
        ),
        bits(
            bytes,
            after.last().unwrap().range.end,
            bytes.len() as u64 * 8
        )
    );
}

fn wire(bytes: &[u8], index: usize, value: i32) {
    let items = read(bytes);
    let property = items[index]
        .properties
        .iter()
        .find(|p| p.stat_id == 120 && p.param == 0)
        .unwrap();
    assert_eq!(scalar(&items[index]), Some((value, value + 128)));
    let expected = (0..9)
        .map(|i| 120 & (1 << i) != 0)
        .chain((0..7).map(|i| (value + 128) & (1 << i) != 0))
        .collect::<Vec<_>>();
    assert_eq!(
        bits(bytes, property.range.end - 16, property.range.end),
        expected
    );
}

fn proof(name: &str, bytes: &[u8]) {
    if let Some(root) = std::env::var_os("D2R_SYMMETRY_PROOF_DIR") {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(std::path::PathBuf::from(root).join(name))
            .unwrap()
            .write_all(bytes)
            .unwrap();
    }
}

#[settled_contract_test]
fn signed_factory_endpoints_and_explicit_values() {
    for &case in CASES {
        for (roll, value) in [
            (ManufactureRollPolicy::RollMinimum, case.lower),
            (ManufactureRollPolicy::RollMaximum, case.upper),
            (explicit(case.middle), case.middle),
        ] {
            let item = manufacture_v3_item(&recipe(case, Some(case.suffix), roll), 0xA109_0000)
                .unwrap_or_else(|e| panic!("{case:?}/{value}: {}", e.raw_code));
            assert_eq!(scalar(&item), Some((value, value + 128)));
            assert!(item.bits.is_empty() && item.segments.is_empty());
            assert_eq!(
                if case.quality == 0 {
                    item.magic_suffix
                } else {
                    item.rare_affixes[1]
                },
                Some(case.suffix as u16)
            );
        }
        for value in [case.lower - 1, case.upper + 1, 0, i32::MIN] {
            match manufacture_v3_item(
                &recipe(case, Some(case.suffix), explicit(value)),
                0xA109_0000,
            ) {
                Err(error) => assert_eq!(error.raw_code, "roll_out_of_range"),
                Ok(_) => panic!("out-of-range scalar admitted: {value}"),
            }
        }
    }
}

#[invariant_test]
fn signed_forge_direct_and_draft_match_factory_and_inverse() {
    for &case in CASES {
        let (index, base) = manufactured(recipe(case, None, ManufactureRollPolicy::RollMaximum));
        let (_, expected) = manufactured(recipe(
            case,
            Some(case.suffix),
            ManufactureRollPolicy::RollMaximum,
        ));
        let (_, middle) = manufactured(recipe(case, Some(case.suffix), explicit(case.middle)));
        let legacy = if case.suffix == 159 { 11 } else { 12 };
        let (_, replacement) = manufactured(recipe(
            case,
            Some(legacy),
            ManufactureRollPolicy::RollMaximum,
        ));
        collateral(&expected);
        wire(&expected, index, case.upper);
        wire(&middle, index, case.middle);
        let content_length = |item: &Item| {
            let padding = item
                .body
                .d2r_v3_auxiliary
                .as_ref()
                .and_then(|aux| aux.alignment_padding.as_ref())
                .map_or(0, Vec::len);
            item.range.end - item.range.start - padding as u64
        };
        let identity_bits = if case.quality == 0 {
            0
        } else {
            u64::from(d2r_core::data::generated::layout_policy::ItemAffixWireWidths::AFFIX_ID)
        };
        assert_eq!(
            content_length(&read(&expected)[index]),
            content_length(&read(&base)[index]) + 16 + identity_bits
        );
        for draft in [false, true] {
            let mut session = EditorSession::from_bytes(&base, "signed-forge.d2s").unwrap();
            if draft {
                apply(
                    &mut session,
                    UiIntent::OpenItemForgeDraft {
                        item_index: index as i32,
                    },
                );
            }
            apply(&mut session, affix(index, Some(case.suffix)));
            if draft {
                assert_eq!(session.to_save_bytes().unwrap(), base);
                apply(&mut session, UiIntent::ApplyItemForgeDraft);
            }
            assert_eq!(
                session.to_save_bytes().unwrap(),
                expected,
                "{case:?}/draft={draft}"
            );
            apply(&mut session, UiIntent::Undo);
            assert_eq!(session.to_save_bytes().unwrap(), base);
            apply(&mut session, UiIntent::Redo);
            assert_eq!(session.to_save_bytes().unwrap(), expected);
            let view = session.project();
            let card = view
                .items
                .iter()
                .find(|card| card.index == index as i32)
                .unwrap();
            let property = card
                .detailed_properties
                .iter()
                .find(|p| p.stat_id == 120)
                .unwrap();
            assert_eq!(
                (property.affix_min_value, property.affix_max_value),
                (Some(case.lower), Some(case.upper))
            );
            apply(
                &mut session,
                UiIntent::MutateItemProperty {
                    item_index: index as i32,
                    stat_id: 120,
                    delta: case.middle - case.upper,
                },
            );
            assert_eq!(session.to_save_bytes().unwrap(), middle);
            apply(&mut session, affix(index, Some(case.suffix)));
            assert_eq!(
                session.to_save_bytes().unwrap(),
                middle,
                "same-ID replay must preserve interior roll"
            );
            apply(&mut session, affix(index, Some(legacy)));
            assert_eq!(session.to_save_bytes().unwrap(), replacement);
            apply(&mut session, affix(index, Some(case.suffix)));
            assert_eq!(session.to_save_bytes().unwrap(), expected);
            apply(&mut session, affix(index, None));
            assert_eq!(session.to_save_bytes().unwrap(), base);
        }
        let mut cancel = EditorSession::from_bytes(&base, "signed-cancel.d2s").unwrap();
        apply(
            &mut cancel,
            UiIntent::OpenItemForgeDraft {
                item_index: index as i32,
            },
        );
        apply(&mut cancel, affix(index, Some(case.suffix)));
        apply(&mut cancel, UiIntent::DiscardItemForgeDraft);
        assert_eq!(cancel.to_save_bytes().unwrap(), base);
        let mut reopen = EditorSession::from_bytes(&expected, "signed-reopen.d2s").unwrap();
        apply(
            &mut reopen,
            UiIntent::DeleteItem {
                item_index: index as i32,
            },
        );
        assert_eq!(reopen.to_save_bytes().unwrap(), CARRIER);
        proof(
            &format!("signed-{}-{}.d2s", case.quality, case.code),
            &expected,
        );
    }
}

#[invariant_test]
fn signed_missing_options_and_rejections_preserve_model_and_history() {
    let case = CASES[0];
    let (index, source) = manufactured(recipe(case, Some(159), ManufactureRollPolicy::RollMaximum));
    let mut missing = EditorSession::from_bytes(&source, "missing.d2s").unwrap();
    apply(
        &mut missing,
        UiIntent::RemoveItemProperty {
            item_index: index as i32,
            stat_id: 120,
        },
    );
    let view = missing.project();
    let card = view
        .items
        .iter()
        .find(|card| card.index == index as i32)
        .unwrap();
    assert!(card.affix_slots[1].missing_options);
    apply(&mut missing, affix(index, Some(159)));
    assert_eq!(missing.to_save_bytes().unwrap(), source);

    for value in [case.lower - 1, case.upper + 1] {
        let mut session = EditorSession::from_bytes(&source, "reject.d2s").unwrap();
        apply(
            &mut session,
            UiIntent::MutateItemProperty {
                item_index: index as i32,
                stat_id: 120,
                delta: -1,
            },
        );
        let redo = session.to_save_bytes().unwrap();
        apply(&mut session, UiIntent::Undo);
        let before = session.project();
        assert!(before.can_redo);
        let result = session.apply_intent(UiIntent::MutateItemProperty {
            item_index: index as i32,
            stat_id: 120,
            delta: value - case.upper,
        });
        assert!(!result.ok);
        let after = session.project();
        assert_eq!(format!("{:?}", before.items), format!("{:?}", after.items));
        assert_eq!(
            (before.dirty, before.can_undo, before.can_redo),
            (after.dirty, after.can_undo, after.can_redo)
        );
        assert_eq!(session.to_save_bytes().unwrap(), source);
        apply(&mut session, UiIntent::Redo);
        assert_eq!(session.to_save_bytes().unwrap(), redo);
    }
}

#[invariant_test]
fn signed_shared_negative_bounds_retain_peer_and_reject_ambiguous_removal() {
    let mut spec = recipe(CASES[2], Some(159), ManufactureRollPolicy::RollMaximum);
    spec.kind = ManufactureKind::ManufactureRare {
        prefix_ids: vec![189],
        suffix_ids: vec![159, 11],
    };
    let (index, source) = manufactured(spec);
    wire(&source, index, -50);
    let mut removed = EditorSession::from_bytes(&source, "shared-remove.d2s").unwrap();
    apply(&mut removed, affix(index, None));
    assert_eq!(
        scalar(&read(&removed.to_save_bytes().unwrap())[index]),
        Some((-25, 103))
    );
    apply(&mut removed, affix(index, Some(159)));
    assert_eq!(removed.to_save_bytes().unwrap(), source);

    let mut ambiguous = EditorSession::from_bytes(&source, "shared-ambiguous.d2s").unwrap();
    apply(
        &mut ambiguous,
        UiIntent::MutateItemProperty {
            item_index: index as i32,
            stat_id: 120,
            delta: -10,
        },
    );
    let before = ambiguous.to_save_bytes().unwrap();
    let state = ambiguous.project();
    let result = ambiguous.apply_intent(affix(index, None));
    assert!(!result.ok);
    assert_eq!(
        result.rejection.unwrap().raw_code,
        "affix_shared_stat_unresolved"
    );
    let after = ambiguous.project();
    assert_eq!(format!("{:?}", state.items), format!("{:?}", after.items));
    assert_eq!(ambiguous.to_save_bytes().unwrap(), before);
}

fn rejection_preserves_session(session: &mut EditorSession, intent: UiIntent) -> String {
    let bytes = session.to_save_bytes().unwrap();
    let before = session.project();
    let result = session.apply_intent(intent);
    assert!(!result.ok);
    let after = session.project();
    assert_eq!(format!("{:?}", before.items), format!("{:?}", after.items));
    assert_eq!(
        (before.dirty, before.can_undo, before.can_redo),
        (after.dirty, after.can_undo, after.can_redo)
    );
    assert_eq!(session.to_save_bytes().unwrap(), bytes);
    result.rejection.unwrap().raw_code
}

#[invariant_test]
fn crafted_scalar_controls_and_signed_context_guards() {
    let case = CASES[4];
    let (index, base) = manufactured(recipe(case, None, ManufactureRollPolicy::RollMaximum));
    let (_, first) = manufactured(recipe(case, Some(93), ManufactureRollPolicy::RollMaximum));
    let (_, second) = manufactured(recipe(case, Some(94), ManufactureRollPolicy::RollMaximum));
    // The ordinary positive life-steal scalar is independent of recipe72's packed trigger.
    for draft in [false, true] {
        let mut session = EditorSession::from_bytes(&base, "crafted-positive.d2s").unwrap();
        if draft {
            apply(
                &mut session,
                UiIntent::OpenItemForgeDraft {
                    item_index: index as i32,
                },
            );
        }
        apply(&mut session, affix(index, Some(93)));
        if draft {
            assert_eq!(session.to_save_bytes().unwrap(), base);
            apply(&mut session, UiIntent::ApplyItemForgeDraft);
        }
        assert_eq!(session.to_save_bytes().unwrap(), first);
        apply(&mut session, affix(index, Some(94)));
        assert_eq!(session.to_save_bytes().unwrap(), second);
        apply(&mut session, UiIntent::Undo);
        assert_eq!(session.to_save_bytes().unwrap(), first);
        apply(&mut session, UiIntent::Redo);
        assert_eq!(session.to_save_bytes().unwrap(), second);
        apply(&mut session, affix(index, None));
        assert_eq!(session.to_save_bytes().unwrap(), base);
    }
    let mut occupied = EditorSession::from_bytes(&base, "crafted-foreign-key.d2s").unwrap();
    apply(
        &mut occupied,
        UiIntent::AddItemProperty {
            item_index: index as i32,
            stat_id: 120,
            value: -30,
            param: 0,
        },
    );
    assert_eq!(
        rejection_preserves_session(&mut occupied, affix(index, Some(159))),
        "affix_scalar_owner_unresolved"
    );
    let mut guarded = EditorSession::from_bytes(&base, "signed-context.d2s").unwrap();
    rejection_preserves_session(&mut guarded, affix(index, Some(160)));
    rejection_preserves_session(
        &mut guarded,
        UiIntent::SetItemAffixSlot {
            item_index: index as i32,
            slot_index: 6,
            affix_id: Some(159),
            apply_effects: true,
        },
    );
    apply(&mut guarded, affix(index, Some(159)));
    rejection_preserves_session(
        &mut guarded,
        UiIntent::SetItemAffixSlot {
            item_index: index as i32,
            slot_index: 3,
            affix_id: Some(159),
            apply_effects: true,
        },
    );
}
