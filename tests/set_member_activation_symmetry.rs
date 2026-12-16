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
    let mut session = EditorSession::from_bytes(CARRIER, "set-member-carrier.d2s").unwrap();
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
use d2r_core::domain::item::{ItemBuilder, ItemQuality};
use d2r_core::engine::formatter::{
    equipped_set_member_ids, format_item, format_item_with_set_members,
};
use d2r_core::projection::ContainerKind;

fn spec(id: i32, inferred: bool, maximum: bool) -> ManufactureItemSpec {
    ManufactureItemSpec {
        code: if inferred {
            String::new()
        } else {
            match id {
                0 => "lrg",
                1 => "amu",
                2 => "gsc",
                _ => "ghm",
            }
            .into()
        },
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
fn spawn(recipe: ManufactureItemSpec) -> UiIntent {
    UiIntent::ManufactureItem {
        spec: recipe,
        target_container: ShopSpawnTarget::SpawnInventory,
    }
}
fn values(list: &[d2r_core::item::ItemProperty]) -> Vec<(u32, u32, i32, i32)> {
    list.iter()
        .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
        .collect()
}
fn complete(item: &Item, maximum: bool) {
    assert_eq!(item.body.code.trim(), "lrg");
    assert_eq!(item.quality, Some(ItemQuality::Set));
    assert_eq!(item.unique_id, Some(0));
    assert!(item.is_identified && item.is_completely_parsed());
    let cost = |id| {
        d2r_core::data::stat_costs::STAT_COSTS
            .iter()
            .find(|cost| cost.id == id)
    };
    assert_eq!(
        values(&item.properties),
        vec![
            (20, 0, 15, 15 + cost(20).unwrap().save_add),
            (31, 0, 15, 15 + cost(31).unwrap().save_add),
            (511, 0, 0, 0)
        ]
    );
    assert_eq!(item.set_list_count, 2);
    assert_eq!(
        item.body
            .d2r_v3_auxiliary
            .as_ref()
            .unwrap()
            .set_property_flags,
        Some([true, true, false, false, false])
    );
    assert_eq!(item.set_attributes.len(), 2);
    let mana = if maximum { 22 } else { 21 };
    let resist = if maximum { 26 } else { 25 };
    assert_eq!(
        values(&item.set_attributes[0]),
        vec![
            (9, 0, mana, mana + cost(9).unwrap().save_add),
            (511, 0, 0, 0)
        ]
    );
    assert_eq!(
        values(&item.set_attributes[1]),
        vec![
            (45, 0, resist, resist + cost(45).unwrap().save_add),
            (511, 0, 0, 0)
        ]
    );
    assert_eq!(item.body.defense, Some(14));
    assert_eq!(
        (item.body.current_durability, item.body.max_durability),
        (Some(24), Some(24))
    );
}
fn scalar_wire(bytes: &[u8], property: &d2r_core::item::ItemProperty) {
    let cost = d2r_core::data::stat_costs::STAT_COSTS
        .iter()
        .find(|cost| cost.id == property.stat_id)
        .unwrap();
    let (width, add) = match property.stat_id {
        20 => (6, 0),
        31 => (11, 10),
        9 => (8, 32),
        45 => (9, 200),
        _ => panic!("Unexpected Ward property"),
    };
    assert_eq!((cost.save_bits, cost.save_add), (width, add));
    assert_eq!(property.raw_value, property.value + add);
    assert_eq!(cost.save_param_bits, 0);
    let mut expected: Vec<bool> = (0..9).map(|b| property.stat_id & (1 << b) != 0).collect();
    expected.extend((0..cost.save_bits).map(|b| property.raw_value & (1 << b) != 0));
    assert_eq!(
        bits(bytes, property.range.start, property.range.end),
        expected
    );
    assert!(property.is_verified() && !property.is_opaque && property.opaque_bits.is_none());
}
fn state(session: &EditorSession, index: usize, expected: [bool; 2]) {
    let view = session.project();
    let card = view
        .items
        .iter()
        .find(|card| card.index == index as i32)
        .unwrap();
    assert_eq!(
        card.piece_set_bonuses
            .iter()
            .map(|b| b.active)
            .collect::<Vec<_>>(),
        expected
    );
    assert!(card.piece_set_bonuses.iter().all(|b| b.required_count == 2));
}
fn move_to(s: &mut EditorSession, index: usize, container: ContainerKind, x: i32, y: i32) {
    apply(
        s,
        UiIntent::MoveItem {
            item_index: index as i32,
            target_container: container,
            x,
            y,
        },
    );
}
fn prepared() -> (EditorSession, usize, Vec<u8>) {
    let mut s = EditorSession::from_bytes(CARRIER, "set-member-prepare.d2s").unwrap();
    apply(
        &mut s,
        UiIntent::SetCharacterField {
            field: d2r_core::projection::CharacterField::Level,
            value: 20,
        },
    );
    apply(&mut s, UiIntent::SyncStatPointsToRules);
    apply(
        &mut s,
        UiIntent::SetCharacterField {
            field: d2r_core::projection::CharacterField::Strength,
            value: 50,
        },
    );
    apply(&mut s, UiIntent::SyncStatPointsToRules);
    apply(&mut s, UiIntent::ResetSkills);
    assert_eq!(s.project().char_level, 20);
    // Prepare writable equipment slots through public APIs; the fixture remains read-only.
    let mut occupied: Vec<_> = s
        .project()
        .items
        .iter()
        .filter(|c| c.container == ContainerKind::Equipment)
        .map(|c| c.index)
        .collect();
    occupied.sort_unstable_by(|a, b| b.cmp(a));
    for index in occupied {
        apply(&mut s, UiIntent::DeleteItem { item_index: index });
    }
    let prepared = s.to_save_bytes().unwrap();
    let mut s = EditorSession::from_bytes(&prepared, "set-member-equipment.d2s").unwrap();
    let index = read(&prepared).len();
    for id in [0, 1, 2] {
        apply(&mut s, spawn(spec(id, true, false)));
    }
    (s, index, prepared)
}
fn equipped_pair() -> (EditorSession, usize) {
    let (mut s, index, _) = prepared();
    move_to(&mut s, index, ContainerKind::Equipment, 5, 0);
    move_to(&mut s, index + 2, ContainerKind::Equipment, 4, 0);
    state(&s, index, [false, true]);
    (s, index)
}

#[invariant_test]
fn independent_member_factories_preserve_complete_lists_wire_and_carrier_boundaries() {
    let mut endpoint_saves = std::collections::BTreeMap::new();
    for inferred in [false, true] {
        for maximum in [false, true] {
            let model = manufacture_v3_item(&spec(0, inferred, maximum), 0xA1370001).unwrap();
            assert!(model.bits.is_empty() && model.segments.is_empty());
            assert_eq!(model.set_list_count, 2);
            let (index, save) = manufactured(spec(0, inferred, maximum));
            if inferred {
                assert_eq!(&save, endpoint_saves.get(&maximum).unwrap());
            } else {
                endpoint_saves.insert(maximum, save.clone());
            }
            let parsed = read(&save);
            complete(&parsed[index], maximum);
            collateral(&save);
            for p in parsed[index]
                .properties
                .iter()
                .chain(parsed[index].set_attributes.iter().flatten())
                .filter(|p| p.stat_id != 511)
            {
                scalar_wire(&save, p);
            }
            let mut reopened = EditorSession::from_bytes(&save, "set-member-inverse.d2s").unwrap();
            apply(
                &mut reopened,
                UiIntent::DeleteItem {
                    item_index: index as i32,
                },
            );
            assert_eq!(reopened.to_save_bytes().unwrap(), CARRIER);
            apply(&mut reopened, UiIntent::Undo);
            assert_eq!(reopened.to_save_bytes().unwrap(), save);
            apply(&mut reopened, UiIntent::Redo);
            assert_eq!(reopened.to_save_bytes().unwrap(), CARRIER);
            proof(
                &format!("set-member-factory-{inferred}-{maximum}.d2s"),
                &save,
            );
        }
    }
}

#[d2r_macros::settled_contract_test]
fn explicit_members_distinguish_equal_counts_and_keep_legacy_ambiguity_visible() {
    let ward = manufacture_v3_item(&spec(0, true, false), 0xA1370001).unwrap();
    for (members, expected) in [
        (vec![0], [false, false]),
        (vec![0, 1], [true, false]),
        (vec![0, 2], [false, true]),
        (vec![0, 1, 2], [true, true]),
        (vec![0, 2, 2, 65535, 57], [false, true]),
        (vec![1, 2], [false, false]),
    ] {
        let formatted = format_item_with_set_members(&ward, "en", &members, 85);
        assert_eq!(
            formatted
                .piece_set_bonuses
                .iter()
                .map(|b| b.active)
                .collect::<Vec<_>>(),
            expected
        );
        assert!(
            formatted.piece_set_bonuses[0]
                .lines
                .iter()
                .all(|line| line.contains("Civerb's Icon"))
        );
        assert!(
            formatted.piece_set_bonuses[1]
                .lines
                .iter()
                .all(|line| line.contains("Civerb's Cudgel"))
        );
        assert!(
            !formatted
                .detailed_warnings
                .iter()
                .any(|w| w.category == "set_activation_context")
        );
    }
    let legacy = format_item(&ward, "en", 2, 85);
    assert!(legacy.piece_set_bonuses.iter().all(|b| !b.active));
    assert!(
        legacy
            .detailed_warnings
            .iter()
            .any(|w| w.category == "set_activation_context")
    );
    let icon = manufacture_v3_item(&spec(1, true, false), 0xA1370002).unwrap();
    let ordinary = format_item_with_set_members(&icon, "en", &[0, 1], 85);
    assert_eq!(
        ordinary
            .piece_set_bonuses
            .iter()
            .map(|b| b.active)
            .collect::<Vec<_>>(),
        [true, false]
    );
    assert_eq!(
        ordinary
            .piece_set_bonuses
            .iter()
            .map(|b| b.required_count)
            .collect::<Vec<_>>(),
        [2, 3]
    );
    let mut empty_hidden = Item::default();
    empty_hidden.quality = Some(ItemQuality::Set);
    empty_hidden.unique_id = Some(2);
    empty_hidden.is_identified = false;
    assert!(empty_hidden.properties.is_empty());
    assert_eq!(
        equipped_set_member_ids([&ward, &ward, &icon, &empty_hidden]),
        [0, 1]
    );
}

#[invariant_test]
fn real_equipment_moves_delete_history_and_reopen_switch_member_activation() {
    let (mut s, index, prepared) = prepared();
    state(&s, index, [false, false]);
    move_to(&mut s, index, ContainerKind::Equipment, 5, 0);
    state(&s, index, [false, false]);
    move_to(&mut s, index + 1, ContainerKind::Equipment, 2, 0);
    state(&s, index, [true, false]);
    move_to(&mut s, index + 1, ContainerKind::Stash, 0, 0);
    state(&s, index, [false, false]);
    move_to(&mut s, index + 2, ContainerKind::Equipment, 4, 0);
    state(&s, index, [false, true]);
    let cudgel = s.to_save_bytes().unwrap();
    complete(&read(&cudgel)[index], false);
    apply(&mut s, UiIntent::Undo);
    state(&s, index, [false, false]);
    apply(&mut s, UiIntent::Redo);
    assert_eq!(s.to_save_bytes().unwrap(), cudgel);
    state(&s, index, [false, true]);
    let reopened = EditorSession::from_bytes(&cudgel, "set-member-reopened.d2s").unwrap();
    state(&reopened, index, [false, true]);
    proof("set-member-ward-cudgel.d2s", &cudgel);
    apply(&mut s, UiIntent::ToggleWeaponSwap);
    state(&s, index, [false, false]);
    assert_eq!(s.to_save_bytes().unwrap(), cudgel);
    apply(&mut s, UiIntent::ToggleWeaponSwap);
    state(&s, index, [false, true]);
    move_to(&mut s, index + 1, ContainerKind::TempInventory, 0, 0);
    state(&s, index, [false, true]);
    move_to(&mut s, index + 1, ContainerKind::Stash, 0, 0);
    state(&s, index, [false, true]);
    move_to(&mut s, index + 1, ContainerKind::Equipment, 2, 0);
    state(&s, index, [true, true]);
    let full = s.to_save_bytes().unwrap();
    apply(
        &mut s,
        UiIntent::DeleteItem {
            item_index: (index + 2) as i32,
        },
    );
    state(&s, index, [true, false]);
    let deleted = s.to_save_bytes().unwrap();
    apply(&mut s, UiIntent::Undo);
    assert_eq!(s.to_save_bytes().unwrap(), full);
    state(&s, index, [true, true]);
    apply(&mut s, UiIntent::Redo);
    assert_eq!(s.to_save_bytes().unwrap(), deleted);
    let mut clean = EditorSession::from_bytes(&full, "set-member-remove-all.d2s").unwrap();
    for target in (index..index + 3).rev() {
        apply(
            &mut clean,
            UiIntent::DeleteItem {
                item_index: target as i32,
            },
        );
    }
    assert_eq!(clean.to_save_bytes().unwrap(), prepared);
    proof("set-member-complete.d2s", &full);
}

#[invariant_test]
fn direct_and_draft_primary_edits_preserve_both_conditional_owners_and_exact_inverse() {
    let (index, base) = manufactured(spec(0, true, false));
    let before = read(&base);
    let field = before[index]
        .properties
        .iter()
        .find(|p| p.stat_id == 20)
        .unwrap();
    let allowed = field.range.start + 9..field.range.end;
    assert_eq!(allowed.end - allowed.start, 6);
    for draft in [false, true] {
        let mut s = EditorSession::from_bytes(&base, "set-member-primary.d2s").unwrap();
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
                stat_id: 20,
                param: 0,
                strict: false,
            },
        );
        apply(
            &mut s,
            UiIntent::MutateItemProperty {
                item_index: index as i32,
                stat_id: 20,
                delta: 1,
            },
        );
        if draft {
            apply(&mut s, UiIntent::ApplyItemForgeDraft);
        }
        let edited = s.to_save_bytes().unwrap();
        let after = read(&edited);
        assert_eq!(
            after[index]
                .properties
                .iter()
                .find(|p| p.stat_id == 20)
                .unwrap()
                .value,
            16
        );
        assert_eq!(after[index].set_attributes, before[index].set_attributes);
        for bit in 0..base.len() as u64 * 8 {
            if !(64..128).contains(&bit) && !allowed.contains(&bit) {
                assert_eq!(bits(&base, bit, bit + 1), bits(&edited, bit, bit + 1));
            }
        }
        apply(&mut s, UiIntent::Undo);
        assert_eq!(s.to_save_bytes().unwrap(), base);
        apply(&mut s, UiIntent::Redo);
        assert_eq!(s.to_save_bytes().unwrap(), edited);
        let mut reopened =
            EditorSession::from_bytes(&edited, "set-member-primary-reopen.d2s").unwrap();
        apply(
            &mut reopened,
            UiIntent::SetAffixRangeStrict {
                item_index: index as i32,
                stat_id: 20,
                param: 0,
                strict: false,
            },
        );
        apply(
            &mut reopened,
            UiIntent::MutateItemProperty {
                item_index: index as i32,
                stat_id: 20,
                delta: -1,
            },
        );
        assert_eq!(reopened.to_save_bytes().unwrap(), base);
        proof(&format!("set-member-primary-{draft}.d2s"), &edited);
    }
}

