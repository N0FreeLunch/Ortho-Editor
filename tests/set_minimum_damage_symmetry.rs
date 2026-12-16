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
const PROFILES: &[(i32, &str, i32)] = &[(12, "tbl", 5), (13, "bsd", 10), (42, "gwn", 8)];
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
fn profile(item: &Item) -> Vec<(u32, u32, i32, i32)> {
    item.properties
        .iter()
        .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
        .collect()
}
fn lists(item: &Item) -> Vec<Vec<(u32, u32, i32, i32)>> {
    item.set_attributes
        .iter()
        .map(|s| {
            s.iter()
                .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
                .collect()
        })
        .collect()
}
fn wire(bytes: &[u8], index: usize, id: u32, value: i32) {
    let items = read(bytes);
    let p = items[index]
        .properties
        .iter()
        .find(|p| (p.stat_id, p.param) == (id, 0))
        .unwrap();
    assert_eq!((p.value, p.raw_value), (value, value));
    assert!(p.is_verified() && !p.is_opaque && p.opaque_bits.is_none());
    assert_eq!(p.range.end - p.range.start, 15);
    let expected: Vec<_> = (0..9)
        .map(|b| id & (1 << b) != 0)
        .chain((0..6).map(|b| value & (1 << b) != 0))
        .collect();
    assert_eq!(bits(bytes, p.range.start, p.range.end), expected);
}
fn target(item: &Item, id: i32, value: i32) {
    let expected = match id {
        12 => vec![(21, 0, value), (23, 0, value), (31, 0, 25), (159, 0, value)],
        13 => vec![(21, 0, value), (93, 0, 20)],
        42 => vec![(21, 0, value), (83, 2, 1)],
        _ => unreachable!(),
    };
    assert_eq!(
        item.properties
            .iter()
            .filter(|p| p.stat_id != 511)
            .map(|p| (p.stat_id, p.param, p.value))
            .collect::<Vec<_>>(),
        expected
    );
    let bonus = match id {
        12 => (2, 0, 10),
        13 => (224, 0, 10),
        42 => (224, 0, 20),
        _ => unreachable!(),
    };
    assert_eq!(item.set_attributes.len(), 1);
    assert_eq!(
        item.set_attributes[0]
            .iter()
            .filter(|p| p.stat_id != 511)
            .map(|p| (p.stat_id, p.param, p.value))
            .collect::<Vec<_>>(),
        vec![bonus]
    );
    assert_eq!(item.set_list_count, 1);
    assert_eq!(
        item.body
            .d2r_v3_auxiliary
            .as_ref()
            .unwrap()
            .set_property_flags,
        Some([true, false, false, false, false])
    );
    assert!(item.is_completely_parsed());
}
fn spawn(recipe: ManufactureItemSpec) -> UiIntent {
    UiIntent::ManufactureItem {
        spec: recipe,
        target_container: ShopSpawnTarget::SpawnInventory,
    }
}
fn free(index: usize) -> UiIntent {
    UiIntent::SetAffixRangeStrict {
        item_index: index as i32,
        stat_id: 21,
        param: 0,
        strict: false,
    }
}
fn mutate(index: usize, delta: i32) -> UiIntent {
    UiIntent::MutateItemProperty {
        item_index: index as i32,
        stat_id: 21,
        delta,
    }
}
#[invariant_test]
fn complete_factories_select_host_channels_and_preserve_separated_wire_records() {
    for &(id, code, value) in PROFILES {
        for maximum in [false, true] {
            let (index, explicit) = manufactured(spec(id, code, maximum));
            for inferred in [false, true] {
                let recipe = spec(id, if inferred { "" } else { code }, maximum);
                let model = manufacture_v3_item(&recipe, 0xA1330001).unwrap();
                assert!(model.bits.is_empty() && model.segments.is_empty());
                let (_, save) = manufactured(recipe);
                assert_eq!(save, explicit);
                let parsed = read(&save);
                let item = &parsed[index];
                target(item, id, value);
                assert_eq!(profile(item), profile(&model));
                assert_eq!(lists(item), lists(&model));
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
                let channels = if id == 12 {
                    vec![21, 23, 159]
                } else {
                    vec![21]
                };
                assert_eq!(
                    item.properties
                        .iter()
                        .filter(|p| matches!(p.stat_id, 21 | 23 | 159))
                        .map(|p| p.stat_id)
                        .collect::<Vec<_>>(),
                    channels
                );
                for channel in channels {
                    wire(&save, index, channel, value);
                }
                if id == 12 {
                    let field = |id| {
                        item.properties
                            .iter()
                            .find(|p| p.stat_id == id)
                            .unwrap()
                            .range
                            .clone()
                    };
                    assert!(field(23).end <= field(31).start && field(31).end <= field(159).start);
                }
                collateral(&save);
                assert_eq!(
                    EditorSession::from_bytes(&save, "set-min-factory.d2s")
                        .unwrap()
                        .to_save_bytes()
                        .unwrap(),
                    save
                );
                proof(
                    &format!("set-min-factory-{id}-{maximum}-{inferred}.d2s"),
                    &save,
                );
            }
        }
    }
}
#[invariant_test]
fn manufacturing_history_reopen_and_delete_restore_the_exact_carrier() {
    let index = read(CARRIER).len();
    for &(id, code, _) in PROFILES {
        let (_, expected) = manufactured(spec(id, code, false));
        let mut s = EditorSession::from_bytes(CARRIER, "set-min-history.d2s").unwrap();
        apply(&mut s, spawn(spec(id, "", false)));
        assert_eq!(s.to_save_bytes().unwrap(), expected);
        apply(&mut s, UiIntent::Undo);
        assert_eq!(s.to_save_bytes().unwrap(), CARRIER);
        apply(&mut s, UiIntent::Redo);
        assert_eq!(s.to_save_bytes().unwrap(), expected);
        let mut reopened = EditorSession::from_bytes(&expected, "set-min-reopen.d2s").unwrap();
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
        collateral(&expected);
        proof(&format!("set-min-history-{id}.d2s"), &expected);
    }
}
#[invariant_test]
fn free_direct_and_draft_edits_change_only_one_six_bit_value() {
    for &(id, code, value) in PROFILES {
        let (index, base) = manufactured(spec(id, code, false));
        for draft in [false, true] {
            let mut s = EditorSession::from_bytes(&base, "set-min-numeric.d2s").unwrap();
            if draft {
                apply(
                    &mut s,
                    UiIntent::OpenItemForgeDraft {
                        item_index: index as i32,
                    },
                );
            }
            apply(&mut s, free(index));
            assert_eq!(s.to_save_bytes().unwrap(), base);
            apply(&mut s, mutate(index, 63 - value));
            apply(&mut s, UiIntent::Undo);
            assert_eq!(s.to_save_bytes().unwrap(), base);
            let state = s.project();
            assert!(if draft {
                state.active_item_draft.unwrap().can_redo
            } else {
                state.can_redo
            });
            for delta in [64, -100] {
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
            let p = a[index]
                .properties
                .iter()
                .find(|p| p.stat_id == 21)
                .unwrap();
            assert_eq!(a[index].range, b[index].range);
            assert_eq!(lists(&a[index]), lists(&b[index]));
            let mut expected = profile(&a[index]);
            for row in &mut expected {
                if (row.0, row.1) == (21, 0) {
                    row.2 = 63;
                    row.3 = 63;
                }
            }
            assert_eq!(profile(&b[index]), expected);
            wire(&edited, index, 21, 63);
            if id == 12 {
                wire(&edited, index, 23, value);
                wire(&edited, index, 159, value);
            }
            for bit in 0..base.len() as u64 * 8 {
                if !(64..128).contains(&bit) && !(p.range.end - 6..p.range.end).contains(&bit) {
                    assert_eq!(bits(&base, bit, bit + 1), bits(&edited, bit, bit + 1));
                }
            }
            collateral(&edited);
            apply(&mut s, UiIntent::Undo);
            assert_eq!(s.to_save_bytes().unwrap(), base);
            apply(&mut s, UiIntent::Redo);
            assert_eq!(s.to_save_bytes().unwrap(), edited);
            apply(&mut s, mutate(index, value - 63));
            assert_eq!(s.to_save_bytes().unwrap(), base);
            let mut reopened =
                EditorSession::from_bytes(&edited, "set-min-numeric-reopen.d2s").unwrap();
            apply(&mut reopened, free(index));
            apply(&mut reopened, mutate(index, value - 63));
            assert_eq!(reopened.to_save_bytes().unwrap(), base);
            proof(&format!("set-min-edit-{id}-{draft}.d2s"), &edited);
        }
        let mut cancel = EditorSession::from_bytes(&base, "set-min-cancel.d2s").unwrap();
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
}
#[invariant_test]
fn source_roll_and_context_rejections_preserve_actual_remaining_redo() {
    let (index, base) = manufactured(spec(12, "tbl", false));
    let mut s = EditorSession::from_bytes(&base, "set-min-reject.d2s").unwrap();
    apply(
        &mut s,
        UiIntent::DeleteItem {
            item_index: index as i32,
        },
    );
    let redo = s.to_save_bytes().unwrap();
    apply(&mut s, UiIntent::Undo);
    for &(id, code, _) in PROFILES {
        assert_eq!(
            reject(&mut s, spawn(spec(id, "cap", false))),
            "template_base_mismatch"
        );
        let mut wrong = spec(id, code, false);
        wrong.roll = ManufactureRollPolicy::RollUnique {
            values: vec![(1, 1)],
        };
        assert_eq!(reject(&mut s, spawn(wrong)), "unique_roll_quality");
        let source = d2r_core::data::set_construction::SET_CREATION_TEMPLATES
            .iter()
            .find(|t| t.id == id as u32)
            .unwrap();
        let mut normal = spec(id, code, false);
        normal.kind = ManufactureKind::ManufactureNormal;
        let primary = source
            .primary
            .iter()
            .map(|m| {
                (
                    m.slot,
                    m.source_min.unwrap() + i32::from(m.code == "dmg-min"),
                )
            })
            .collect();
        let rolls = SetTemplateRoll {
            primary: AffixRoll::Values(primary),
            ..Default::default()
        };
        assert_eq!(
            ItemBuilder::with_item(manufacture_v3_item(&normal, 0xA1330001).unwrap())
                .generated_set_template(id as u16, &rolls)
                .unwrap_err()
                .code,
            "roll_out_of_range"
        );
        let bonus = source.bonuses[0]
            .iter()
            .map(|m| (m.slot, m.stats[0].min + 1))
            .collect();
        let mut rolls = SetTemplateRoll::default();
        rolls.bonuses[0] = AffixRoll::Values(bonus);
        assert_eq!(
            ItemBuilder::with_item(manufacture_v3_item(&normal, 0xA1330001).unwrap())
                .generated_set_template(id as u16, &rolls)
                .unwrap_err()
                .code,
            "roll_out_of_range"
        );
        let mut unidentified = manufacture_v3_item(&normal, 0xA1330001).unwrap();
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
