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

const PROFILES: &[(i32, &str, u32, Option<usize>, i32)] = &[
    (18, "tbt", 96, None, 30),
    (10, "tgl", 93, Some(0), 20),
    (28, "amu", 99, None, 10),
    (71, "uar", 99, Some(0), 25),
    (77, "amu", 105, Some(0), 10),
    (101, "uts", 102, None, 30),
    (111, "9vo", 93, None, 40),
    (113, "upl", 99, None, 30),
    (120, "6cs", 105, None, 30),
    (134, "vbl", 105, None, 10),
    (137, "xlg", 93, Some(0), 30),
    (138, "utb", 96, None, 30),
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
        .map(|s| {
            s.iter()
                .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
                .collect()
        })
        .collect()
}
fn wire(bytes: &[u8], index: usize, list: Option<usize>, stat: u32, value: i32) {
    let items = read(bytes);
    let fields = match list {
        Some(n) => &items[index].set_attributes[n],
        None => &items[index].properties,
    };
    let p = fields.iter().find(|p| p.stat_id == stat).unwrap();
    assert_eq!((p.param, p.value, p.raw_value), (0, value, value + 20));
    assert!(p.is_verified() && !p.is_opaque && p.opaque_bits.is_none());
    assert_eq!(p.range.end - p.range.start, 16);
    let raw = value + 20;
    let expected: Vec<_> = (0..9)
        .map(|b| stat & (1 << b) != 0)
        .chain((0..7).map(|b| raw & (1 << b) != 0))
        .collect();
    assert_eq!(bits(bytes, p.range.start, p.range.end), expected);
}
#[invariant_test]
fn registered_factories_keep_offset_fields_and_complete_primary_conditional_data() {
    for &(id, code, stat, list, value) in PROFILES {
        for max in [false, true] {
            let recipe = spec(id, code, max);
            let model = manufacture_v3_item(&recipe, 0xA1300001).unwrap();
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
            let flags: [bool; 5] = std::array::from_fn(|n| !source.bonuses[n].is_empty());
            assert_eq!(
                target
                    .body
                    .d2r_v3_auxiliary
                    .as_ref()
                    .unwrap()
                    .set_property_flags,
                Some(flags)
            );
            assert_eq!(
                target.set_list_count as usize,
                flags.iter().filter(|flag| **flag).count()
            );
            wire(&save, index, list, stat, value);
            if id == 77 {
                assert_eq!(flags, [false, false, true, false, false]);
                assert_eq!(target.set_list_count, 1);
            }
            if id == 138 {
                wire(&save, index, Some(0), 96, 10);
            }
            collateral(&save);
            proof(&format!("set-speed-{id}-{max}.d2s"), &save);
        }
    }
}
#[invariant_test]
fn primary_speed_free_edits_preserve_same_stat_conditional_values_and_offset_boundaries() {
    let (index, base) = manufactured(spec(138, "utb", false));
    for draft in [false, true] {
        let mut s = EditorSession::from_bytes(&base, "set-speed-edit.d2s").unwrap();
        if draft {
            apply(
                &mut s,
                UiIntent::OpenItemForgeDraft {
                    item_index: index as i32,
                },
            );
        }
        apply(
            &mut s,
            UiIntent::SetAffixRangeStrict {
                item_index: index as i32,
                stat_id: 96,
                param: 0,
                strict: false,
            },
        );
        let edit = |delta| UiIntent::MutateItemProperty {
            item_index: index as i32,
            stat_id: 96,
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
        assert_eq!(reject(&mut s, edit(78)), "stat_value_out_of_range");
        apply(&mut s, UiIntent::Redo);
        if draft {
            apply(&mut s, UiIntent::ApplyItemForgeDraft);
        }
        let edited = s.to_save_bytes().unwrap();
        wire(&edited, index, None, 96, 31);
        wire(&edited, index, Some(0), 96, 10);
        let a = read(&base);
        let b = read(&edited);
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
        let mut expected = profile(&a[index]);
        for p in &mut expected {
            if p.0 == 96 {
                p.2 = 31;
                p.3 = 51;
            }
        }
        assert_eq!(profile(&b[index]), expected);
        let p = a[index]
            .properties
            .iter()
            .find(|p| p.stat_id == 96)
            .unwrap();
        assert_eq!(a[index].range, b[index].range);
        for bit in 0..base.len() as u64 * 8 {
            if !(64..128).contains(&bit) && !(p.range.end - 7..p.range.end).contains(&bit) {
                assert_eq!(bits(&base, bit, bit + 1), bits(&edited, bit, bit + 1));
            }
        }
        collateral(&edited);
        apply(&mut s, UiIntent::Undo);
        assert_eq!(s.to_save_bytes().unwrap(), base);
        apply(&mut s, UiIntent::Redo);
        assert_eq!(s.to_save_bytes().unwrap(), edited);
        apply(&mut s, edit(76));
        wire(&s.to_save_bytes().unwrap(), index, None, 96, 107);
        assert_eq!(reject(&mut s, edit(1)), "stat_value_out_of_range");
        apply(&mut s, edit(-127));
        wire(&s.to_save_bytes().unwrap(), index, None, 96, -20);
        wire(&s.to_save_bytes().unwrap(), index, Some(0), 96, 10);
        assert_eq!(reject(&mut s, edit(-1)), "stat_value_out_of_range");
        if draft {
            proof("set-speed-primary-edit.d2s", &edited);
        }
    }
    let mut cancel = EditorSession::from_bytes(&base, "set-speed-cancel.d2s").unwrap();
    apply(
        &mut cancel,
        UiIntent::OpenItemForgeDraft {
            item_index: index as i32,
        },
    );
    apply(
        &mut cancel,
        UiIntent::SetAffixRangeStrict {
            item_index: index as i32,
            stat_id: 96,
            param: 0,
            strict: false,
        },
    );
    apply(
        &mut cancel,
        UiIntent::MutateItemProperty {
            item_index: index as i32,
            stat_id: 96,
            delta: 1,
        },
    );
    apply(&mut cancel, UiIntent::DiscardItemForgeDraft);
    assert_eq!(cancel.to_save_bytes().unwrap(), base);
}
#[invariant_test]
fn bonus_only_speed_is_not_a_primary_target_and_invalid_requests_preserve_real_redo() {
    let (index, base) = manufactured(spec(10, "tgl", false));
    assert!(
        read(&base)[index]
            .properties
            .iter()
            .all(|p| p.stat_id != 93)
    );
    let mut s = EditorSession::from_bytes(&base, "set-speed-reject.d2s").unwrap();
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
            stat_id: 93,
            delta: 1,
        },
    );
    assert_eq!(
        reject(
            &mut s,
            UiIntent::ManufactureItem {
                spec: spec(18, "hax", false),
                target_container: ShopSpawnTarget::SpawnInventory
            }
        ),
        "template_base_mismatch"
    );
    let mut wrong = spec(18, "tbt", false);
    wrong.roll = ManufactureRollPolicy::RollUnique { values: vec![] };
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
fn manufacturing_history_and_reopen_removal_restore_exact_original_bytes() {
    for &(id, code) in &[
        (18, "tbt"),
        (10, "tgl"),
        (77, "amu"),
        (101, "uts"),
        (138, "utb"),
    ] {
        let mut s = EditorSession::from_bytes(CARRIER, "set-speed-history.d2s").unwrap();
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
        let mut reopened = EditorSession::from_bytes(&save, "set-speed-reopen.d2s").unwrap();
        apply(&mut reopened, UiIntent::DeleteItem { item_index: 8 });
        assert_eq!(reopened.to_save_bytes().unwrap(), CARRIER);
        apply(&mut reopened, UiIntent::Undo);
        assert_eq!(reopened.to_save_bytes().unwrap(), save);
    }
}