#[invariant_test]
fn authored_list_rolls_and_missing_source_rejections_preserve_actual_redo() {
    let mut normal = spec(0, true, false);
    normal.code = "lrg".into();
    normal.kind = ManufactureKind::ManufactureNormal;
    let builder = || ItemBuilder::with_item(manufacture_v3_item(&normal, 0xA1370001).unwrap());
    for (mana, poison) in [(21, 26), (22, 25)] {
        let mut rolls = SetTemplateRoll::default();
        rolls.bonuses[0] = AffixRoll::Values(vec![(1, mana)]);
        rolls.bonuses[1] = AffixRoll::Values(vec![(1, poison)]);
        let model = builder().generated_set_template(0, &rolls).unwrap().build();
        assert_eq!(model.set_attributes[0][0].value, mana);
        assert_eq!(model.set_attributes[1][0].value, poison);
        assert!(
            !model
                .to_bits_d2r_v3(&HuffmanTree::new())
                .unwrap()
                .is_empty()
        );
    }
    for (ordinal, value, slot, reason) in [
        (0, 23, 1, "roll_out_of_range"),
        (1, 27, 1, "roll_out_of_range"),
        (0, 21, 2, "invalid_roll_slots"),
        (4, 1, 1, "invalid_roll_slots"),
    ] {
        let mut bad = SetTemplateRoll::default();
        bad.bonuses[ordinal] = AffixRoll::Values(vec![(slot, value)]);
        assert_eq!(
            builder().generated_set_template(0, &bad).unwrap_err().code,
            reason
        );
    }
    let (index, base) = manufactured(spec(0, true, false));
    let mut s = EditorSession::from_bytes(&base, "set-member-reject.d2s").unwrap();
    apply(
        &mut s,
        UiIntent::DeleteItem {
            item_index: index as i32,
        },
    );
    let redo = s.to_save_bytes().unwrap();
    apply(&mut s, UiIntent::Undo);
    let mut wrong = spec(0, false, false);
    wrong.code = "cap".into();
    assert_eq!(reject(&mut s, spawn(wrong)), "template_base_mismatch");
    for inferred in [false, true] {
        for maximum in [false, true] {
            assert_eq!(
                reject(&mut s, spawn(spec(128, inferred, maximum))),
                "missing_source_value"
            );
        }
    }
    apply(&mut s, UiIntent::Redo);
    assert_eq!(s.to_save_bytes().unwrap(), redo);
}

