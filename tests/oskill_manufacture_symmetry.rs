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
fn convert(index: usize, id: i32) -> UiIntent {
    UiIntent::ConvertItemToUnique {
        item_index: index as i32,
        unique_id: id,
        allow_any_base: false,
    }
}

#[invariant_test]
fn source_factories_keep_all_skill_keys_and_six_bit_levels() {
    for &(id, code, skills) in PROFILES {
        for maximum in [false, true] {
            let recipe = spec(id, code, maximum);
            let model = manufacture_v3_item(&recipe, 0xA1260001).unwrap();
            assert!(model.bits.is_empty() && model.segments.is_empty());
            let (index, save) = manufactured(recipe);
            let (_, inferred) = manufactured(spec(id, "", maximum));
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
            let expected: Vec<_> = skills
                .iter()
                .map(|&(skill, min, max)| (skill, if maximum { max } else { min }))
                .collect();
            assert_eq!(
                parsed[index]
                    .properties
                    .iter()
                    .filter(|p| p.stat_id == 97)
                    .map(|p| (p.param, p.value))
                    .collect::<Vec<_>>(),
                expected
            );
            for &(skill, min, max) in skills {
                wire(&save, index, skill, if maximum { max } else { min });
            }
            collateral(&save);
            proof(&format!("oskill-{id}-{maximum}.d2s"), &save);
        }
    }
}
#[invariant_test]
fn direct_draft_conversion_matches_independent_factories_and_history() {
    for &(id, code, skills) in PROFILES {
        let mut normal = spec(id, code, false);
        normal.kind = if code == "rin" {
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
            let mut s = EditorSession::from_bytes(&base, "oskill-convert.d2s").unwrap();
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
            assert_eq!(
                s.to_save_bytes().unwrap(),
                expected,
                "unique {id} draft {draft}"
            );
            for &(skill, min, _) in skills {
                wire(&expected, index, skill, min);
            }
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
        let mut cancel = EditorSession::from_bytes(&base, "oskill-cancel.d2s").unwrap();
        apply(
            &mut cancel,
            UiIntent::OpenItemForgeDraft {
                item_index: index as i32,
            },
        );
        apply(&mut cancel, convert(index, id));
        apply(&mut cancel, UiIntent::DiscardItemForgeDraft);
        assert_eq!(cancel.to_save_bytes().unwrap(), base);
        let mut reopened = EditorSession::from_bytes(&expected, "oskill-reopen.d2s").unwrap();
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
fn keyed_numeric_edit_preserves_peer_skills_and_unrelated_bits() {
    let (index, base) = manufactured(spec(355, "bac", false));
    let mut s = EditorSession::from_bytes(&base, "oskill-edit.d2s").unwrap();
    let mutate = |delta| UiIntent::EditItemProperty {
        item_index: index as i32,
        stat_id: 97,
        param: 223,
        edit: ItemPropertyEdit::AdjustPropertyValue { delta },
    };
    assert_eq!(reject(&mut s, mutate(4)), "affix_stat_value_out_of_range");
    apply(
        &mut s,
        UiIntent::SetAffixRangeStrict {
            item_index: index as i32,
            stat_id: 97,
            param: 223,
            strict: false,
        },
    );
    apply(&mut s, mutate(15));
    let edited = s.to_save_bytes().unwrap();
    wire(&edited, index, 223, 18);
    wire(&edited, index, 224, 3);
    wire(&edited, index, 232, 3);
    collateral(&edited);
    let a = read(&base);
    let b = read(&edited);
    assert_eq!(a[index].range, b[index].range);
    let p = a[index]
        .properties
        .iter()
        .find(|p| (p.stat_id, p.param) == (97, 223))
        .unwrap();
    let mut expected = profile(&a[index]);
    for r in &mut expected {
        if (r.0, r.1) == (97, 223) {
            r.2 = 18;
            r.3 = 18;
        }
    }
    assert_eq!(profile(&b[index]), expected);
    for bit in 0..base.len() as u64 * 8 {
        if !(64..128).contains(&bit) && !(p.range.end - 6..p.range.end).contains(&bit) {
            assert_eq!(bits(&base, bit, bit + 1), bits(&edited, bit, bit + 1));
        }
    }
    apply(&mut s, UiIntent::Undo);
    assert_eq!(s.to_save_bytes().unwrap(), base);
    apply(&mut s, UiIntent::Redo);
    assert_eq!(s.to_save_bytes().unwrap(), edited);
    apply(&mut s, mutate(45));
    wire(&s.to_save_bytes().unwrap(), index, 223, 63);
    let _ = reject(&mut s, mutate(1));
    proof("oskill-keyed-edit.d2s", &edited);
}
#[invariant_test]
fn complete_roll_and_context_rejections_preserve_actual_redo() {
    let (index, save) = manufactured(spec(353, "7gs", false));
    let mut s = EditorSession::from_bytes(&save, "oskill-reject.d2s").unwrap();
    apply(
        &mut s,
        UiIntent::DeleteItem {
            item_index: index as i32,
        },
    );
    let redo = s.to_save_bytes().unwrap();
    apply(&mut s, UiIntent::Undo);
    let template = d2r_core::data::unique_construction::UNIQUE_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == 353)
        .unwrap();
    let target = template
        .primary
        .iter()
        .find(|m| m.code == "oskill")
        .unwrap()
        .slot;
    for value in [11, 19, 64] {
        let mut recipe = spec(353, "7gs", false);
        recipe.roll = ManufactureRollPolicy::RollUnique {
            values: template
                .primary
                .iter()
                .map(|m| {
                    (
                        m.slot,
                        if m.slot == target {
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
                spec: spec(353, "rin", false),
                target_container: ShopSpawnTarget::SpawnInventory
            }
        ),
        "template_base_mismatch"
    );
    assert_eq!(reject(&mut s, convert(index, 331)), "unique_base_mismatch");
    apply(&mut s, UiIntent::Redo);
    assert_eq!(s.to_save_bytes().unwrap(), redo);
}
