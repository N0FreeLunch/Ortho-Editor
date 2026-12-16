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
    let mut session = EditorSession::from_bytes(CARRIER, "speed-carrier.d2s").unwrap();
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
    assert_eq!(session.to_save_bytes().unwrap(), bytes);
    result.rejection.unwrap().raw_code
}

const UNIQUES: &[(i32, &str, i32)] = &[(65, "swb", 1), (105, "tgl", 1), (57, "bst", 2)];
fn spec(id: i32, code: &str, maximum: bool, set: bool) -> ManufactureItemSpec {
    ManufactureItemSpec {
        code: code.into(),
        kind: if set {
            ManufactureKind::ManufactureSet { set_item_id: id }
        } else {
            ManufactureKind::ManufactureUnique { unique_id: id }
        },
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
fn profile(item: &Item) -> Vec<(u32, u32, i32, i32)> {
    item.properties
        .iter()
        .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
        .collect()
}
fn wire(bytes: &[u8], index: usize, id: u32, param: u32, value: i32) {
    let items = read(bytes);
    let p = items[index]
        .properties
        .iter()
        .find(|p| p.stat_id == id && p.param == param)
        .unwrap();
    assert_eq!((p.value, p.raw_value), (value, value));
    assert!(p.is_verified() && !p.is_opaque && p.opaque_bits.is_none());
    assert_eq!(p.range.end - p.range.start, 15);
    let expected: Vec<_> = (0..9)
        .map(|b| id & (1 << b) != 0)
        .chain((0..3).map(|b| param & (1 << b) != 0))
        .chain((0..3).map(|b| value & (1 << b) != 0))
        .collect();
    assert_eq!(bits(bytes, p.range.start, p.range.end), expected);
}
fn convert(index: usize, id: i32) -> UiIntent {
    UiIntent::ConvertItemToUnique {
        item_index: index as i32,
        unique_id: id,
        allow_any_base: false,
    }
}

#[invariant_test]
fn factories_encode_property_target_parameter_and_full_companions() {
    for (id, code, value, set, param, stat) in [
        (65, "swb", 1, false, 1, 126),
        (105, "tgl", 1, false, 1, 126),
        (57, "bst", 2, false, 1, 126),
        (25, "bst", 1, true, 1, 126),
        (45, "spl", 1, true, 4, 83),
        (135, "usk", 1, true, 7, 83),
    ] {
        for maximum in [false, true] {
            let recipe = spec(id, code, maximum, set);
            let model = manufacture_v3_item(&recipe, 0xA1250001).unwrap();
            assert!(model.bits.is_empty() && model.segments.is_empty());
            let (index, save) = manufactured(recipe);
            let (_, inferred) = manufactured(spec(id, "", maximum, set));
            assert_eq!(save, inferred);
            let parsed = read(&save);
            assert_eq!(profile(&parsed[index]), profile(&model));
            let bonus_lists = |item: &Item| {
                item.set_attributes
                    .iter()
                    .map(|list| {
                        list.iter()
                            .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
                            .collect::<Vec<_>>()
                    })
                    .collect::<Vec<_>>()
            };
            assert_eq!(bonus_lists(&parsed[index]), bonus_lists(&model));
            assert_eq!(parsed[index].set_list_count, model.set_list_count);
            assert_eq!(
                parsed[index]
                    .body
                    .d2r_v3_auxiliary
                    .as_ref()
                    .unwrap()
                    .set_property_flags,
                model
                    .body
                    .d2r_v3_auxiliary
                    .as_ref()
                    .unwrap()
                    .set_property_flags
            );
            if set && id == 25 {
                assert!(parsed[index].properties.iter().all(|p| p.stat_id != 48));
                let maximum = parsed[index]
                    .properties
                    .iter()
                    .find(|p| p.stat_id == 49)
                    .unwrap();
                assert_eq!(
                    (
                        maximum.param,
                        maximum.value,
                        maximum.range.end - maximum.range.start
                    ),
                    (0, 10, 18)
                );
                let raw: Vec<_> = (0..9)
                    .map(|bit| 49 & (1 << bit) != 0)
                    .chain((0..9).map(|bit| 10 & (1 << bit) != 0))
                    .collect();
                assert_eq!(bits(&save, maximum.range.start, maximum.range.end), raw);
            }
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
            wire(&save, index, stat, param, value);
            collateral(&save);
            proof(&format!("property-bonus-{id}-{set}-{maximum}.d2s"), &save);
        }
    }
}

#[invariant_test]
fn direct_draft_unique_conversion_matches_independent_minimum_factory_and_history() {
    for &(id, code, value) in UNIQUES {
        let mut normal = spec(id, code, false, false);
        normal.kind = ManufactureKind::ManufactureNormal;
        let (index, base) = manufactured(normal);
        let (_, expected) = manufactured(spec(id, code, false, false));
        for draft in [false, true] {
            let mut s = EditorSession::from_bytes(&base, "parameter-bonus-convert.d2s").unwrap();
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
            wire(&expected, index, 126, 1, value);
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
        let mut cancel = EditorSession::from_bytes(&base, "parameter-bonus-cancel.d2s").unwrap();
        apply(
            &mut cancel,
            UiIntent::OpenItemForgeDraft {
                item_index: index as i32,
            },
        );
        apply(&mut cancel, convert(index, id));
        apply(&mut cancel, UiIntent::DiscardItemForgeDraft);
        assert_eq!(cancel.to_save_bytes().unwrap(), base);
        let mut reopened =
            EditorSession::from_bytes(&expected, "parameter-bonus-reopen.d2s").unwrap();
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
fn numeric_edit_preserves_the_element_parameter_and_rejects_packed_overflow() {
    let (index, base) = manufactured(spec(65, "swb", false, false));
    let mut s = EditorSession::from_bytes(&base, "parameter-bonus-numeric.d2s").unwrap();
    let mutate = |delta| UiIntent::MutateItemProperty {
        item_index: index as i32,
        stat_id: 126,
        delta,
    };
    assert_eq!(reject(&mut s, mutate(1)), "affix_stat_value_out_of_range");
    apply(
        &mut s,
        UiIntent::SetAffixRangeStrict {
            item_index: index as i32,
            stat_id: 126,
            param: 1,
            strict: false,
        },
    );
    apply(&mut s, mutate(1));
    let edited = s.to_save_bytes().unwrap();
    wire(&edited, index, 126, 1, 2);
    collateral(&edited);
    let a = read(&base);
    let b = read(&edited);
    let p = &a[index]
        .properties
        .iter()
        .find(|p| p.stat_id == 126)
        .unwrap();
    assert_eq!(a[index].range, b[index].range);
    let mut expected = profile(&a[index]);
    for row in &mut expected {
        if (row.0, row.1) == (126, 1) {
            row.2 = 2;
            row.3 = 2;
        }
    }
    assert_eq!(profile(&b[index]), expected);
    for bit in 0..base.len() as u64 * 8 {
        if !(64..128).contains(&bit) && !(p.range.end - 3..p.range.end).contains(&bit) {
            assert_eq!(bits(&base, bit, bit + 1), bits(&edited, bit, bit + 1));
        }
    }
    apply(&mut s, UiIntent::Undo);
    assert_eq!(s.to_save_bytes().unwrap(), base);
    apply(&mut s, UiIntent::Redo);
    assert_eq!(s.to_save_bytes().unwrap(), edited);
    apply(&mut s, mutate(5));
    wire(&s.to_save_bytes().unwrap(), index, 126, 1, 7);
    let _ = reject(&mut s, mutate(1));
    proof("property-bonus-numeric.d2s", &edited);
}

#[invariant_test]
fn complete_source_roll_and_context_rejections_preserve_actual_redo() {
    let (index, save) = manufactured(spec(65, "swb", false, false));
    let mut s = EditorSession::from_bytes(&save, "parameter-bonus-reject.d2s").unwrap();
    apply(
        &mut s,
        UiIntent::DeleteItem {
            item_index: index as i32,
        },
    );
    let redo = s.to_save_bytes().unwrap();
    apply(&mut s, UiIntent::Undo);
    for value in [0, 2, 8] {
        let mut recipe = spec(65, "swb", false, false);
        recipe.roll = ManufactureRollPolicy::RollUnique {
            values: vec![
                (1, 10),
                (2, 15),
                (3, 30),
                (4, 50),
                (5, 40),
                (6, 12),
                (7, 70),
                (8, value),
            ],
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
                spec: spec(65, "bst", false, false),
                target_container: ShopSpawnTarget::SpawnInventory
            }
        ),
        "template_base_mismatch"
    );
    assert_eq!(reject(&mut s, convert(index, 57)), "unique_base_mismatch");
    apply(&mut s, UiIntent::Redo);
    assert_eq!(s.to_save_bytes().unwrap(), redo);
}
