use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{HuffmanTree, Item};
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy, manufacture_v3_item,
};
use d2r_core::projection::{EditorSession, ShopSpawnTarget, UiIntent};
use d2r_macros::invariant_test;
use std::io::Write;

const CARRIER: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/savegames/retail/amazon_initial.d2s"
));
fn read(bytes: &[u8]) -> Vec<Item> {
    let stream = PlayerItemStream::read(bytes, &HuffmanTree::new()).unwrap();
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    assert!(stream.diagnostics.is_empty());
    stream.items
}
fn apply(session: &mut EditorSession, intent: UiIntent) {
    let result = session.apply_intent(intent);
    assert!(result.ok, "{:?}", result.rejection);
}
fn manufactured(recipe: ManufactureItemSpec) -> (usize, Vec<u8>) {
    let index = read(CARRIER).len();
    let mut session = EditorSession::from_bytes(CARRIER, "set-min-carrier.d2s").unwrap();
    apply(
        &mut session,
        UiIntent::ManufactureItem {
            spec: recipe,
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    );
    (index, session.to_save_bytes().unwrap())
}
fn bits(bytes: &[u8], start: u64, end: u64) -> Vec<bool> {
    (start..end)
        .map(|bit| bytes[bit as usize / 8] & (1 << (bit % 8)) != 0)
        .collect()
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
fn reject(session: &mut EditorSession, intent: UiIntent) -> String {
    let bytes = session.to_save_bytes().unwrap();
    let before = session.project();
    let result = session.apply_intent(intent);
    assert!(!result.ok);
    let after = session.project();
    assert_eq!(
        format!("{:?}", before.active_item_draft),
        format!("{:?}", after.active_item_draft)
    );
    assert_eq!(format!("{:?}", before.items), format!("{:?}", after.items));
    assert_eq!(
        (before.dirty, before.can_undo, before.can_redo),
        (after.dirty, after.can_undo, after.can_redo)
    );
    assert_eq!(session.to_save_bytes().unwrap(), bytes);
    result.rejection.unwrap().raw_code
}

use d2r_core::domain::item::builder::{AffixRoll, SetTemplateRoll};
use d2r_core::domain::item::{ItemBuilder, ItemEditorExt};
const PROFILES: &[(i32, &str, u32, i32, u64)] = &[(2, "gsc", 218, 8, 6), (88, "xmg", 332, 25, 9)];

fn spec(id: i32, code: &str, maximum: bool) -> ManufactureItemSpec {
    ManufactureItemSpec {
        code: code.into(),
        kind: ManufactureKind::ManufactureSet { set_item_id: id },
        roll: if maximum {
            ManufactureRollPolicy::RollMaximum
        } else {
            ManufactureRollPolicy::RollMinimum
        },
        item_level: Some(85),
        quantity: None,
        ethereal: false,
        sockets: None,
        staffmods: vec![],
        automagic_row_id: None,
        graphics: None,
    }
}
fn spawn(recipe: ManufactureItemSpec) -> UiIntent {
    UiIntent::ManufactureItem {
        spec: recipe,
        target_container: ShopSpawnTarget::SpawnInventory,
    }
}
fn profile(item: &Item) -> Vec<(u32, u32, i32, i32)> {
    item.properties
        .iter()
        .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
        .collect()
}
fn target(item: &Item, id: i32, maximum: bool) {
    assert_eq!(item.body.code.trim(), if id == 2 { "gsc" } else { "xmg" });
    assert_eq!(item.quality, Some(d2r_core::domain::item::ItemQuality::Set));
    assert_eq!(item.unique_id, Some(id as u16));
    let expected = if id == 2 {
        vec![
            (19, 0, 75, 75),
            (
                22,
                0,
                if maximum { 23 } else { 17 },
                if maximum { 23 } else { 17 },
            ),
            (218, 0, 8, 8),
            (511, 0, 0, 0),
        ]
    } else {
        vec![
            (31, 0, 30, 40),
            (43, 0, 30, 230),
            (105, 0, 20, 40),
            (188, 16, 2, 2),
            (332, 0, 25, 75),
            (511, 0, 0, 0),
        ]
    };
    assert_eq!(profile(item), expected);
    assert!(item.set_attributes.is_empty());
    assert!(item.stats.set_attributes.is_empty());
    assert_eq!(item.set_list_count, 0);
    assert_eq!(
        item.body
            .d2r_v3_auxiliary
            .as_ref()
            .unwrap()
            .set_property_flags,
        Some([false; 5])
    );
    assert!(item.is_completely_parsed());
}
fn wire(bytes: &[u8], index: usize, id: u32, value: i32, width: u64) {
    let items = read(bytes);
    let p = items[index]
        .properties
        .iter()
        .find(|p| (p.stat_id, p.param) == (id, 0))
        .unwrap();
    let raw = value + if id == 332 { 50 } else { 0 };
    assert_eq!((p.value, p.raw_value), (value, raw));
    assert!(p.is_verified() && !p.is_opaque && p.opaque_bits.is_none());
    assert_eq!(p.range.end - p.range.start, 9 + width);
    let expected: Vec<_> = (0..9)
        .map(|b| id & (1 << b) != 0)
        .chain((0..width).map(|b| raw & (1 << b) != 0))
        .collect();
    assert_eq!(bits(bytes, p.range.start, p.range.end), expected);
}
fn free(index: usize, id: u32) -> UiIntent {
    UiIntent::SetAffixRangeStrict {
        item_index: index as i32,
        stat_id: id as i32,
        param: 0,
        strict: false,
    }
}
fn mutate(index: usize, id: u32, delta: i32) -> UiIntent {
    UiIntent::MutateItemProperty {
        item_index: index as i32,
        stat_id: id as i32,
        delta,
    }
}

#[invariant_test]
fn complete_unconditional_factories_preserve_primary_ownership_and_raw_records() {
    for &(id, code, stat, value, width) in PROFILES {
        for maximum in [false, true] {
            let (index, explicit) = manufactured(spec(id, code, maximum));
            for inferred in [false, true] {
                let recipe = spec(id, if inferred { "" } else { code }, maximum);
                let model = manufacture_v3_item(&recipe, 0xA1340001).unwrap();
                assert!(model.bits.is_empty() && model.segments.is_empty());
                let (_, save) = manufactured(recipe);
                assert_eq!(save, explicit);
                let parsed = read(&save);
                let item = &parsed[index];
                target(item, id, maximum);
                assert_eq!(profile(item), profile(&model));
                assert_eq!(
                    (
                        item.defense,
                        item.max_durability,
                        item.current_durability,
                        item.quantity
                    ),
                    (
                        model.defense,
                        model.max_durability,
                        model.current_durability,
                        model.quantity
                    )
                );
                assert!(item.max_durability.is_some());
                assert_eq!(item.num_socketed_items, 0);
                assert!(item.socketed_items.is_empty());
                let first = item.properties.first().unwrap().range.start;
                assert_eq!(bits(&save, first - 5, first), vec![false; 5]);
                wire(&save, index, stat, value, width);
                collateral(&save);
                proof(
                    &format!("set-unconditional-factory-{id}-{maximum}-{inferred}.d2s"),
                    &save,
                );
            }
        }
    }
}

#[invariant_test]
fn real_history_reopen_inverse_and_conditional_native_control() {
    let index = read(CARRIER).len();
    for &(id, code, _, _, _) in PROFILES {
        let (_, expected) = manufactured(spec(id, code, false));
        let mut s = EditorSession::from_bytes(CARRIER, "set-unconditional-history.d2s").unwrap();
        apply(&mut s, spawn(spec(id, "", false)));
        assert_eq!(s.to_save_bytes().unwrap(), expected);
        apply(&mut s, UiIntent::Undo);
        assert_eq!(s.to_save_bytes().unwrap(), CARRIER);
        apply(&mut s, UiIntent::Redo);
        assert_eq!(s.to_save_bytes().unwrap(), expected);
        let mut reopened =
            EditorSession::from_bytes(&expected, "set-unconditional-reopen.d2s").unwrap();
        apply(
            &mut reopened,
            UiIntent::DeleteItem {
                item_index: index as i32,
            },
        );
        assert_eq!(reopened.to_save_bytes().unwrap(), CARRIER);
        apply(&mut reopened, UiIntent::Undo);
        assert_eq!(reopened.to_save_bytes().unwrap(), expected);
        apply(&mut reopened, UiIntent::Redo);
        assert_eq!(reopened.to_save_bytes().unwrap(), CARRIER);
        proof(&format!("set-unconditional-history-{id}.d2s"), &expected);
    }
    let (_, conditional) = manufactured(spec(57, "", false));
    let c = read(&conditional);
    assert_eq!(c[index].set_list_count, 2);
    assert_eq!(
        c[index]
            .body
            .d2r_v3_auxiliary
            .as_ref()
            .unwrap()
            .set_property_flags,
        Some([true, true, false, false, false])
    );
    collateral(&conditional);
    let native = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Start_NightmareEntered.d2s"
    ));
    let stream = PlayerItemStream::read(native, &HuffmanTree::new()).unwrap();
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    assert!(stream.diagnostics.is_empty());
    let ring = stream
        .items
        .iter()
        .find(|i| {
            i.unique_id == Some(29) && i.quality == Some(d2r_core::domain::item::ItemQuality::Set)
        })
        .unwrap();
    assert_eq!((ring.range.start, ring.range.end), (7952, 8168));
    assert!(ring.is_completely_parsed());
    assert_eq!(ring.set_attributes.len(), 1);
    assert_eq!(
        ring.body
            .d2r_v3_auxiliary
            .as_ref()
            .unwrap()
            .set_property_flags,
        Some([true, false, false, false, false])
    );
    assert_eq!(
        ring.to_bits_d2r_v3(&HuffmanTree::new()).unwrap(),
        bits(native, ring.range.start, ring.range.end)
    );
}

