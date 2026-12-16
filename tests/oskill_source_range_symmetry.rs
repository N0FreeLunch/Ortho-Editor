use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{HuffmanTree, Item};
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy, manufacture_v3_item,
};
use d2r_core::projection::{EditorSession, ItemPropertyEdit, ShopSpawnTarget, UiIntent};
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

const PROFILES: &[(i32, &str, &[(u32, i32, i32)])] = &[
    (331, "6sw", &[(22, 3, 5)]),
    (347, "pae", &[(62, 10, 10)]),
    (353, "7gs", &[(41, 12, 18)]),
    (355, "bac", &[(223, 3, 6), (224, 3, 6), (232, 3, 6)]),
    (365, "7ls", &[(230, 7, 14)]),
    (415, "rin", &[(411, 1, 1)]),
];
fn spec(id: i32, code: &str, maximum: bool) -> ManufactureItemSpec {
    ManufactureItemSpec {
        code: code.into(),
        kind: ManufactureKind::ManufactureUnique { unique_id: id },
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
fn wire(bytes: &[u8], index: usize, param: u32, value: i32) {
    let items = read(bytes);
    let p = items[index]
        .properties
        .iter()
        .find(|p| p.stat_id == 97 && p.param == param)
        .unwrap();
    assert_eq!((p.value, p.raw_value), (value, value));
    assert!(p.is_verified() && !p.is_opaque && p.opaque_bits.is_none());
    assert_eq!(p.range.end - p.range.start, 24);
    let expected: Vec<_> = (0..9)
        .map(|b| 97 & (1 << b) != 0)
        .chain((0..9).map(|b| param & (1 << b) != 0))
        .chain((0..6).map(|b| value & (1 << b) != 0))
        .collect();
    assert_eq!(bits(bytes, p.range.start, p.range.end), expected);
}
fn edit(index: usize, param: i32, delta: i32) -> UiIntent {
    UiIntent::EditItemProperty {
        item_index: index as i32,
        stat_id: 97,
        param,
        edit: ItemPropertyEdit::AdjustPropertyValue { delta },
    }
}
fn view(s: &EditorSession, index: usize, param: i32) -> d2r_core::projection::ItemPropertyView {
    let v = s.project();
    let card = if let Some(d) = &v.active_item_draft {
        &d.card
    } else {
        &v.items[index]
    };
    card.detailed_properties
        .iter()
        .find(|p| (p.stat_id, p.param) == (97, param))
        .unwrap()
        .clone()
}
fn only_value_changed(base: &[u8], edited: &[u8], index: usize, param: u32, value: i32) {
    let a = read(base);
    let b = read(edited);
    let p = a[index]
        .properties
        .iter()
        .find(|p| (p.stat_id, p.param) == (97, param))
        .unwrap();
    assert_eq!(a[index].range, b[index].range);
    let mut expected = profile(&a[index]);
    for r in &mut expected {
        if (r.0, r.1) == (97, param) {
            r.2 = value;
            r.3 = value;
        }
    }
    assert_eq!(profile(&b[index]), expected);
    wire(edited, index, param, value);
    collateral(edited);
    for bit in 0..base.len() as u64 * 8 {
        if !(64..128).contains(&bit) && !(p.range.end - 6..p.range.end).contains(&bit) {
            assert_eq!(bits(base, bit, bit + 1), bits(edited, bit, bit + 1));
        }
    }
}
#[invariant_test]
fn strict_ranges_cover_all_eight_source_keys() {
    let (index, save) = manufactured(spec(355, "bac", false));
    let mut baseline = EditorSession::from_bytes(&save, "range-baseline.d2s").unwrap();
    assert_eq!(
        reject(&mut baseline, edit(index, 224, 4)),
        "affix_stat_value_out_of_range"
    );
    for &(id, code, skills) in PROFILES {
        for maximum in [false, true] {
            let (index, save) = manufactured(spec(id, code, maximum));
            for &(param, min, max) in skills {
                let mut s = EditorSession::from_bytes(&save, "range-key.d2s").unwrap();
                let p = view(&s, index, param as i32);
                assert_eq!(
                    (p.affix_min_value, p.affix_max_value),
                    (Some(min), Some(max)),
                    "source bounds97/{param}"
                );
                assert!(p.affix_source.is_some() && p.affix_range_strict);
                assert_eq!((p.min_value, p.max_value, p.param_bits), (0, 63, 9));
                for invalid in [min - 1, max + 1] {
                    assert_eq!(
                        reject(&mut s, edit(index, param as i32, invalid - p.value)),
                        "affix_stat_value_out_of_range"
                    );
                }
                let target = if maximum { min } else { max };
                apply(&mut s, edit(index, param as i32, target - p.value));
                wire(&s.to_save_bytes().unwrap(), index, param, target);
            }
        }
    }
}
#[invariant_test]
fn free_range_is_owned_by_one_full_key_and_preserves_other_skills() {
    let (index, base) = manufactured(spec(355, "bac", false));
    let mut s = EditorSession::from_bytes(&base, "range-free.d2s").unwrap();
    apply(
        &mut s,
        UiIntent::SetAffixRangeStrict {
            item_index: index as i32,
            stat_id: 97,
            param: 224,
            strict: false,
        },
    );
    assert!(!view(&s, index, 224).affix_range_strict);
    assert!(view(&s, index, 223).affix_range_strict && view(&s, index, 232).affix_range_strict);
    apply(&mut s, edit(index, 224, 4));
    let edited = s.to_save_bytes().unwrap();
    only_value_changed(&base, &edited, index, 224, 7);
    assert_eq!(
        reject(&mut s, edit(index, 223, 4)),
        "affix_stat_value_out_of_range"
    );
    assert_eq!(
        reject(&mut s, edit(index, 232, 4)),
        "affix_stat_value_out_of_range"
    );
    apply(&mut s, UiIntent::Undo);
    assert_eq!(s.to_save_bytes().unwrap(), base);
    apply(&mut s, UiIntent::Redo);
    assert_eq!(s.to_save_bytes().unwrap(), edited);
    proof("skill-range-free224.d2s", &edited);
    let reopened = EditorSession::from_bytes(&edited, "range-free-reopen.d2s").unwrap();
    let p = view(&reopened, index, 224);
    assert_eq!(
        (p.value, p.affix_min_value, p.affix_max_value),
        (7, Some(3), Some(6))
    );
}
#[invariant_test]
fn direct_and_draft_ranges_preserve_actual_redo_and_numeric_bit_boundaries() {
    let (index, base) = manufactured(spec(355, "bac", false));
    for param in [223, 224, 232] {
        for draft in [false, true] {
            let mut s = EditorSession::from_bytes(&base, "range-draft.d2s").unwrap();
            if draft {
                apply(
                    &mut s,
                    UiIntent::OpenItemForgeDraft {
                        item_index: index as i32,
                    },
                );
            }
            apply(&mut s, edit(index, param, 3));
            assert_eq!(view(&s, index, param).value, 6);
            if draft {
                assert_eq!(s.to_save_bytes().unwrap(), base);
            }
            apply(&mut s, UiIntent::Undo);
            assert_eq!(view(&s, index, param).value, 3);
            let v = s.project();
            assert!(if draft {
                v.active_item_draft.unwrap().can_redo
            } else {
                v.can_redo
            });
            assert_eq!(
                reject(&mut s, edit(index, param, 4)),
                "affix_stat_value_out_of_range"
            );
            apply(&mut s, UiIntent::Redo);
            assert_eq!(view(&s, index, param).value, 6);
            if draft {
                apply(&mut s, UiIntent::ApplyItemForgeDraft);
            }
            let edited = s.to_save_bytes().unwrap();
            only_value_changed(&base, &edited, index, param as u32, 6);
            apply(&mut s, UiIntent::Undo);
            assert_eq!(s.to_save_bytes().unwrap(), base);
            apply(&mut s, UiIntent::Redo);
            assert_eq!(s.to_save_bytes().unwrap(), edited);
            apply(&mut s, edit(index, param, 0));
            assert_eq!(s.to_save_bytes().unwrap(), edited);
            if draft {
                proof(&format!("skill-range-draft-{param}.d2s"), &edited);
            }
        }
    }
    let mut cancel = EditorSession::from_bytes(&base, "range-cancel.d2s").unwrap();
    apply(
        &mut cancel,
        UiIntent::OpenItemForgeDraft {
            item_index: index as i32,
        },
    );
    apply(&mut cancel, edit(index, 232, 3));
    apply(&mut cancel, UiIntent::DiscardItemForgeDraft);
    assert_eq!(cancel.to_save_bytes().unwrap(), base);
}
#[invariant_test]
fn changed_skill_parameter_does_not_borrow_a_legacy_zero_wildcard_source() {
    let (index, base) = manufactured(spec(415, "rin", false));
    let mut s = EditorSession::from_bytes(&base, "range-identity.d2s").unwrap();
    let old = view(&s, index, 411);
    assert_eq!(
        (old.affix_min_value, old.affix_max_value),
        (Some(1), Some(1))
    );
    apply(
        &mut s,
        UiIntent::EditItemProperty {
            item_index: index as i32,
            stat_id: 97,
            param: 411,
            edit: ItemPropertyEdit::ChangePropertyParam { new_param: 41 },
        },
    );
    let edited = s.to_save_bytes().unwrap();
    let p = view(&s, index, 41);
    assert_eq!(
        (
            p.value,
            p.affix_source,
            p.affix_min_value,
            p.affix_max_value
        ),
        (1, None, None, None)
    );
    assert!(!p.affix_range_strict);
    wire(&edited, index, 41, 1);
    collateral(&edited);
    let a = read(&base);
    let b = read(&edited);
    let old = a[index]
        .properties
        .iter()
        .find(|p| (p.stat_id, p.param) == (97, 411))
        .unwrap();
    let mut expected = profile(&a[index]);
    for r in &mut expected {
        if (r.0, r.1) == (97, 411) {
            r.1 = 41;
        }
    }
    assert_eq!(profile(&b[index]), expected);
    for bit in 0..base.len() as u64 * 8 {
        if !(64..128).contains(&bit) && !(old.range.start + 9..old.range.start + 18).contains(&bit)
        {
            assert_eq!(bits(&base, bit, bit + 1), bits(&edited, bit, bit + 1));
        }
    }
    apply(&mut s, UiIntent::Undo);
    assert_eq!(s.to_save_bytes().unwrap(), base);
    assert_eq!(view(&s, index, 411).affix_min_value, Some(1));
    apply(&mut s, UiIntent::Redo);
    assert_eq!(s.to_save_bytes().unwrap(), edited);
    proof("skill-range-changed-key.d2s", &edited);
    let reopened = EditorSession::from_bytes(&edited, "range-changed-reopen.d2s").unwrap();
    assert!(view(&reopened, index, 41).affix_source.is_none());
}
