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
    let mut session = EditorSession::from_bytes(CARRIER, "aura-carrier.d2s").unwrap();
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

fn spec(maximum: bool, explicit: bool) -> ManufactureItemSpec {
    ManufactureItemSpec {
        code: if explicit {
            "7cr".into()
        } else {
            String::new()
        },
        kind: ManufactureKind::ManufactureUnique { unique_id: 301 },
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
fn expected(level: i32, enhanced: i32, attributes: i32) -> Vec<(u32, u32, i32)> {
    vec![
        (0, 0, attributes),
        (1, 0, attributes),
        (2, 0, attributes),
        (3, 0, attributes),
        (17, 0, enhanced),
        (18, 0, enhanced),
        (52, 0, 250),
        (53, 0, 500),
        (54, 0, 250),
        (55, 0, 500),
        (56, 0, 250),
        (89, 0, 3),
        (93, 0, 30),
        (127, 0, 1),
        (151, 119, level),
        (511, 0, 0),
    ]
}
fn semantic(item: &Item) -> Vec<(u32, u32, i32)> {
    item.properties
        .iter()
        .map(|p| (p.stat_id, p.param, p.value))
        .collect()
}
fn wire(bytes: &[u8], index: usize, param: u32, level: i32) {
    let items = read(bytes);
    let p = items[index]
        .properties
        .iter()
        .find(|p| p.stat_id == 151)
        .unwrap();
    assert_eq!((p.param, p.value, p.raw_value), (param, level, level));
    assert!(p.is_verified() && !p.is_opaque && p.opaque_bits.is_none());
    assert_eq!(p.range.end - p.range.start, 23);
    let raw: Vec<_> = (0..9)
        .map(|b| 151 & (1 << b) != 0)
        .chain((0..9).map(|b| param & (1 << b) != 0))
        .chain((0..5).map(|b| level & (1 << b) != 0))
        .collect();
    assert_eq!(bits(bytes, p.range.start, p.range.end), raw);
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
        .find(|p| (p.stat_id, p.param) == (151, param))
        .unwrap()
        .clone()
}
fn only_aura_changed(
    base: &[u8],
    edited: &[u8],
    index: usize,
    param: u32,
    level: i32,
    value_field: bool,
) {
    let a = read(base);
    let b = read(edited);
    let p = a[index]
        .properties
        .iter()
        .find(|p| p.stat_id == 151)
        .unwrap();
    assert_eq!(a[index].range, b[index].range);
    let mut expected = profile(&a[index]);
    for r in &mut expected {
        if r.0 == 151 {
            r.1 = param;
            r.2 = level;
            r.3 = level;
        }
    }
    assert_eq!(profile(&b[index]), expected);
    wire(edited, index, param, level);
    collateral(edited);
    let selected = if value_field {
        p.range.end - 5..p.range.end
    } else {
        p.range.start + 9..p.range.start + 18
    };
    assert_eq!(base.len(), edited.len());
    for bit in 0..base.len() as u64 * 8 {
        if !(64..128).contains(&bit) && !selected.contains(&bit) {
            assert_eq!(bits(base, bit, bit + 1), bits(edited, bit, bit + 1));
        }
    }
}
fn convert(index: usize) -> UiIntent {
    UiIntent::ConvertItemToUnique {
        item_index: index as i32,
        unique_id: 301,
        allow_any_base: false,
    }
}
fn full_roll(level: i32, enhanced: i32, attributes: i32) -> ManufactureItemSpec {
    let mut recipe = spec(false, true);
    recipe.roll = ManufactureRollPolicy::RollUnique {
        values: vec![
            (1, 250),
            (2, enhanced),
            (3, level),
            (4, 250),
            (5, 30),
            (6, attributes),
            (7, 3),
            (8, 1),
        ],
    };
    recipe
}

#[invariant_test]
fn independent_factories_preserve_all_source_roles_and_23_bit_aura() {
    for maximum in [false, true] {
        let recipe = spec(maximum, true);
        let model = manufacture_v3_item(&recipe, 0xA1400001).unwrap();
        assert!(model.bits.is_empty() && model.segments.is_empty());
        let values = if maximum { (13, 270, 10) } else { (10, 230, 5) };
        assert_eq!(semantic(&model), expected(values.0, values.1, values.2));
        let (index, save) = manufactured(recipe);
        let (_, inferred) = manufactured(spec(maximum, false));
        assert_eq!(save, inferred);
        let parsed = read(&save);
        assert!(parsed[index].is_completely_parsed());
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
        wire(&save, index, 119, values.0);
        collateral(&save);
        proof(&format!("aura-factory-{maximum}.d2s"), &save);
    }
}

#[invariant_test]
fn direct_draft_source_conversions_match_factory_and_complete_history() {
    let mut normal = spec(false, true);
    normal.kind = ManufactureKind::ManufactureNormal;
    let (index, base) = manufactured(normal);
    let (_, expected) = manufactured(spec(false, true));
    for draft in [false, true] {
        let mut s = EditorSession::from_bytes(&base, "aura-convert.d2s").unwrap();
        if draft {
            apply(
                &mut s,
                UiIntent::OpenItemForgeDraft {
                    item_index: index as i32,
                },
            );
        }
        apply(&mut s, convert(index));
        if draft {
            assert_eq!(s.to_save_bytes().unwrap(), base);
            apply(&mut s, UiIntent::ApplyItemForgeDraft);
        }
        assert_eq!(s.to_save_bytes().unwrap(), expected);
        assert_eq!(
            semantic(&read(&expected)[index]),
            self::expected(10, 230, 5)
        );
        collateral(&expected);
        apply(&mut s, UiIntent::Undo);
        assert_eq!(s.to_save_bytes().unwrap(), base);
        apply(&mut s, UiIntent::Redo);
        assert_eq!(s.to_save_bytes().unwrap(), expected);
        apply(&mut s, convert(index));
        assert_eq!(s.to_save_bytes().unwrap(), expected);
        apply(&mut s, UiIntent::Undo);
        assert_eq!(s.to_save_bytes().unwrap(), expected);
        apply(&mut s, UiIntent::Undo);
        assert_eq!(s.to_save_bytes().unwrap(), base);
    }
    let mut cancel = EditorSession::from_bytes(&base, "aura-cancel.d2s").unwrap();
    apply(
        &mut cancel,
        UiIntent::OpenItemForgeDraft {
            item_index: index as i32,
        },
    );
    apply(&mut cancel, convert(index));
    apply(&mut cancel, UiIntent::DiscardItemForgeDraft);
    assert_eq!(cancel.to_save_bytes().unwrap(), base);
    let mut reopened = EditorSession::from_bytes(&expected, "aura-reopen.d2s").unwrap();
    apply(
        &mut reopened,
        UiIntent::DeleteItem {
            item_index: index as i32,
        },
    );
    assert_eq!(reopened.to_save_bytes().unwrap(), CARRIER);
}

#[invariant_test]
fn aura_level_edits_preserve_skill_key_and_all_other_bits_in_both_paths() {
    let (index, base) = manufactured(spec(false, true));
    let upper_edit = |delta| UiIntent::MutateItemProperty {
        item_index: index as i32,
        stat_id: 151,
        delta,
    };
    for draft in [false, true] {
        let mut upper = EditorSession::from_bytes(&base, "aura-strict.d2s").unwrap();
        if draft {
            apply(
                &mut upper,
                UiIntent::OpenItemForgeDraft {
                    item_index: index as i32,
                },
            );
        }
        apply(&mut upper, upper_edit(3));
        assert_eq!(
            reject(&mut upper, upper_edit(1)),
            "affix_stat_value_out_of_range"
        );
        if draft {
            assert_eq!(upper.to_save_bytes().unwrap(), base);
            apply(&mut upper, UiIntent::ApplyItemForgeDraft);
        }
        only_aura_changed(&base, &upper.to_save_bytes().unwrap(), index, 119, 13, true);
    }
    let mut observed = None;
    for draft in [false, true] {
        let mut s = EditorSession::from_bytes(&base, "aura-level.d2s").unwrap();
        if draft {
            apply(
                &mut s,
                UiIntent::OpenItemForgeDraft {
                    item_index: index as i32,
                },
            );
        }
        let edit = |delta| UiIntent::MutateItemProperty {
            item_index: index as i32,
            stat_id: 151,
            delta,
        };
        let p = view(&s, index, 119);
        assert_eq!(
            (p.affix_min_value, p.affix_max_value, p.param_bits),
            (Some(10), Some(13), 9)
        );
        assert!(p.affix_range_strict && p.affix_source.is_some());
        apply(
            &mut s,
            UiIntent::SetAffixRangeStrict {
                item_index: index as i32,
                stat_id: 151,
                param: 119,
                strict: false,
            },
        );
        apply(&mut s, edit(4));
        if draft {
            assert_eq!(s.to_save_bytes().unwrap(), base);
            apply(&mut s, UiIntent::ApplyItemForgeDraft);
        }
        let edited = s.to_save_bytes().unwrap();
        only_aura_changed(&base, &edited, index, 119, 14, true);
        if let Some(other) = &observed {
            assert_eq!(&edited, other);
        } else {
            observed = Some(edited.clone());
        }
        apply(&mut s, UiIntent::Undo);
        assert_eq!(s.to_save_bytes().unwrap(), base);
        apply(&mut s, UiIntent::Redo);
        assert_eq!(s.to_save_bytes().unwrap(), edited);
        apply(&mut s, edit(17));
        wire(&s.to_save_bytes().unwrap(), index, 119, 31);
        assert_eq!(reject(&mut s, edit(1)), "stat_value_out_of_range");
        proof(&format!("aura-level-{draft}.d2s"), &edited);
    }
}

#[invariant_test]
fn aura_key_edits_change_only_nine_bits_and_restore_source_ownership() {
    let (index, base) = manufactured(spec(false, true));
    let mut observed = None;
    for draft in [false, true] {
        let mut s = EditorSession::from_bytes(&base, "aura-param.d2s").unwrap();
        if draft {
            apply(
                &mut s,
                UiIntent::OpenItemForgeDraft {
                    item_index: index as i32,
                },
            );
        }
        let edit = |param| UiIntent::SetItemPropertyParam {
            item_index: index as i32,
            stat_id: 151,
            param,
        };
        assert_eq!(reject(&mut s, edit(512)), "stat_param_out_of_range");
        apply(&mut s, edit(122));
        let p = view(&s, index, 122);
        assert_eq!((p.affix_min_value, p.affix_max_value), (None, None));
        assert!(p.affix_source.is_none());
        if draft {
            assert_eq!(s.to_save_bytes().unwrap(), base);
            apply(&mut s, UiIntent::ApplyItemForgeDraft);
        }
        let edited = s.to_save_bytes().unwrap();
        only_aura_changed(&base, &edited, index, 122, 10, false);
        if let Some(other) = &observed {
            assert_eq!(&edited, other);
        } else {
            observed = Some(edited.clone());
        }
        apply(&mut s, UiIntent::Undo);
        assert_eq!(s.to_save_bytes().unwrap(), base);
        apply(&mut s, UiIntent::Redo);
        assert_eq!(s.to_save_bytes().unwrap(), edited);
        apply(&mut s, edit(119));
        assert_eq!(s.to_save_bytes().unwrap(), base);
        let p = view(&s, index, 119);
        assert_eq!((p.affix_min_value, p.affix_max_value), (Some(10), Some(13)));
        proof(&format!("aura-param-{draft}.d2s"), &edited);
    }
}

#[invariant_test]
fn complete_source_rolls_keep_aura_ed_and_attribute_selections_independent() {
    let recipe = full_roll(13, 230, 10);
    let model = manufacture_v3_item(&recipe, 0xA1400001).unwrap();
    assert!(model.bits.is_empty() && model.segments.is_empty());
    assert_eq!(semantic(&model), expected(13, 230, 10));
    let (index, save) = manufactured(recipe);
    assert_eq!(profile(&read(&save)[index]), profile(&model));
    wire(&save, index, 119, 13);
    collateral(&save);
    proof("aura-mixed.d2s", &save);
}

#[invariant_test]
fn invalid_complete_rolls_keys_and_bases_preserve_actual_redo_atomically() {
    let (index, base) = manufactured(spec(false, true));
    let mut s = EditorSession::from_bytes(&base, "aura-negative.d2s").unwrap();
    apply(
        &mut s,
        UiIntent::DeleteItem {
            item_index: index as i32,
        },
    );
    let redo = s.to_save_bytes().unwrap();
    apply(&mut s, UiIntent::Undo);
    assert_eq!(s.to_save_bytes().unwrap(), base);
    for level in [9, 14, 32] {
        assert_eq!(
            reject(
                &mut s,
                UiIntent::ManufactureItem {
                    spec: full_roll(level, 230, 5),
                    target_container: ShopSpawnTarget::SpawnInventory
                }
            ),
            "roll_out_of_range"
        );
    }
    for duplicate in [false, true] {
        let mut recipe = full_roll(10, 230, 5);
        if let ManufactureRollPolicy::RollUnique { values } = &mut recipe.roll {
            if duplicate {
                values.push((3, 10));
            } else {
                values.pop();
            }
        }
        assert_eq!(
            reject(
                &mut s,
                UiIntent::ManufactureItem {
                    spec: recipe,
                    target_container: ShopSpawnTarget::SpawnInventory
                }
            ),
            "invalid_roll_slots"
        );
    }
    let mut wrong = spec(false, true);
    wrong.code = "bwn".into();
    assert_eq!(
        reject(
            &mut s,
            UiIntent::ManufactureItem {
                spec: wrong,
                target_container: ShopSpawnTarget::SpawnInventory
            }
        ),
        "template_base_mismatch"
    );
    assert_eq!(
        reject(
            &mut s,
            UiIntent::ConvertItemToUnique {
                item_index: index as i32,
                unique_id: 12,
                allow_any_base: false
            }
        ),
        "unique_base_mismatch"
    );
    assert_eq!(
        reject(
            &mut s,
            UiIntent::SetItemPropertyParam {
                item_index: index as i32,
                stat_id: 151,
                param: 512
            }
        ),
        "stat_param_out_of_range"
    );
    apply(&mut s, UiIntent::Redo);
    assert_eq!(s.to_save_bytes().unwrap(), redo);
}