#[invariant_test]
fn direct_and_draft_scalar_edits_preserve_all_other_bits_and_actual_redo() {
    for &(id, code, stat, value, width) in PROFILES {
        let (index, base) = manufactured(spec(id, code, false));
        for draft in [false, true] {
            let mut s = EditorSession::from_bytes(&base, "set-unconditional-edit.d2s").unwrap();
            if draft {
                apply(
                    &mut s,
                    UiIntent::OpenItemForgeDraft {
                        item_index: index as i32,
                    },
                );
            }
            apply(&mut s, free(index, stat));
            apply(&mut s, mutate(index, stat, 1));
            apply(&mut s, UiIntent::Undo);
            assert_eq!(s.to_save_bytes().unwrap(), base);
            let state = s.project();
            assert!(if draft {
                state.active_item_draft.unwrap().can_redo
            } else {
                state.can_redo
            });
            for delta in [1000, -1000] {
                assert!(!reject(&mut s, mutate(index, stat, delta)).is_empty());
            }
            apply(&mut s, UiIntent::Redo);
            if draft {
                assert_eq!(s.to_save_bytes().unwrap(), base);
                apply(&mut s, UiIntent::ApplyItemForgeDraft);
            }
            let edited = s.to_save_bytes().unwrap();
            let a = read(&base);
            let b = read(&edited);
            assert_eq!(a[index].range, b[index].range);
            let p = a[index]
                .properties
                .iter()
                .find(|p| p.stat_id == stat)
                .unwrap();
            let mut expected = profile(&a[index]);
            for row in &mut expected {
                if (row.0, row.1) == (stat, 0) {
                    row.2 += 1;
                    row.3 += 1;
                }
            }
            assert_eq!(profile(&b[index]), expected);
            assert!(b[index].set_attributes.is_empty());
            wire(&edited, index, stat, value + 1, width);
            for bit in 0..base.len() as u64 * 8 {
                if !(64..128).contains(&bit) && !(p.range.end - width..p.range.end).contains(&bit) {
                    assert_eq!(bits(&base, bit, bit + 1), bits(&edited, bit, bit + 1));
                }
            }
            collateral(&edited);
            apply(&mut s, UiIntent::Undo);
            assert_eq!(s.to_save_bytes().unwrap(), base);
            apply(&mut s, UiIntent::Redo);
            assert_eq!(s.to_save_bytes().unwrap(), edited);
            apply(&mut s, mutate(index, stat, -1));
            assert_eq!(s.to_save_bytes().unwrap(), base);
            let mut reopened =
                EditorSession::from_bytes(&edited, "set-unconditional-numeric-reopen.d2s").unwrap();
            apply(&mut reopened, free(index, stat));
            apply(&mut reopened, mutate(index, stat, -1));
            assert_eq!(reopened.to_save_bytes().unwrap(), base);
            proof(&format!("set-unconditional-edit-{id}-{draft}.d2s"), &edited);
        }
        let mut cancel = EditorSession::from_bytes(&base, "set-unconditional-cancel.d2s").unwrap();
        apply(
            &mut cancel,
            UiIntent::OpenItemForgeDraft {
                item_index: index as i32,
            },
        );
        apply(&mut cancel, free(index, stat));
        apply(&mut cancel, mutate(index, stat, 1));
        apply(&mut cancel, UiIntent::DiscardItemForgeDraft);
        assert_eq!(cancel.to_save_bytes().unwrap(), base);
    }
}

