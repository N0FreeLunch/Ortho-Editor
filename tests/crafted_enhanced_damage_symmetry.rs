use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{HuffmanTree, Item};
use d2r_core::projection::manufacture::{
    ManufactureAffixRoll, ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy,
    manufacture_v3_item,
};
use d2r_core::projection::{EditorSession, ShopSpawnTarget, UiIntent};
use d2r_core::save::rebuild_item_section;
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
fn affix(index: usize, slot: i32, id: Option<i32>, effects: bool) -> UiIntent {
    UiIntent::SetItemAffixSlot {
        item_index: index as i32,
        slot_index: slot,
        affix_id: id,
        apply_effects: effects,
    }
}
fn missing(session: &EditorSession, index: usize, slot: usize) -> bool {
    session
        .project()
        .items
        .iter()
        .find(|item| item.index == index as i32)
        .unwrap()
        .affix_slots[slot]
        .missing_options
}
fn value(item: &Item, stat: u32) -> Option<i32> {
    let mut props = item
        .properties
        .iter()
        .filter(|property| (property.stat_id, property.param) == (stat, 0));
    let property = props.next()?;
    assert!(props.next().is_none());
    assert!(property.is_verified() && !property.is_opaque && property.opaque_bits.is_none());
    Some(property.value)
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

fn spec(code: &str, prefixes: Vec<i32>, maximum: bool) -> ManufactureItemSpec {
    ManufactureItemSpec {
        code: code.into(),
        kind: ManufactureKind::ManufactureCrafted {
            recipe_id: 72,
            prefix_ids: prefixes,
            suffix_ids: vec![166],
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
fn selected_maximum(code: &str, prefix: i32, maximum: bool) -> ManufactureItemSpec {
    let mut selected = spec(code, vec![prefix], maximum);
    let max = if prefix == 189 { 50 } else { 65 };
    selected.roll = ManufactureRollPolicy::RollAffixes {
        maximum,
        slots: vec![ManufactureAffixRoll {
            slot: 0,
            values: vec![(1, max)],
        }],
    };
    selected
}
fn pair(bytes: &[u8], index: usize, expected: i32) {
    let items = read(bytes);
    for id in [17, 18] {
        assert_eq!(value(&items[index], id), Some(expected));
        let p = items[index]
            .properties
            .iter()
            .find(|p| p.stat_id == id)
            .unwrap();
        assert_eq!(p.raw_value, expected);
        let encoded: Vec<_> = (0..9).map(|b| expected & (1 << b) != 0).collect();
        assert_eq!(bits(bytes, p.range.end - 9, p.range.end), encoded);
    }
    let first = items[index]
        .properties
        .iter()
        .find(|p| p.stat_id == 17)
        .unwrap();
    let second = items[index]
        .properties
        .iter()
        .find(|p| p.stat_id == 18)
        .unwrap();
    assert_eq!(first.range.end + 9, second.range.end);
    let group: Vec<_> = (0..9)
        .map(|b| 17 & (1 << b) != 0)
        .chain((0..18).map(|b| expected & (1 << (b % 9)) != 0))
        .collect();
    assert_eq!(bits(bytes, second.range.end - 27, second.range.end), group);
    collateral(bytes);
}
fn remove(index: usize, id: i32) -> UiIntent {
    UiIntent::RemoveItemProperty {
        item_index: index as i32,
        stat_id: id,
    }
}
fn add(index: usize, id: i32, value: i32) -> UiIntent {
    UiIntent::AddItemProperty {
        item_index: index as i32,
        stat_id: id,
        value,
        param: 0,
    }
}

fn unequal_producer(bytes: &[u8], index: usize) -> Vec<u8> {
    // Negative independent-producer fixture: public edits deliberately couple this pair.
    let mut items = read(bytes);
    let item = &mut items[index];
    let field = item
        .properties
        .iter_mut()
        .find(|p| p.stat_id == 18)
        .unwrap();
    field.value -= 1;
    field.raw_value -= 1;
    item.stats.properties = item.properties.clone();
    item.bits.clear();
    let output = rebuild_item_section(bytes, &items, &HuffmanTree::new(), false).unwrap();
    let reparsed = read(&output);
    assert_ne!(value(&reparsed[index], 17), value(&reparsed[index], 18));
    output
}

#[invariant_test]
fn crafted_recipe_and_selected_pair_manufacture_independently() {
    for code in ["mac", "gma"] {
        for maximum in [false, true] {
            let recipe = spec(code, vec![189], maximum);
            let model = manufacture_v3_item(&recipe, 0xA115_0000).unwrap();
            assert!(model.bits.is_empty() && model.segments.is_empty());
            let (index, bytes) = manufactured(recipe);
            pair(&bytes, index, if maximum { 110 } else { 76 });
            let (_, base) = manufactured(spec(code, vec![], maximum));
            let before = read(&base);
            let after = read(&bytes);
            assert_eq!(
                (
                    before[index].defense,
                    before[index].max_durability,
                    before[index].current_durability,
                    before[index].quantity
                ),
                (
                    after[index].defense,
                    after[index].max_durability,
                    after[index].current_durability,
                    after[index].quantity
                )
            );
            let peers = |item: &Item| {
                item.properties
                    .iter()
                    .filter(|p| ![17, 18].contains(&p.stat_id))
                    .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
                    .collect::<Vec<_>>()
            };
            assert_eq!(peers(&before[index]), peers(&after[index]));
            proof(&format!("crafted-ed-{code}-{maximum}.d2s"), &bytes);
        }
    }
}

#[invariant_test]
fn crafted_pair_forge_direct_draft_and_history_match_factory() {
    for code in ["mac", "gma"] {
        for maximum in [false, true] {
            let (index, base) = manufactured(spec(code, vec![238], maximum));
            let (_, expected) = manufactured(selected_maximum(code, 189, maximum));
            pair(&expected, index, if maximum { 110 } else { 85 });
            for draft in [false, true] {
                let mut session = EditorSession::from_bytes(&base, "crafted-ed.d2s").unwrap();
                if draft {
                    apply(
                        &mut session,
                        UiIntent::OpenItemForgeDraft {
                            item_index: index as i32,
                        },
                    );
                }
                apply(&mut session, affix(index, 0, Some(189), true));
                if draft {
                    assert_eq!(session.to_save_bytes().unwrap(), base);
                    apply(&mut session, UiIntent::ApplyItemForgeDraft);
                }
                assert_eq!(session.to_save_bytes().unwrap(), expected);
                assert!(!missing(&session, index, 0));
                apply(&mut session, UiIntent::Undo);
                assert_eq!(session.to_save_bytes().unwrap(), base);
                apply(&mut session, UiIntent::Redo);
                apply(&mut session, affix(index, 0, Some(189), true));
                assert_eq!(session.to_save_bytes().unwrap(), expected);
                apply(&mut session, UiIntent::Undo);
                assert_eq!(session.to_save_bytes().unwrap(), expected);
                apply(&mut session, UiIntent::Undo);
                assert_eq!(session.to_save_bytes().unwrap(), base);
                apply(&mut session, UiIntent::Redo);
                apply(&mut session, UiIntent::Redo);
                assert_eq!(session.to_save_bytes().unwrap(), expected);
            }
            let mut cancel = EditorSession::from_bytes(&base, "cancel.d2s").unwrap();
            apply(
                &mut cancel,
                UiIntent::OpenItemForgeDraft {
                    item_index: index as i32,
                },
            );
            apply(&mut cancel, affix(index, 0, Some(189), true));
            apply(&mut cancel, UiIntent::DiscardItemForgeDraft);
            assert_eq!(cancel.to_save_bytes().unwrap(), base);
            let mut reopened = EditorSession::from_bytes(&expected, "reopened.d2s").unwrap();
            apply(
                &mut reopened,
                UiIntent::DeleteItem {
                    item_index: index as i32,
                },
            );
            assert_eq!(reopened.to_save_bytes().unwrap(), CARRIER);
            proof(&format!("crafted-ed-forge-{code}-{maximum}.d2s"), &expected);
        }
    }
}

#[invariant_test]
fn crafted_pair_endpoint_remove_replace_and_sparse_peer_preserve_recipe() {
    for maximum in [false, true] {
        let (index, original) = manufactured(spec("mac", vec![189], maximum));
        let (_, expected) = manufactured(spec("mac", vec![], maximum));
        let mut session = EditorSession::from_bytes(&original, "endpoint.d2s").unwrap();
        apply(&mut session, affix(index, 0, None, true));
        assert_eq!(session.to_save_bytes().unwrap(), expected);
        pair(&expected, index, if maximum { 60 } else { 35 });
        apply(&mut session, UiIntent::Undo);
        assert_eq!(session.to_save_bytes().unwrap(), original);
        apply(&mut session, affix(index, 0, Some(190), true));
        let (_, replacement) = manufactured(selected_maximum("mac", 190, maximum));
        assert_eq!(session.to_save_bytes().unwrap(), replacement);
    }
    let (index, original) = manufactured(spec("mac", vec![189, 257], true));
    pair(&original, index, 130);
    let (_, packed) = manufactured(spec("mac", vec![257], true));
    let mut expected = EditorSession::from_bytes(&packed, "sparse-peer.d2s").unwrap();
    apply(&mut expected, affix(index, 0, None, false));
    apply(&mut expected, affix(index, 2, Some(257), false));
    let mut session = EditorSession::from_bytes(&original, "shared-peer.d2s").unwrap();
    apply(&mut session, affix(index, 0, None, true));
    assert_eq!(
        session.to_save_bytes().unwrap(),
        expected.to_save_bytes().unwrap()
    );
    apply(&mut session, affix(index, 0, Some(189), true));
    assert_eq!(session.to_save_bytes().unwrap(), original);
    proof("crafted-ed-shared.d2s", &original);
}

#[invariant_test]
fn crafted_pair_missing_reopen_and_interior_ambiguity_preserve_redo() {
    for maximum in [false, true] {
        let (index, base) = manufactured(spec("mac", vec![], maximum));
        let (_, expected) = manufactured(selected_maximum("mac", 189, maximum));
        let mut staged = EditorSession::from_bytes(&base, "missing.d2s").unwrap();
        apply(&mut staged, affix(index, 0, Some(189), false));
        assert!(missing(&staged, index, 0));
        let bytes = staged.to_save_bytes().unwrap();
        let mut reopened = EditorSession::from_bytes(&bytes, "missing-reopen.d2s").unwrap();
        assert!(missing(&reopened, index, 0));
        for session in [&mut staged, &mut reopened] {
            apply(session, affix(index, 0, Some(189), true));
            assert_eq!(session.to_save_bytes().unwrap(), expected);
            assert!(!missing(session, index, 0));
        }
    }
    let (index, interior) = manufactured(selected_maximum("mac", 189, false));
    let mut session = EditorSession::from_bytes(&interior, "ambiguous.d2s").unwrap();
    apply(&mut session, affix(index, 0, Some(189), true));
    assert_eq!(session.to_save_bytes().unwrap(), interior);
    let redo = session.to_save_bytes().unwrap();
    apply(&mut session, UiIntent::Undo);
    assert_eq!(
        reject(&mut session, affix(index, 0, None, true)),
        "affix_enhanced_damage_owner_unresolved"
    );
    apply(&mut session, UiIntent::Redo);
    assert_eq!(session.to_save_bytes().unwrap(), redo);
}

#[invariant_test]
fn crafted_pair_bad_witness_and_unequal_group_rejections_keep_real_redo() {
    let (index, complete) = manufactured(spec("mac", vec![189], true));
    let mut unknown = EditorSession::from_bytes(&complete, "unknown-recipe.d2s").unwrap();
    apply(&mut unknown, remove(index, 78));
    apply(&mut unknown, add(index, 78, 7));
    let redo = unknown.to_save_bytes().unwrap();
    apply(&mut unknown, UiIntent::Undo);
    assert!(!missing(&unknown, index, 0));
    assert_eq!(
        reject(&mut unknown, affix(index, 0, None, true)),
        "affix_enhanced_damage_owner_unresolved"
    );
    apply(&mut unknown, UiIntent::Redo);
    assert_eq!(unknown.to_save_bytes().unwrap(), redo);
    let (_, base) = manufactured(spec("mac", vec![], true));
    let malformed = unequal_producer(&base, index);
    let mut unequal = EditorSession::from_bytes(&malformed, "unequal.d2s").unwrap();
    let redo = unequal.to_save_bytes().unwrap();
    apply(&mut unequal, affix(index, 0, Some(189), false));
    apply(&mut unequal, UiIntent::Undo);
    assert_eq!(
        reject(&mut unequal, affix(index, 0, Some(189), true)),
        "affix_enhanced_damage_owner_unresolved"
    );
    apply(&mut unequal, UiIntent::Redo);
    apply(&mut unequal, UiIntent::Undo);
    assert_eq!(unequal.to_save_bytes().unwrap(), redo);
    // A shared scalar must not use individually in-range unequal recipe fields as a witness.
    let mut blood = spec("hax", vec![238], true);
    blood.kind = ManufactureKind::ManufactureCrafted {
        recipe_id: 81,
        prefix_ids: vec![238],
        suffix_ids: vec![352],
    };
    let (_, blood_bytes) = manufactured(blood);
    let mut recipe_only = spec("hax", vec![238], true);
    recipe_only.kind = ManufactureKind::ManufactureCrafted {
        recipe_id: 81,
        prefix_ids: vec![238],
        suffix_ids: vec![],
    };
    let (_, recipe_only) = manufactured(recipe_only);
    let mut valid = EditorSession::from_bytes(&blood_bytes, "valid-scalar-witness.d2s").unwrap();
    apply(&mut valid, affix(index, 1, None, true));
    assert_eq!(valid.to_save_bytes().unwrap(), recipe_only);
    pair(&blood_bytes, index, 60);
    proof("crafted-ed-blood-control.d2s", &blood_bytes);
    let malformed = unequal_producer(&blood_bytes, index);
    let mut scalar = EditorSession::from_bytes(&malformed, "unequal-scalar-witness.d2s").unwrap();
    assert_eq!(
        reject(&mut scalar, affix(index, 1, None, true)),
        "affix_recipe_owner_unresolved"
    );
    let mut foreign = EditorSession::from_bytes(&base, "foreign-pair.d2s").unwrap();
    apply(&mut foreign, remove(index, 17));
    apply(&mut foreign, add(index, 17, 10));
    apply(&mut foreign, affix(index, 0, Some(189), false));
    let redo = foreign.to_save_bytes().unwrap();
    apply(&mut foreign, UiIntent::Undo);
    assert_eq!(
        reject(&mut foreign, affix(index, 0, Some(189), true)),
        "affix_enhanced_damage_owner_unresolved"
    );
    apply(&mut foreign, UiIntent::Redo);
    assert_eq!(foreign.to_save_bytes().unwrap(), redo);
    let mut eligibility = EditorSession::from_bytes(CARRIER, "ineligible-source.d2s").unwrap();
    assert_eq!(
        reject(
            &mut eligibility,
            UiIntent::ManufactureItem {
                spec: spec("mac", vec![194], true),
                target_container: ShopSpawnTarget::SpawnInventory,
            }
        ),
        "not_rare_eligible"
    );
    let mut invalid = spec("mac", vec![189], true);
    invalid.roll = ManufactureRollPolicy::RollAffixes {
        maximum: true,
        slots: vec![ManufactureAffixRoll {
            slot: 0,
            values: vec![(1, 51)],
        }],
    };
    let mut session = EditorSession::from_bytes(CARRIER, "bad-roll.d2s").unwrap();
    assert_eq!(
        reject(
            &mut session,
            UiIntent::ManufactureItem {
                spec: invalid,
                target_container: ShopSpawnTarget::SpawnInventory
            }
        ),
        "roll_out_of_range"
    );
}
