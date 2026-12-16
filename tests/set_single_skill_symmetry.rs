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
    let mut session = EditorSession::from_bytes(CARRIER, "set-skill-carrier.d2s").unwrap();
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
        kind: ManufactureKind::ManufactureSet { set_item_id: 78 },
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
fn logical(item: &Item) -> Vec<(u32, u32, i32)> {
    item.properties
        .iter()
        .filter(|p| p.stat_id != 511)
        .map(|p| (p.stat_id, p.param, p.value))
        .collect()
}
fn wire(bytes: &[u8], index: usize, skill: u32, value: i32) {
    let items = read(bytes);
    let p = items[index]
        .properties
        .iter()
        .find(|p| (p.stat_id, p.param) == (107, skill))
        .unwrap();
    assert_eq!((p.value, p.raw_value), (value, value));
    assert!(p.is_verified() && !p.is_opaque && p.opaque_bits.is_none());
    assert_eq!(p.range.end - p.range.start, 21);
    let expected: Vec<_> = (0..9)
        .map(|b| 107 & (1 << b) != 0)
        .chain((0..9).map(|b| skill & (1 << b) != 0))
        .chain((0..3).map(|b| value & (1 << b) != 0))
        .collect();
    assert_eq!(bits(bytes, p.range.start, p.range.end), expected);
}
fn edit(index: usize, skill: i32, bonus: i32) -> UiIntent {
    UiIntent::SetItemSingleSkillBonus {
        item_index: index as i32,
        skill_id: skill,
        bonus,
    }
}
fn spawn(recipe: ManufactureItemSpec) -> UiIntent {
    UiIntent::ManufactureItem {
        spec: recipe,
        target_container: ShopSpawnTarget::SpawnInventory,
    }
}
fn assert_target(item: &Item, levels: [i32; 3]) {
    assert_eq!(
        logical(item),
        vec![
            (1, 0, 10),
            (7, 0, 57),
            (9, 0, 77),
            (105, 0, 20),
            (107, 61, levels[0]),
            (107, 63, levels[1]),
            (107, 65, levels[2])
        ]
    );
    let actual: Vec<_> = item
        .set_attributes
        .iter()
        .map(|list| {
            list.iter()
                .filter(|p| p.stat_id != 511)
                .map(|p| (p.stat_id, p.param, p.value))
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(
        actual,
        vec![
            vec![(83, 1, 1)],
            vec![(333, 0, 15)],
            vec![(334, 0, 15)],
            vec![(331, 0, 15)],
        ]
    );
    assert_eq!(item.set_list_count, 4);
    assert_eq!(
        item.body
            .d2r_v3_auxiliary
            .as_ref()
            .unwrap()
            .set_property_flags,
        Some([true, true, true, true, false])
    );
    assert!(item.is_completely_parsed());
}
#[invariant_test]
fn source_factories_reparse_all_three_keys_companions_and_independent_wire() {
    for maximum in [false, true] {
        let (index, explicit) = manufactured(spec("oba", maximum));
        for inferred in [false, true] {
            let recipe = spec(if inferred { "" } else { "oba" }, maximum);
            let model = manufacture_v3_item(&recipe, 0xA1320001).unwrap();
            assert!(model.bits.is_empty() && model.segments.is_empty());
            let (_, save) = manufactured(recipe);
            assert_eq!(save, explicit);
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
            let value = if maximum { 2 } else { 1 };
            assert_target(target, [value; 3]);
            for skill in [61, 63, 65] {
                wire(&save, index, skill, value);
            }
            collateral(&save);
            let reopened = EditorSession::from_bytes(&save, "set-skill-factory.d2s").unwrap();
            assert_eq!(reopened.to_save_bytes().unwrap(), save);
            proof(
                &format!("set-skill-factory-{maximum}-{inferred}.d2s"),
                &save,
            );
        }
    }
    let (index, minimum) = manufactured(spec("oba", false));
    let placement = read(&minimum)[index].header.clone();
    let mut normal = spec("oba", false);
    normal.kind = ManufactureKind::ManufactureNormal;
    let base = manufacture_v3_item(&normal, 0xA1320001).unwrap();
    assert!(base.bits.is_empty() && base.segments.is_empty());
    let rolls = SetTemplateRoll {
        primary: AffixRoll::Values(vec![
            (1, 57),
            (2, 77),
            (3, 10),
            (4, 20),
            (5, 1),
            (6, 2),
            (7, 1),
        ]),
        ..Default::default()
    };
    // Only explicit placement metadata is taken from the insertion control.
    // The generated target starts from a separate empty-cache Normal recipe.
    let model = ItemBuilder::with_item(base)
        .placement(
            placement.mode,
            placement.location,
            placement.x,
            placement.y,
            placement.page,
        )
        .generated_set_template(78, &rolls)
        .unwrap()
        .build();
    assert!(model.bits.is_empty() && model.segments.is_empty());
    let mut items = read(CARRIER);
    items.push(model.clone());
    let mixed =
        d2r_core::save::rebuild_item_section(&minimum, &items, &HuffmanTree::new(), false).unwrap();
    let parsed = read(&mixed);
    assert_eq!(profile(&parsed[index]), profile(&model));
    assert_eq!(lists(&parsed[index]), lists(&model));
    assert_target(&parsed[index], [1, 2, 1]);
    for (skill, value) in [(61, 1), (63, 2), (65, 1)] {
        wire(&mixed, index, skill, value);
    }
    collateral(&mixed);
    proof("set-skill-mixed.d2s", &mixed);
}
#[invariant_test]
fn manufacturing_history_reopen_and_removal_restore_the_exact_carrier() {
    let index = read(CARRIER).len();
    for maximum in [false, true] {
        let (_, expected) = manufactured(spec("oba", maximum));
        let mut s = EditorSession::from_bytes(CARRIER, "set-skill-history.d2s").unwrap();
        apply(&mut s, spawn(spec("", maximum)));
        assert_eq!(s.to_save_bytes().unwrap(), expected);
        apply(&mut s, UiIntent::Undo);
        assert_eq!(s.to_save_bytes().unwrap(), CARRIER);
        apply(&mut s, UiIntent::Redo);
        assert_eq!(s.to_save_bytes().unwrap(), expected);
        let mut reopened = EditorSession::from_bytes(&expected, "set-skill-reopen.d2s").unwrap();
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
        proof(&format!("set-skill-history-{maximum}.d2s"), &expected);
    }
}
#[invariant_test]
fn keyed_direct_and_draft_edits_change_only_one_three_bit_value() {
    let (index, base) = manufactured(spec("oba", false));
    for skill in [61, 63, 65] {
        for draft in [false, true] {
            let mut s = EditorSession::from_bytes(&base, "set-skill-edit.d2s").unwrap();
            if draft {
                apply(
                    &mut s,
                    UiIntent::OpenItemForgeDraft {
                        item_index: index as i32,
                    },
                );
            }
            apply(&mut s, edit(index, skill, 7));
            apply(&mut s, UiIntent::Undo);
            assert_eq!(s.to_save_bytes().unwrap(), base);
            let state = s.project();
            assert!(if draft {
                state.active_item_draft.unwrap().can_redo
            } else {
                state.can_redo
            });
            for (key, value) in [(skill, 0), (skill, 8), (62, 1), (-1, 1)] {
                assert_eq!(
                    reject(&mut s, edit(index, key, value)),
                    "single_skill_bonus_rejected"
                );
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
                .find(|p| (p.stat_id, p.param) == (107, skill as u32))
                .unwrap();
            assert_eq!(a[index].range, b[index].range);
            assert_eq!(lists(&a[index]), lists(&b[index]));
            let mut expected = profile(&a[index]);
            for row in &mut expected {
                if (row.0, row.1) == (107, skill as u32) {
                    row.2 = 7;
                    row.3 = 7;
                }
            }
            assert_eq!(profile(&b[index]), expected);
            for key in [61, 63, 65] {
                wire(&edited, index, key, if key == skill as u32 { 7 } else { 1 });
            }
            for bit in 0..base.len() as u64 * 8 {
                if !(64..128).contains(&bit) && !(p.range.end - 3..p.range.end).contains(&bit) {
                    assert_eq!(bits(&base, bit, bit + 1), bits(&edited, bit, bit + 1));
                }
            }
            collateral(&edited);
            apply(&mut s, UiIntent::Undo);
            assert_eq!(s.to_save_bytes().unwrap(), base);
            apply(&mut s, UiIntent::Redo);
            assert_eq!(s.to_save_bytes().unwrap(), edited);
            apply(&mut s, edit(index, skill, 1));
            assert_eq!(s.to_save_bytes().unwrap(), base);
            let mut reopen =
                EditorSession::from_bytes(&edited, "set-skill-edited-reopen.d2s").unwrap();
            apply(&mut reopen, edit(index, skill, 1));
            assert_eq!(reopen.to_save_bytes().unwrap(), base);
            proof(&format!("set-skill-edit-{skill}-{draft}.d2s"), &edited);
        }
        let mut cancel = EditorSession::from_bytes(&base, "set-skill-cancel.d2s").unwrap();
        apply(
            &mut cancel,
            UiIntent::OpenItemForgeDraft {
                item_index: index as i32,
            },
        );
        apply(&mut cancel, edit(index, skill, 7));
        apply(&mut cancel, UiIntent::DiscardItemForgeDraft);
        assert_eq!(cancel.to_save_bytes().unwrap(), base);
    }
}
#[invariant_test]
fn source_roll_and_context_rejections_preserve_actual_remaining_redo() {
    let (index, base) = manufactured(spec("oba", false));
    let mut s = EditorSession::from_bytes(&base, "set-skill-reject.d2s").unwrap();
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
    let mut wrong = spec("oba", false);
    wrong.roll = ManufactureRollPolicy::RollUnique {
        values: vec![(5, 1)],
    };
    assert_eq!(reject(&mut s, spawn(wrong)), "unique_roll_quality");
    for (skill, bonus) in [(61, 0), (61, 8), (62, 1)] {
        assert_eq!(
            reject(&mut s, edit(index, skill, bonus)),
            "single_skill_bonus_rejected"
        );
    }
    let mut recipe = spec("oba", false);
    recipe.kind = ManufactureKind::ManufactureNormal;
    for bonus in [0, 3, 8] {
        let base = manufacture_v3_item(&recipe, 0xA1320001).unwrap();
        let rolls = SetTemplateRoll {
            primary: AffixRoll::Values(vec![
                (1, 57),
                (2, 77),
                (3, 10),
                (4, 20),
                (5, bonus),
                (6, 1),
                (7, 1),
            ]),
            ..Default::default()
        };
        assert_eq!(
            ItemBuilder::with_item(base)
                .generated_set_template(78, &rolls)
                .unwrap_err()
                .code,
            "roll_out_of_range"
        );
    }
    let mut plain = manufacture_v3_item(&recipe, 0xA1320001).unwrap();
    plain.edit().set_identified(false).commit();
    assert_eq!(
        ItemBuilder::with_item(plain)
            .generated_set_template(78, &SetTemplateRoll::default())
            .unwrap_err()
            .code,
        "unsupported_item_context"
    );
    apply(&mut s, UiIntent::Redo);
    assert_eq!(s.to_save_bytes().unwrap(), redo);
}