#[invariant_test]
fn projected_members_remain_current_through_other_item_edits_and_draft_cancel() {
    let (mut s, index) = equipped_pair();
    let before = s.to_save_bytes().unwrap();
    for _ in 0..3 {
        state(&s, index, [false, true]);
        assert_eq!(s.to_save_bytes().unwrap(), before);
    }
    apply(
        &mut s,
        UiIntent::SetAffixRangeStrict {
            item_index: (index + 2) as i32,
            stat_id: 19,
            param: 0,
            strict: false,
        },
    );
    apply(
        &mut s,
        UiIntent::MutateItemProperty {
            item_index: (index + 2) as i32,
            stat_id: 19,
            delta: 1,
        },
    );
    state(&s, index, [false, true]);
    let edited = s.to_save_bytes().unwrap();
    apply(
        &mut s,
        UiIntent::OpenItemForgeDraft {
            item_index: index as i32,
        },
    );
    let projected = s.project();
    let draft = projected.active_item_draft.unwrap();
    assert_eq!(
        draft
            .card
            .piece_set_bonuses
            .iter()
            .map(|b| b.active)
            .collect::<Vec<_>>(),
        [false, true]
    );
    apply(
        &mut s,
        UiIntent::SetAffixRangeStrict {
            item_index: index as i32,
            stat_id: 20,
            param: 0,
            strict: false,
        },
    );
    apply(
        &mut s,
        UiIntent::MutateItemProperty {
            item_index: index as i32,
            stat_id: 20,
            delta: 1,
        },
    );
    assert_eq!(
        s.project()
            .active_item_draft
            .unwrap()
            .card
            .piece_set_bonuses
            .iter()
            .map(|b| b.active)
            .collect::<Vec<_>>(),
        [false, true]
    );
    apply(&mut s, UiIntent::DiscardItemForgeDraft);
    assert_eq!(s.to_save_bytes().unwrap(), edited);
    apply(&mut s, UiIntent::Undo);
    assert_eq!(s.to_save_bytes().unwrap(), before);
    state(&s, index, [false, true]);
}

