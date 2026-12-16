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
    let mut session = EditorSession::from_bytes(CARRIER, "oskill-carrier.d2s").unwrap();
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
    assert_eq!(format!("{:?}", before.items), format!("{:?}", after.items));
    assert_eq!(
        (before.dirty, before.can_undo, before.can_redo),
        (after.dirty, after.can_undo, after.can_redo)
    );
    assert_eq!(
        format!("{:?}", before.active_item_draft),
        format!("{:?}", after.active_item_draft)
    );
    assert_eq!(session.to_save_bytes().unwrap(), bytes);
    result.rejection.unwrap().raw_code
}

const PROFILES: &[(i32, &str, (i32, i32, i32))] =
    &[(12, "bwn", (4, 8, 75)), (118, "amu", (1, 3, 50))];
fn spec(id: i32, code: &str, max: bool) -> ManufactureItemSpec {
    ManufactureItemSpec {
        code: code.into(),
        kind: ManufactureKind::ManufactureUnique { unique_id: id },
        roll: if max {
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
fn profile(i: &Item) -> Vec<(u32, u32, i32, i32)> {
    i.properties
        .iter()
        .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
        .collect()
}
fn wire(bytes: &[u8], index: usize, values: (i32, i32, i32)) {
    let items = read(bytes);
    let props: Vec<_> = [54, 55, 56]
        .into_iter()
        .map(|id| {
            items[index]
                .properties
                .iter()
                .find(|p| p.stat_id == id)
                .unwrap()
        })
        .collect();
    for (p, v) in props.iter().zip([values.0, values.1, values.2]) {
        assert_eq!((p.param, p.value, p.raw_value), (0, v, v));
        assert!(p.is_verified() && !p.is_opaque && p.opaque_bits.is_none());
    }
    assert_eq!(
        props
            .iter()
            .map(|p| p.range.end - p.range.start)
            .collect::<Vec<_>>(),
        vec![17, 9, 8]
    );
    assert_eq!(props[0].range.end, props[1].range.start);
    assert_eq!(props[1].range.end, props[2].range.start);
    let expected: Vec<_> = (0..9)
        .map(|b| 54 & (1 << b) != 0)
        .chain((0..8).map(|b| values.0 & (1 << b) != 0))
        .chain((0..9).map(|b| values.1 & (1 << b) != 0))
        .chain((0..8).map(|b| values.2 & (1 << b) != 0))
        .collect();
    assert_eq!(expected.len(), 34);
    assert_eq!(
        bits(bytes, props[0].range.start, props[2].range.end),
        expected
    );
}
fn convert(index: usize, id: i32) -> UiIntent {
    UiIntent::ConvertItemToUnique {
        item_index: index as i32,
        unique_id: id,
        allow_any_base: false,
    }
}
#[invariant_test]
fn factories_preserve_complete_independent_34_bit_cold_groups() {
    for &(id, code, values) in PROFILES {
        for max in [false, true] {
            let recipe = spec(id, code, max);
            let model = manufacture_v3_item(&recipe, 0xA1390001).unwrap();
            assert!(model.bits.is_empty() && model.segments.is_empty());
            let (index, save) = manufactured(recipe);
            let (_, inferred) = manufactured(spec(id, "", max));
            assert_eq!(save, inferred);
            let parsed = read(&save);
            assert_eq!(profile(&parsed[index]), profile(&model));
            assert_eq!(
                (
                    parsed[index].defense,
                    parsed[index].max_durability,
                    parsed[index].current_durability,
                    parsed[index].quantity
                ),
                (
                    model.defense,
                    model.max_durability,
                    model.current_durability,
                    model.quantity
                )
            );
            wire(
                &save,
                index,
                if id == 118 && max {
                    (2, 5, 250)
                } else {
                    values
                },
            );
            collateral(&save);

            proof(&format!("explicit-cold-{id}-{max}.d2s"), &save);
        }
    }
}
#[invariant_test]
fn direct_draft_conversions_match_independent_factories_and_history() {
    for &(id, code, values) in PROFILES {
        let mut normal = spec(id, code, false);
        normal.kind = if code == "amu" {
            ManufactureKind::ManufactureMagic {
                prefix_id: Some(304),
                suffix_id: None,
            }
        } else {
            ManufactureKind::ManufactureNormal
        };
        let (index, base) = manufactured(normal);
        let (_, expected) = manufactured(spec(id, code, false));
        for draft in [false, true] {
            let mut s = EditorSession::from_bytes(&base, "cold-convert.d2s").unwrap();
            if draft {
                apply(
                    &mut s,
                    UiIntent::OpenItemForgeDraft {
                        item_index: index as i32,
                    },
                );
            }
            apply(&mut s, convert(index, id));
            if draft {
                assert_eq!(s.to_save_bytes().unwrap(), base);
                apply(&mut s, UiIntent::ApplyItemForgeDraft);
            }
            assert_eq!(s.to_save_bytes().unwrap(), expected);
            wire(&expected, index, values);
            collateral(&expected);
            apply(&mut s, UiIntent::Undo);
            assert_eq!(s.to_save_bytes().unwrap(), base);
            apply(&mut s, UiIntent::Redo);
            assert_eq!(s.to_save_bytes().unwrap(), expected);
            apply(&mut s, convert(index, id));
            assert_eq!(s.to_save_bytes().unwrap(), expected);
            apply(&mut s, UiIntent::Undo);
            assert_eq!(s.to_save_bytes().unwrap(), expected);
            apply(&mut s, UiIntent::Undo);
            assert_eq!(s.to_save_bytes().unwrap(), base);
        }
        let mut cancel = EditorSession::from_bytes(&base, "cold-cancel.d2s").unwrap();
        apply(
            &mut cancel,
            UiIntent::OpenItemForgeDraft {
                item_index: index as i32,
            },
        );
        apply(&mut cancel, convert(index, id));
        apply(&mut cancel, UiIntent::DiscardItemForgeDraft);
        assert_eq!(cancel.to_save_bytes().unwrap(), base);
        let mut reopened = EditorSession::from_bytes(&expected, "cold-reopen.d2s").unwrap();
        apply(
            &mut reopened,
            UiIntent::DeleteItem {
                item_index: index as i32,
            },
        );
        assert_eq!(reopened.to_save_bytes().unwrap(), CARRIER);
    }
}
#[invariant_test]
fn duration_edit_preserves_rates_and_all_other_bits() {
    let (index, base) = manufactured(spec(12, "bwn", false));
    let mut s = EditorSession::from_bytes(&base, "cold-duration.d2s").unwrap();
    let edit = |delta| UiIntent::MutateItemProperty {
        item_index: index as i32,
        stat_id: 56,
        delta,
    };
    assert_eq!(reject(&mut s, edit(1)), "affix_stat_value_out_of_range");
    apply(
        &mut s,
        UiIntent::SetAffixRangeStrict {
            item_index: index as i32,
            stat_id: 56,
            param: 0,
            strict: false,
        },
    );
    apply(&mut s, edit(1));
    let edited = s.to_save_bytes().unwrap();
    wire(&edited, index, (4, 8, 76));
    collateral(&edited);
    let a = read(&base);
    let b = read(&edited);
    let duration = a[index]
        .properties
        .iter()
        .find(|p| p.stat_id == 56)
        .unwrap();
    assert_eq!(a[index].range, b[index].range);
    let mut expected = profile(&a[index]);
    for row in &mut expected {
        if row.0 == 56 {
            row.2 = 76;
            row.3 = 76;
        }
    }
    assert_eq!(profile(&b[index]), expected);
    for bit in 0..base.len() as u64 * 8 {
        if !(64..128).contains(&bit) && !(duration.range.start..duration.range.end).contains(&bit) {
            assert_eq!(bits(&base, bit, bit + 1), bits(&edited, bit, bit + 1));
        }
    }
    apply(&mut s, UiIntent::Undo);
    assert_eq!(s.to_save_bytes().unwrap(), base);
    apply(&mut s, UiIntent::Redo);
    assert_eq!(s.to_save_bytes().unwrap(), edited);
    apply(&mut s, edit(179));
    wire(&s.to_save_bytes().unwrap(), index, (4, 8, 255));
    assert_eq!(reject(&mut s, edit(1)), "stat_value_out_of_range");
    proof("explicit-cold-duration.d2s", &edited);
}
#[invariant_test]
fn complete_source_roll_rejections_preserve_actual_redo() {
    let (index, base) = manufactured(spec(12, "bwn", false));
    let mut s = EditorSession::from_bytes(&base, "cold-negative.d2s").unwrap();
    apply(
        &mut s,
        UiIntent::DeleteItem {
            item_index: index as i32,
        },
    );
    let redo = s.to_save_bytes().unwrap();
    apply(&mut s, UiIntent::Undo);
    let source = d2r_core::data::unique_construction::UNIQUE_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == 12)
        .unwrap();
    for (slot, value) in [(3, 3), (4, 9), (5, 0), (5, 256)] {
        let mut recipe = spec(12, "bwn", false);
        recipe.roll = ManufactureRollPolicy::RollUnique {
            values: source
                .primary
                .iter()
                .map(|m| {
                    (
                        m.slot,
                        if m.slot == slot {
                            value
                        } else {
                            m.source_min.unwrap()
                        },
                    )
                })
                .collect(),
        };
        assert_eq!(
            reject(
                &mut s,
                UiIntent::ManufactureItem {
                    spec: recipe,
                    target_container: ShopSpawnTarget::SpawnInventory
                }
            ),
            "roll_out_of_range"
        );
    }
    assert_eq!(
        reject(
            &mut s,
            UiIntent::ManufactureItem {
                spec: spec(12, "wax", false),
                target_container: ShopSpawnTarget::SpawnInventory
            }
        ),
        "template_base_mismatch"
    );
    assert_eq!(reject(&mut s, convert(index, 4)), "unique_base_mismatch");
    apply(&mut s, UiIntent::Redo);
    assert_eq!(s.to_save_bytes().unwrap(), redo);
}

#[invariant_test]
fn explicit_cold_source_slots_roll_independently() {
    let source = d2r_core::data::unique_construction::UNIQUE_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == 118)
        .unwrap();
    for (ordinal, values) in [(2, 3, 250), (1, 5, 50)].into_iter().enumerate() {
        let mut recipe = spec(118, "amu", false);
        recipe.roll = ManufactureRollPolicy::RollUnique {
            values: source
                .primary
                .iter()
                .map(|m| {
                    (
                        m.slot,
                        match m.slot {
                            5 => values.0,
                            6 => values.1,
                            7 => values.2,
                            _ => m.source_min.unwrap(),
                        },
                    )
                })
                .collect(),
        };
        let (index, save) = manufactured(recipe);
        wire(&save, index, values);
        collateral(&save);
        proof(&format!("explicit-cold-mixed-{ordinal}.d2s"), &save);
    }
}

#[invariant_test]
fn draft_duration_edit_matches_direct_and_retains_numeric_history() {
    let (index, base) = manufactured(spec(12, "bwn", false));
    let free = || UiIntent::SetAffixRangeStrict {
        item_index: index as i32,
        stat_id: 56,
        param: 0,
        strict: false,
    };
    let edit = || UiIntent::MutateItemProperty {
        item_index: index as i32,
        stat_id: 56,
        delta: 1,
    };
    let mut direct = EditorSession::from_bytes(&base, "cold-direct.d2s").unwrap();
    apply(&mut direct, free());
    apply(&mut direct, edit());
    let expected = direct.to_save_bytes().unwrap();
    let mut draft = EditorSession::from_bytes(&base, "cold-draft.d2s").unwrap();
    apply(
        &mut draft,
        UiIntent::OpenItemForgeDraft {
            item_index: index as i32,
        },
    );
    apply(&mut draft, free());
    apply(&mut draft, edit());
    assert_eq!(draft.to_save_bytes().unwrap(), base);
    apply(&mut draft, UiIntent::ApplyItemForgeDraft);
    assert_eq!(draft.to_save_bytes().unwrap(), expected);
    wire(&expected, index, (4, 8, 76));
    collateral(&expected);
    apply(&mut draft, UiIntent::Undo);
    assert_eq!(draft.to_save_bytes().unwrap(), base);
    apply(&mut draft, UiIntent::Redo);
    assert_eq!(draft.to_save_bytes().unwrap(), expected);
    proof("explicit-cold-duration-draft.d2s", &expected);
}
