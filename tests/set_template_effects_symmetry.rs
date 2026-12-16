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

const PROFILES: &[(i32, &str)] = &[
    (22, "wsp"),
    (34, "bhm"),
    (46, "2ax"),
    (49, "wsd"),
    (92, "xtg"),
    (98, "uui"),
    (109, "xcl"),
    (110, "mbl"),
    (118, "stu"),
    (122, "ci0"),
    (137, "xlg"),
];
fn spec(id: i32, code: &str, max: bool) -> ManufactureItemSpec {
    ManufactureItemSpec {
        code: code.into(),
        kind: ManufactureKind::ManufactureSet { set_item_id: id },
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
fn lists(i: &Item) -> Vec<Vec<(u32, u32, i32, i32)>> {
    i.set_attributes
        .iter()
        .map(|list| {
            list.iter()
                .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
                .collect()
        })
        .collect()
}
fn wire(
    bytes: &[u8],
    index: usize,
    list: Option<usize>,
    ids: &[u32],
    widths: &[u32],
    values: &[i32],
) {
    let items = read(bytes);
    let props = match list {
        Some(n) => &items[index].set_attributes[n],
        None => &items[index].properties,
    };
    let fields: Vec<_> = ids
        .iter()
        .map(|id| props.iter().find(|p| p.stat_id == *id).unwrap())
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
fn trigger(bytes: &[u8], index: usize, chance: i32, level: u32, skill: u32) {
    let items = read(bytes);
    let p = items[index]
        .properties
        .iter()
        .find(|p| p.stat_id == 201)
        .unwrap();
    let param = (skill << 6) | level;
    assert_eq!((p.param, p.value, p.raw_value), (param, chance, chance));
    assert!(p.is_verified() && !p.is_opaque);
    assert_eq!(p.range.end - p.range.start, 32);
    let expected: Vec<_> = (0..9)
        .map(|b| 201 & (1 << b) != 0)
        .chain((0..16).map(|b| param & (1 << b) != 0))
        .chain((0..7).map(|b| chance & (1 << b) != 0))
        .collect();
    assert_eq!(bits(bytes, p.range.start, p.range.end), expected);
}
#[invariant_test]
fn factories_keep_all_primary_and_conditional_lists_and_independent_wire_fields() {
    for &(id, code) in PROFILES {
        for max in [false, true] {
            let recipe = spec(id, code, max);
            let model = manufacture_v3_item(&recipe, 0xA1290001).unwrap();
            assert!(model.bits.is_empty() && model.segments.is_empty());
            let (index, save) = manufactured(recipe);
            let (_, inferred) = manufactured(spec(id, "", max));
            assert_eq!(save, inferred);
            let parsed = read(&save);
            let target = &parsed[index];
            assert_eq!(profile(target), profile(&model));
            assert_eq!(lists(target), lists(&model));
            assert_eq!(
                (
                    target.defense,
                    target.max_durability,
                    target.current_durability,
                    target.quantity
                ),
                (
                    model.defense,
                    model.max_durability,
                    model.current_durability,
                    model.quantity
                )
            );
            let source = d2r_core::data::set_construction::SET_CREATION_TEMPLATES
                .iter()
                .find(|t| t.id == id as u32)
                .unwrap();
            let flags = source
                .bonuses
                .iter()
                .enumerate()
                .fold(0u8, |mask, (n, list)| {
                    if list.is_empty() {
                        mask
                    } else {
                        mask | (1 << n)
                    }
                });
            assert_eq!(target.set_list_count as usize, flags.count_ones() as usize);
            assert_eq!(
                target
                    .body
                    .d2r_v3_auxiliary
                    .as_ref()
                    .unwrap()
                    .set_property_flags,
                Some(std::array::from_fn(|n| flags & (1 << n) != 0))
            );
            assert_eq!(target.set_list_count, model.set_list_count);
            assert_eq!(
                target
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
            match id {
                22 => wire(&save, index, None, &[17, 18], &[9, 9], &[50, 50]),
                34 => wire(&save, index, None, &[17, 18], &[9, 9], &[10, 10]),
                46 => {
                    assert!(
                        target
                            .properties
                            .iter()
                            .all(|p| p.stat_id != 17 && p.stat_id != 18)
                    );
                    wire(&save, index, Some(0), &[17, 18], &[9, 9], &[50, 50]);
                }
                49 => {
                    wire(&save, index, None, &[17, 18], &[9, 9], &[25, 25]);
                    wire(
                        &save,
                        index,
                        Some(0),
                        &[54, 55, 56],
                        &[8, 9, 8],
                        &[25, 75, 75],
                    );
                }
                92 => {
                    assert_eq!(flags, 12);
                    assert_eq!(target.set_list_count, 2);
                    wire(&save, index, None, &[54, 55, 56], &[8, 9, 8], &[6, 18, 150]);
                    wire(
                        &save,
                        index,
                        Some(0),
                        &[54, 55, 56],
                        &[8, 9, 8],
                        &[131, 252, 100],
                    );
                }
                98 => trigger(&save, index, 25, 3, 48),
                109 => trigger(&save, index, 10, 3, 42),
                110 => wire(&save, index, None, &[50, 51], &[6, 10], &[3, 33]),
                118 => trigger(&save, index, 18, 5, 53),
                122 => {
                    wire(&save, index, None, &[48, 49], &[8, 9], &[25, 35]);
                    trigger(&save, index, 12, 5, 53);
                }
                137 => wire(&save, index, None, &[48, 49], &[8, 9], &[140, 270]),
                _ => unreachable!(),
            };
            collateral(&save);
            proof(&format!("set-codec-{id}-{max}.d2s"), &save);
        }
    }
}
#[invariant_test]
fn primary_numeric_ed_and_cold_edits_preserve_real_conditional_groups_and_bits() {
    for (id, code, stat, width, overflow) in [(34, "bhm", 17, 9, 512), (92, "xtg", 54, 8, 256)] {
        let (index, base) = manufactured(spec(id, code, false));
        for draft in [false, true] {
            let mut s = EditorSession::from_bytes(&base, "set-codec-edit.d2s").unwrap();
            if draft {
                apply(
                    &mut s,
                    UiIntent::OpenItemForgeDraft {
                        item_index: index as i32,
                    },
                );
            }
            for key in if stat == 17 { vec![17, 18] } else { vec![54] } {
                apply(
                    &mut s,
                    UiIntent::SetAffixRangeStrict {
                        item_index: index as i32,
                        stat_id: key,
                        param: 0,
                        strict: false,
                    },
                );
            }
            let edit = |delta| UiIntent::MutateItemProperty {
                item_index: index as i32,
                stat_id: stat,
                delta,
            };
            apply(&mut s, edit(1));
            if draft {
                assert_eq!(s.to_save_bytes().unwrap(), base);
            }
            apply(&mut s, UiIntent::Undo);
            let before = s.project();
            assert!(if draft {
                before.active_item_draft.unwrap().can_redo
            } else {
                before.can_redo
            });
            let old = if stat == 17 { 10 } else { 6 };
            assert_eq!(
                reject(&mut s, edit(overflow - old)),
                "stat_value_out_of_range"
            );
            apply(&mut s, UiIntent::Redo);
            if draft {
                apply(&mut s, UiIntent::ApplyItemForgeDraft);
            }
            let edited = s.to_save_bytes().unwrap();
            let a = read(&base);
            let b = read(&edited);
            assert!(!a[index].set_attributes.is_empty());
            assert_eq!(lists(&a[index]), lists(&b[index]));
            assert_eq!(a[index].set_list_count, b[index].set_list_count);
            assert_eq!(
                a[index]
                    .body
                    .d2r_v3_auxiliary
                    .as_ref()
                    .unwrap()
                    .set_property_flags,
                b[index]
                    .body
                    .d2r_v3_auxiliary
                    .as_ref()
                    .unwrap()
                    .set_property_flags
            );
            let keys = if stat == 17 { vec![17, 18] } else { vec![54] };
            let mut expected = profile(&a[index]);
            for p in &mut expected {
                if keys.contains(&(p.0 as i32)) {
                    p.2 += 1;
                    p.3 += 1;
                }
            }
            assert_eq!(profile(&b[index]), expected);
            assert_eq!(a[index].range, b[index].range);
            let ranges: Vec<_> = a[index]
                .properties
                .iter()
                .filter(|p| keys.contains(&(p.stat_id as i32)))
                .map(|p| (p.range.end - width, p.range.end))
                .collect();
            for bit in 0..base.len() as u64 * 8 {
                if !(64..128).contains(&bit)
                    && !ranges
                        .iter()
                        .any(|&(start, end)| (start..end).contains(&bit))
                {
                    assert_eq!(bits(&base, bit, bit + 1), bits(&edited, bit, bit + 1));
                }
            }
            collateral(&edited);
            apply(&mut s, UiIntent::Undo);
            assert_eq!(s.to_save_bytes().unwrap(), base);
            apply(&mut s, UiIntent::Redo);
            assert_eq!(s.to_save_bytes().unwrap(), edited);
            apply(&mut s, edit(0));
            assert_eq!(s.to_save_bytes().unwrap(), edited);
            if draft {
                proof(&format!("set-codec-numeric-{id}.d2s"), &edited);
            }
        }
        let mut cancel = EditorSession::from_bytes(&base, "set-codec-cancel.d2s").unwrap();
        apply(
            &mut cancel,
            UiIntent::OpenItemForgeDraft {
                item_index: index as i32,
            },
        );
        for key in if stat == 17 { vec![17, 18] } else { vec![54] } {
            apply(
                &mut cancel,
                UiIntent::SetAffixRangeStrict {
                    item_index: index as i32,
                    stat_id: key,
                    param: 0,
                    strict: false,
                },
            );
        }
        apply(
            &mut cancel,
            UiIntent::MutateItemProperty {
                item_index: index as i32,
                stat_id: stat,
                delta: 1,
            },
        );
        apply(&mut cancel, UiIntent::DiscardItemForgeDraft);
        assert_eq!(cancel.to_save_bytes().unwrap(), base);
    }
}
#[invariant_test]
fn bonus_only_damage_is_not_a_primary_edit_target_and_rejections_keep_actual_redo() {
    let (index, base) = manufactured(spec(46, "2ax", false));
    assert!(
        read(&base)[index]
            .properties
            .iter()
            .all(|p| p.stat_id != 17 && p.stat_id != 18)
    );
    let mut s = EditorSession::from_bytes(&base, "set-codec-negative.d2s").unwrap();
    apply(
        &mut s,
        UiIntent::DeleteItem {
            item_index: index as i32,
        },
    );
    let redo = s.to_save_bytes().unwrap();
    apply(&mut s, UiIntent::Undo);
    let _ = reject(
        &mut s,
        UiIntent::MutateItemProperty {
            item_index: index as i32,
            stat_id: 17,
            delta: 1,
        },
    );
    assert_eq!(
        reject(
            &mut s,
            UiIntent::ManufactureItem {
                spec: spec(22, "hax", false),
                target_container: ShopSpawnTarget::SpawnInventory
            }
        ),
        "template_base_mismatch"
    );
    let mut wrong = spec(22, "wsp", false);
    wrong.roll = ManufactureRollPolicy::RollUnique {
        values: vec![(1, 1), (2, 50), (3, 2)],
    };
    assert_eq!(
        reject(
            &mut s,
            UiIntent::ManufactureItem {
                spec: wrong,
                target_container: ShopSpawnTarget::SpawnInventory
            }
        ),
        "unique_roll_quality"
    );
    apply(&mut s, UiIntent::Redo);
    assert_eq!(s.to_save_bytes().unwrap(), redo);
}
#[invariant_test]
fn manufacturing_history_reopen_and_removal_restore_the_exact_original_carrier() {
    for &(id, code) in &[
        (22, "wsp"),
        (34, "bhm"),
        (46, "2ax"),
        (92, "xtg"),
        (122, "ci0"),
    ] {
        let mut s = EditorSession::from_bytes(CARRIER, "set-codec-history.d2s").unwrap();
        apply(
            &mut s,
            UiIntent::ManufactureItem {
                spec: spec(id, code, false),
                target_container: ShopSpawnTarget::SpawnInventory,
            },
        );
        let save = s.to_save_bytes().unwrap();
        apply(&mut s, UiIntent::Undo);
        assert_eq!(s.to_save_bytes().unwrap(), CARRIER);
        apply(&mut s, UiIntent::Redo);
        assert_eq!(s.to_save_bytes().unwrap(), save);
        let mut reopened = EditorSession::from_bytes(&save, "set-codec-reopen.d2s").unwrap();
        apply(&mut reopened, UiIntent::DeleteItem { item_index: 8 });
        assert_eq!(reopened.to_save_bytes().unwrap(), CARRIER);
        apply(&mut reopened, UiIntent::Undo);
        assert_eq!(reopened.to_save_bytes().unwrap(), save);
    }
}