#[invariant_test]
fn original_source_slots_context_and_member_activation_rejections_are_atomic() {
    let (index, base) = manufactured(spec(2, "gsc", false));
    let mut s = EditorSession::from_bytes(&base, "set-unconditional-reject.d2s").unwrap();
    apply(
        &mut s,
        UiIntent::DeleteItem {
            item_index: index as i32,
        },
    );
    let redo = s.to_save_bytes().unwrap();
    apply(&mut s, UiIntent::Undo);
    assert_eq!(
        reject(&mut s, spawn(spec(128, "", false))),
        "missing_source_value"
    );
    for &(id, code, _, value, _) in PROFILES {
        assert_eq!(
            reject(&mut s, spawn(spec(id, "cap", false))),
            "template_base_mismatch"
        );
        let mut wrong = spec(id, code, false);
        wrong.roll = ManufactureRollPolicy::RollUnique {
            values: vec![(1, 1)],
        };
        assert_eq!(reject(&mut s, spawn(wrong)), "unique_roll_quality");
        let mut normal = spec(id, code, false);
        normal.kind = ManufactureKind::ManufactureNormal;
        let builder = || ItemBuilder::with_item(manufacture_v3_item(&normal, 0xA1340001).unwrap());
        let mut rolls = SetTemplateRoll::default();
        rolls.bonuses[if id == 2 { 0 } else { 2 }] = AffixRoll::Values(vec![(1, value + 1)]);
        assert_eq!(
            builder()
                .generated_set_template(id as u16, &rolls)
                .unwrap_err()
                .code,
            "roll_out_of_range"
        );
        rolls.bonuses[if id == 2 { 0 } else { 2 }] = AffixRoll::Values(vec![(2, value)]);
        assert_eq!(
            builder()
                .generated_set_template(id as u16, &rolls)
                .unwrap_err()
                .code,
            "invalid_roll_slots"
        );
        let mut empty = SetTemplateRoll::default();
        empty.bonuses[4] = AffixRoll::Values(vec![(1, 1)]);
        assert_eq!(
            builder()
                .generated_set_template(id as u16, &empty)
                .unwrap_err()
                .code,
            "invalid_roll_slots"
        );
        let mut primary = SetTemplateRoll::default();
        primary.primary = AffixRoll::Values(vec![(99, 1)]);
        assert_eq!(
            builder()
                .generated_set_template(id as u16, &primary)
                .unwrap_err()
                .code,
            "invalid_roll_slots"
        );
        let mut unidentified = manufacture_v3_item(&normal, 0xA1340001).unwrap();
        assert!(unidentified.properties.iter().all(|p| p.stat_id == 511));
        unidentified.edit().set_identified(false).commit();
        assert_eq!(
            ItemBuilder::with_item(unidentified)
                .generated_set_template(id as u16, &SetTemplateRoll::default())
                .unwrap_err()
                .code,
            "unsupported_item_context"
        );
    }
    apply(&mut s, UiIntent::Redo);
    assert_eq!(s.to_save_bytes().unwrap(), redo);
}