#[invariant_test]
fn explicit_public_set_rolls_recreate_mixed_bonus_bits_and_histories() {
    let mut cases = 0;
    for (mana, poison) in [(21, 26), (22, 25)] {
        for inferred in [false, true] {
            let mut recipe = spec(0, inferred, false);
            recipe.roll = ManufactureRollPolicy::RollSet {
                primary: vec![(1, 15), (2, 15)],
                bonuses: vec![vec![(1, mana)], vec![(1, poison)], vec![], vec![], vec![]],
            };
            let index = read(CARRIER).len();
            let mut session = EditorSession::from_bytes(CARRIER, "explicit-set").unwrap();
            apply(&mut session, spawn(recipe));
            let mut cap = spec(0, false, false);
            cap.code = "cap".into();
            cap.kind = ManufactureKind::ManufactureNormal;
            apply(&mut session, spawn(cap));
            let base = session.to_save_bytes().unwrap();
            let made = read(&base);
            let target = &made[index];
            assert_eq!(target.set_list_count, 2);
            assert_eq!(target.set_attributes[0][0].value, mana);
            assert_eq!(target.set_attributes[1][0].value, poison);
            let mut normal = spec(0, false, false);
            normal.kind = ManufactureKind::ManufactureNormal;
            let blank = manufacture_v3_item(&normal, target.header.id.unwrap()).unwrap();
            let authored = ItemBuilder::with_item(blank)
                .generated_set_template(
                    0,
                    &SetTemplateRoll {
                        primary: AffixRoll::Values(vec![(1, 15), (2, 15)]),
                        bonuses: [
                            AffixRoll::Values(vec![(1, mana)]),
                            AffixRoll::Values(vec![(1, poison)]),
                            AffixRoll::Values(vec![]),
                            AffixRoll::Values(vec![]),
                            AffixRoll::Values(vec![]),
                        ],
                    },
                )
                .unwrap()
                .placement(
                    target.header.mode,
                    target.header.location,
                    target.header.x,
                    target.header.y,
                    target.header.page,
                )
                .build();
            assert!(authored.bits.is_empty() && authored.segments.is_empty());
            assert_eq!(
                authored.to_bits_d2r_v3(&HuffmanTree::new()).unwrap(),
                bits(&base, target.range.start, target.range.end)
            );
            proof(
                &format!("explicit-set-factory-{mana}-{poison}-{inferred}.d2s"),
                &base,
            );
            for draft in [false, true] {
                let mut edit = EditorSession::from_bytes(&base, "explicit-set-edit").unwrap();
                if draft {
                    apply(
                        &mut edit,
                        UiIntent::OpenItemForgeDraft {
                            item_index: index as i32,
                        },
                    );
                }
                apply(
                    &mut edit,
                    UiIntent::SetAffixRangeStrict {
                        item_index: index as i32,
                        stat_id: 20,
                        param: 0,
                        strict: false,
                    },
                );
                apply(
                    &mut edit,
                    UiIntent::MutateItemProperty {
                        item_index: index as i32,
                        stat_id: 20,
                        delta: -1,
                    },
                );
                apply(&mut edit, UiIntent::Undo);
                if !draft {
                    assert_eq!(edit.to_save_bytes().unwrap(), base);
                }
                apply(&mut edit, UiIntent::Redo);
                if draft {
                    apply(&mut edit, UiIntent::ApplyItemForgeDraft);
                }
                let changed = edit.to_save_bytes().unwrap();
                let after = read(&changed);
                assert_eq!(changed.len(), base.len());
                assert_eq!(made.len(), after.len());
                assert_eq!(after[index].set_attributes[0][0].value, mana);
                assert_eq!(after[index].set_attributes[1][0].value, poison);
                assert_eq!(
                    values(&after[index].set_attributes[0]),
                    values(&target.set_attributes[0])
                );
                assert_eq!(
                    values(&after[index].set_attributes[1]),
                    values(&target.set_attributes[1])
                );
                let p = target.properties.iter().find(|p| p.stat_id == 20).unwrap();
                assert_eq!(p.range.end - p.range.start, 15);
                for bit in 0..base.len() as u64 * 8 {
                    if !(64..128).contains(&bit) && !(p.range.end - 6..p.range.end).contains(&bit) {
                        assert_eq!(
                            bits(&base, bit, bit + 1),
                            bits(&changed, bit, bit + 1),
                            "collateral {bit}"
                        );
                    }
                }
                assert_eq!(
                    after[index]
                        .properties
                        .iter()
                        .find(|p| p.stat_id == 20)
                        .unwrap()
                        .value,
                    14
                );
                let reopened = EditorSession::from_bytes(&changed, "explicit-set-reopen").unwrap();
                assert_eq!(reopened.to_save_bytes().unwrap(), changed);
                let header = d2r_core::save::Save::from_bytes(&changed).unwrap().header;
                assert_eq!(header.file_size as usize, changed.len());
                assert_eq!(
                    header.checksum,
                    d2r_core::save::recalculate_checksum(&changed).unwrap()
                );
                apply(&mut edit, UiIntent::Undo);
                assert_eq!(edit.to_save_bytes().unwrap(), base);
                apply(&mut edit, UiIntent::Redo);
                assert_eq!(edit.to_save_bytes().unwrap(), changed);
                proof(
                    &format!("explicit-set-edit-{mana}-{poison}-{inferred}-{draft}.d2s"),
                    &changed,
                );
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 8);
}

#[invariant_test]
fn invalid_public_set_rolls_keep_source_guards_and_actual_redo() {
    let mut good = spec(0, true, false);
    good.roll = ManufactureRollPolicy::RollSet {
        primary: vec![(1, 15), (2, 15)],
        bonuses: vec![vec![(1, 22)], vec![(1, 25)], vec![], vec![], vec![]],
    };
    let mut session = EditorSession::from_bytes(CARRIER, "set-roll-rejections").unwrap();
    apply(&mut session, spawn(good.clone()));
    let expected = session.to_save_bytes().unwrap();
    apply(&mut session, UiIntent::Undo);
    assert!(session.project().can_redo);
    let template = serde_json::to_value(&good).unwrap();
    let mut bad = Vec::new();
    for primary in [
        serde_json::json!([]),
        serde_json::json!([[1, 15], [1, 15]]),
        serde_json::json!([[1, 15], [3, 15]]),
    ] {
        let mut r = template.clone();
        r["roll"]["RollSet"]["primary"] = primary;
        bad.push((r, "invalid_roll_slots"));
    }
    let mut r = template.clone();
    r["roll"]["RollSet"]["primary"] = serde_json::json!([[1, 15], [2, 16]]);
    bad.push((r, "roll_out_of_range"));
    for bonus in [serde_json::json!([]), serde_json::json!([[1, 22], [1, 22]])] {
        let mut r = template.clone();
        r["roll"]["RollSet"]["bonuses"][0] = bonus;
        bad.push((r, "invalid_roll_slots"));
    }
    let mut r = template.clone();
    r["roll"]["RollSet"]["bonuses"][1] = serde_json::json!([[1, 27]]);
    bad.push((r, "roll_out_of_range"));
    let mut r = template.clone();
    r["roll"]["RollSet"]["bonuses"][4] = serde_json::json!([[1, 1]]);
    bad.push((r, "invalid_roll_slots"));
    for len in [4, 6] {
        let mut r = template.clone();
        r["roll"]["RollSet"]["bonuses"] = serde_json::json!(vec![Vec::<(u32, i32)>::new(); len]);
        bad.push((r, "set_roll_list_count"));
    }
    let mut r = template.clone();
    r["kind"] = serde_json::json!("ManufactureNormal");
    r["code"] = serde_json::json!("cap");
    bad.push((r, "set_roll_quality"));
    let mut r = template.clone();
    r["kind"] = serde_json::json!({"ManufactureSet":{"set_item_id":128}});
    r["code"] = serde_json::json!("ghm");
    r["roll"]["RollSet"] =
        serde_json::json!({"primary":[[1,30],[2,15]],"bonuses":[[[1,0],[2,16]],[],[],[],[]]});
    bad.push((r, "missing_source_value"));
    assert_eq!(bad.len(), 12);
    for (recipe, reason) in bad {
        let recipe: ManufactureItemSpec = serde_json::from_value(recipe).unwrap();
        assert_eq!(reject(&mut session, spawn(recipe)), reason);
        assert!(session.project().can_redo);
    }
    apply(&mut session, UiIntent::Redo);
    assert_eq!(session.to_save_bytes().unwrap(), expected);
}
