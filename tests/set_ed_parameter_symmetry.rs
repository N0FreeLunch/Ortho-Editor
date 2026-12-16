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
fn spec(code: &str, maximum: bool) -> ManufactureItemSpec {
    ManufactureItemSpec {
        code: code.into(),
        kind: ManufactureKind::ManufactureSet { set_item_id: 126 },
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
fn target(item: &Item) {
    assert_eq!(item.body.code.trim(), "bwn");
    assert_eq!(item.quality, Some(d2r_core::domain::item::ItemQuality::Set));
    assert_eq!(item.unique_id, Some(126));
    assert_eq!(
        profile(item),
        vec![
            (9, 0, 25, 57),
            (17, 0, 75, 75),
            (18, 0, 75, 75),
            (54, 0, 25, 25),
            (55, 0, 75, 75),
            (56, 0, 50, 50),
            (62, 0, 8, 8),
            (105, 0, 20, 40),
            (511, 0, 0, 0)
        ]
    );
    assert!(item.set_attributes.is_empty() && item.stats.set_attributes.is_empty());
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
fn grouped_wire(bytes: &[u8], index: usize, ids: &[u32], widths: &[u32], values: &[i32]) {
    let items = read(bytes);
    let fields: Vec<_> = ids
        .iter()
        .map(|id| {
            items[index]
                .properties
                .iter()
                .find(|p| p.stat_id == *id)
                .unwrap()
        })
        .collect();
    let mut expected: Vec<_> = (0..9).map(|b| ids[0] & (1 << b) != 0).collect();
    for (n, ((p, width), value)) in fields.iter().zip(widths).zip(values).enumerate() {
        assert_eq!((p.param, p.value, p.raw_value), (0, *value, *value));
        assert!(p.is_verified() && !p.is_opaque && p.opaque_bits.is_none());
        assert_eq!(
            p.range.end - p.range.start,
            u64::from(*width) + if n == 0 { 9 } else { 0 }
        );
        if n > 0 {
            assert_eq!(fields[n - 1].range.end, p.range.start);
        }
        expected.extend((0..*width).map(|b| value & (1 << b) != 0));
    }
    assert_eq!(
        bits(
            bytes,
            fields[0].range.start,
            fields.last().unwrap().range.end
        ),
        expected
    );
}
fn free(index: usize) -> UiIntent {
    UiIntent::SetAffixRangeStrict {
        item_index: index as i32,
        stat_id: 17,
        param: 0,
        strict: false,
    }
}
fn mutate(index: usize, delta: i32) -> UiIntent {
    UiIntent::MutateItemProperty {
        item_index: index as i32,
        stat_id: 17,
        delta,
    }
}

#[invariant_test]
fn complete_factory_normalizes_source_layer_and_preserves_both_grouped_records() {
    let source = d2r_core::data::set_construction::SET_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == 126)
        .unwrap();
    let ed = &source.primary[0];
    assert_eq!(
        (ed.source_param, ed.resolved_parameter),
        (
            d2r_core::data::affix_construction::AffixParameter::Integer(2),
            Some(2)
        )
    );
    assert_eq!(
        ed.stats.iter().map(|s| s.param).collect::<Vec<_>>(),
        vec![2, 2]
    );
    let (_, expected) = manufactured(spec("bwn", false));
    for inferred in [false, true] {
        for maximum in [false, true] {
            let recipe = spec(if inferred { "" } else { "bwn" }, maximum);
            let model = manufacture_v3_item(&recipe, 0xA1350001).unwrap();
            assert!(model.bits.is_empty() && model.segments.is_empty());
            let (index, save) = manufactured(recipe);
            assert_eq!(save, expected);
            let parsed = read(&save);
            let item = &parsed[index];
            target(item);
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
            let first = item.properties[0].range.start;
            assert_eq!(bits(&save, first - 5, first), vec![false; 5]);
            grouped_wire(&save, index, &[17, 18], &[9, 9], &[75, 75]);
            grouped_wire(&save, index, &[54, 55, 56], &[8, 9, 8], &[25, 75, 50]);
            collateral(&save);
            proof(
                &format!("set-ed-param-factory-{maximum}-{inferred}.d2s"),
                &save,
            );
        }
    }
    assert_eq!(
        ed.stats.iter().map(|s| s.param).collect::<Vec<_>>(),
        vec![2, 2]
    );
}

#[invariant_test]
fn actual_history_reopen_delete_and_neutral_family_controls_remain_exact() {
    let (index, expected) = manufactured(spec("bwn", false));
    let mut s = EditorSession::from_bytes(CARRIER, "set-ed-param-history.d2s").unwrap();
    apply(&mut s, spawn(spec("", false)));
    assert_eq!(s.to_save_bytes().unwrap(), expected);
    apply(&mut s, UiIntent::Undo);
    assert_eq!(s.to_save_bytes().unwrap(), CARRIER);
    apply(&mut s, UiIntent::Redo);
    assert_eq!(s.to_save_bytes().unwrap(), expected);
    let mut reopened = EditorSession::from_bytes(&expected, "set-ed-param-reopen.d2s").unwrap();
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
    proof("set-ed-param-history.d2s", &expected);
    for unique in [false, true] {
        let mut recipe = spec("", false);
        recipe.kind = if unique {
            ManufactureKind::ManufactureUnique { unique_id: 129 }
        } else {
            ManufactureKind::ManufactureSet { set_item_id: 22 }
        };
        let (index, save) = manufactured(recipe);
        let parsed = read(&save);
        let item = &parsed[index];
        assert!(item.is_completely_parsed());
        assert_eq!(item.unique_id, Some(if unique { 129 } else { 22 }));
        let a = item.properties.iter().find(|p| p.stat_id == 17).unwrap();
        let b = item.properties.iter().find(|p| p.stat_id == 18).unwrap();
        assert_eq!((a.param, b.param), (0, 0));
        assert_eq!(a.value, b.value);
        collateral(&save);
    }
}

#[invariant_test]
fn coupled_free_direct_and_draft_edits_change_only_eighteen_value_bits() {
    let (index, base) = manufactured(spec("bwn", false));
    for draft in [false, true] {
        let mut s = EditorSession::from_bytes(&base, "set-ed-param-numeric.d2s").unwrap();
        if draft {
            apply(
                &mut s,
                UiIntent::OpenItemForgeDraft {
                    item_index: index as i32,
                },
            );
        }
        apply(&mut s, free(index));
        apply(&mut s, mutate(index, 1));
        apply(&mut s, UiIntent::Undo);
        assert_eq!(s.to_save_bytes().unwrap(), base);
        let state = s.project();
        assert!(if draft {
            state.active_item_draft.unwrap().can_redo
        } else {
            state.can_redo
        });
        for delta in [512, -1000] {
            assert!(!reject(&mut s, mutate(index, delta)).is_empty());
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
        assert!(b[index].set_attributes.is_empty());
        let mut expected = profile(&a[index]);
        for row in &mut expected {
            if row.0 == 17 || row.0 == 18 {
                row.2 = 76;
                row.3 = 76;
            }
        }
        assert_eq!(profile(&b[index]), expected);
        let first = a[index]
            .properties
            .iter()
            .find(|p| p.stat_id == 17)
            .unwrap();
        let last = a[index]
            .properties
            .iter()
            .find(|p| p.stat_id == 18)
            .unwrap();
        assert_eq!(last.range.end - (first.range.end - 9), 18);
        grouped_wire(&edited, index, &[17, 18], &[9, 9], &[76, 76]);
        grouped_wire(&edited, index, &[54, 55, 56], &[8, 9, 8], &[25, 75, 50]);
        for bit in 0..base.len() as u64 * 8 {
            if !(64..128).contains(&bit) && !(first.range.end - 9..last.range.end).contains(&bit) {
                assert_eq!(bits(&base, bit, bit + 1), bits(&edited, bit, bit + 1));
            }
        }
        collateral(&edited);
        apply(&mut s, UiIntent::Undo);
        assert_eq!(s.to_save_bytes().unwrap(), base);
        apply(&mut s, UiIntent::Redo);
        assert_eq!(s.to_save_bytes().unwrap(), edited);
        apply(&mut s, mutate(index, -1));
        assert_eq!(s.to_save_bytes().unwrap(), base);
        let mut reopened = EditorSession::from_bytes(&edited, "set-ed-param-inverse.d2s").unwrap();
        apply(&mut reopened, free(index));
        apply(&mut reopened, mutate(index, -1));
        assert_eq!(reopened.to_save_bytes().unwrap(), base);
        proof(&format!("set-ed-param-edit-{draft}.d2s"), &edited);
    }
    let mut cancel = EditorSession::from_bytes(&base, "set-ed-param-cancel.d2s").unwrap();
    apply(
        &mut cancel,
        UiIntent::OpenItemForgeDraft {
            item_index: index as i32,
        },
    );
    apply(&mut cancel, free(index));
    apply(&mut cancel, mutate(index, 1));
    apply(&mut cancel, UiIntent::DiscardItemForgeDraft);
    assert_eq!(cancel.to_save_bytes().unwrap(), base);
}

#[invariant_test]
fn source_roll_and_context_rejections_preserve_real_remaining_redo() {
    let (index, base) = manufactured(spec("bwn", false));
    let mut s = EditorSession::from_bytes(&base, "set-ed-param-negative.d2s").unwrap();
    apply(
        &mut s,
        UiIntent::DeleteItem {
            item_index: index as i32,
        },
    );
    let redo = s.to_save_bytes().unwrap();
    apply(&mut s, UiIntent::Undo);
    assert_eq!(
        reject(&mut s, spawn(spec("cap", false))),
        "template_base_mismatch"
    );
    let mut bad = spec("bwn", false);
    bad.roll = ManufactureRollPolicy::RollUnique {
        values: vec![(1, 75)],
    };
    assert_eq!(reject(&mut s, spawn(bad)), "unique_roll_quality");
    let mut member = spec("", false);
    member.kind = ManufactureKind::ManufactureSet { set_item_id: 128 };
    assert_eq!(reject(&mut s, spawn(member)), "missing_source_value");
    let mut normal = spec("bwn", false);
    normal.kind = ManufactureKind::ManufactureNormal;
    let builder = || ItemBuilder::with_item(manufacture_v3_item(&normal, 0xA1350001).unwrap());
    let source = d2r_core::data::set_construction::SET_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == 126)
        .unwrap();
    let values: Vec<_> = source
        .primary
        .iter()
        .map(|m| (m.slot, m.source_min.unwrap()))
        .collect();
    let good = SetTemplateRoll {
        primary: AffixRoll::Values(values.clone()),
        ..Default::default()
    };
    let model = builder()
        .generated_set_template(126, &good)
        .unwrap()
        .build();
    assert!(
        model
            .properties
            .iter()
            .filter(|p| p.stat_id == 17 || p.stat_id == 18)
            .all(|p| (p.param, p.value) == (0, 75))
    );
    let mut invalid = values;
    invalid[0].1 = 76;
    let bad = SetTemplateRoll {
        primary: AffixRoll::Values(invalid),
        ..Default::default()
    };
    assert_eq!(
        builder()
            .generated_set_template(126, &bad)
            .unwrap_err()
            .code,
        "roll_out_of_range"
    );
    let missing = SetTemplateRoll {
        primary: AffixRoll::Values(vec![(99, 75)]),
        ..Default::default()
    };
    assert_eq!(
        builder()
            .generated_set_template(126, &missing)
            .unwrap_err()
            .code,
        "invalid_roll_slots"
    );
    let mut empty = SetTemplateRoll::default();
    empty.bonuses[0] = AffixRoll::Values(vec![(1, 1)]);
    assert_eq!(
        builder()
            .generated_set_template(126, &empty)
            .unwrap_err()
            .code,
        "invalid_roll_slots"
    );
    let mut unidentified = manufacture_v3_item(&normal, 0xA1350001).unwrap();
    assert!(unidentified.properties.iter().all(|p| p.stat_id == 511));
    unidentified.edit().set_identified(false).commit();
    assert_eq!(
        ItemBuilder::with_item(unidentified)
            .generated_set_template(126, &SetTemplateRoll::default())
            .unwrap_err()
            .code,
        "unsupported_item_context"
    );
    apply(&mut s, UiIntent::Redo);
    assert_eq!(s.to_save_bytes().unwrap(), redo);
}
