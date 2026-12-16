use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{HuffmanTree, Item};
use d2r_core::projection::manufacture::{
    ManufactureAffixRoll, ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy,
    manufacture_v3_item,
};
use d2r_core::projection::{EditorSession, ShopSpawnTarget, UiIntent};
use d2r_macros::{invariant_test, settled_contract_test};
use std::io::Write;

const CARRIER: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/savegames/retail/amazon_initial.d2s"
));
const LIGHTSABRE: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/savegames/gameplay/items/NEC_ITEM_Unique_Lightsabre_7cr.d2s"
));
const CASES: &[(&str, i32)] = &[("mac", 189), ("cap", 1), ("ci0", 436), ("7cr", 189)];

fn spec(code: &str, prefix: i32, flag: bool, roll: ManufactureRollPolicy) -> ManufactureItemSpec {
    ManufactureItemSpec {
        code: code.into(),
        kind: ManufactureKind::ManufactureMagic {
            prefix_id: Some(prefix),
            suffix_id: flag.then_some(404),
        },
        roll,
        item_level: Some(85),
        quantity: None,
        ethereal: false,
        sockets: None,
        staffmods: vec![],
        automagic_row_id: None,
        graphics: None,
    }
}

fn explicit(value: i32) -> ManufactureRollPolicy {
    ManufactureRollPolicy::RollAffixes {
        maximum: true,
        slots: vec![ManufactureAffixRoll {
            slot: 1,
            values: vec![(1, value)],
        }],
    }
}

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

fn affix(index: usize, flag: bool, effects: bool) -> UiIntent {
    UiIntent::SetItemAffixSlot {
        item_index: index as i32,
        slot_index: 1,
        affix_id: flag.then_some(404),
        apply_effects: effects,
    }
}

fn manufactured(recipe: ManufactureItemSpec) -> (usize, Vec<u8>) {
    let index = read(CARRIER).len();
    let mut session = EditorSession::from_bytes(CARRIER, "flag-carrier.d2s").unwrap();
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

fn flag(item: &Item) -> Option<(i32, i32)> {
    let mut flags = item.properties.iter().filter(|p| p.stat_id == 152);
    let property = flags.next()?;
    assert!(flags.next().is_none());
    assert_eq!(property.param, 0);
    assert!(property.is_verified() && !property.is_opaque && property.opaque_bits.is_none());
    Some((property.value, property.raw_value))
}

fn wire(bytes: &[u8], index: usize) {
    let items = read(bytes);
    assert_eq!(flag(&items[index]), Some((1, 1)));
    let property = items[index]
        .properties
        .iter()
        .find(|p| p.stat_id == 152)
        .unwrap();
    let expected = (0..9)
        .map(|bit| 152 & (1 << bit) != 0)
        .chain([true])
        .collect::<Vec<_>>();
    assert_eq!(
        bits(bytes, property.range.end - 10, property.range.end),
        expected
    );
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

fn missing(session: &EditorSession, index: usize) -> bool {
    session
        .project()
        .items
        .iter()
        .find(|item| item.index == index as i32)
        .unwrap()
        .affix_slots[1]
        .missing_options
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

#[settled_contract_test]
fn fixed_flag_factory_rolls_preserve_physical_context() {
    for &(code, prefix) in CASES {
        for roll in [
            ManufactureRollPolicy::RollMinimum,
            ManufactureRollPolicy::RollMaximum,
            explicit(1),
        ] {
            let peer_roll = if matches!(roll, ManufactureRollPolicy::RollMinimum) {
                ManufactureRollPolicy::RollMinimum
            } else {
                ManufactureRollPolicy::RollMaximum
            };
            let base =
                manufacture_v3_item(&spec(code, prefix, false, peer_roll), 0xA110_0000).unwrap();
            let item = manufacture_v3_item(&spec(code, prefix, true, roll), 0xA110_0000)
                .unwrap_or_else(|e| panic!("{code}: {}", e.raw_code));
            assert_eq!(flag(&item), Some((1, 1)));
            assert_eq!(
                (item.max_durability, item.current_durability),
                (base.max_durability, base.current_durability)
            );
            let props = |item: &Item| {
                item.properties
                    .iter()
                    .filter(|p| p.stat_id != 152)
                    .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
                    .collect::<Vec<_>>()
            };
            assert_eq!(props(&item), props(&base));
            assert!(item.bits.is_empty() && item.segments.is_empty());
            assert_eq!(item.magic_suffix, Some(404));
        }
        for value in [0, 2] {
            let error =
                manufacture_v3_item(&spec(code, prefix, true, explicit(value)), 0xA110_0000)
                    .err()
                    .expect("fixed flag must reject other rolls");
            assert_eq!(error.raw_code, "roll_out_of_range");
        }
    }
    let native = read(LIGHTSABRE);
    assert_eq!(native.len(), 1);
    assert_eq!(native[0].code.trim(), "7cr");
    assert_eq!(
        (native[0].max_durability, native[0].current_durability),
        (Some(0), None)
    );
    assert_eq!(flag(&native[0]), None);
}

#[invariant_test]
fn flag_forge_direct_draft_and_history_match_independent_factory() {
    for &(code, prefix) in CASES {
        let (index, base) = manufactured(spec(
            code,
            prefix,
            false,
            ManufactureRollPolicy::RollMaximum,
        ));
        let (_, expected) =
            manufactured(spec(code, prefix, true, ManufactureRollPolicy::RollMaximum));
        collateral(&expected);
        wire(&expected, index);
        let old = read(&base);
        let new = read(&expected);
        assert_eq!(
            (new[index].max_durability, new[index].current_durability),
            (old[index].max_durability, old[index].current_durability)
        );
        if code == "ci0" {
            let properties = &new[index].properties;
            assert!(
                properties.iter().position(|p| p.stat_id == 152).unwrap()
                    < properties.iter().position(|p| p.stat_id == 188).unwrap()
            );
        }
        for draft in [false, true] {
            let mut session = EditorSession::from_bytes(&base, "flag-forge.d2s").unwrap();
            if draft {
                apply(
                    &mut session,
                    UiIntent::OpenItemForgeDraft {
                        item_index: index as i32,
                    },
                );
            }
            apply(&mut session, affix(index, true, true));
            if draft {
                assert_eq!(session.to_save_bytes().unwrap(), base);
                apply(&mut session, UiIntent::ApplyItemForgeDraft);
            }
            assert_eq!(
                session.to_save_bytes().unwrap(),
                expected,
                "{code}/draft={draft}"
            );
            assert!(!missing(&session, index));
            apply(&mut session, affix(index, true, true));
            assert_eq!(session.to_save_bytes().unwrap(), expected);
            apply(&mut session, UiIntent::Undo);
            assert_eq!(session.to_save_bytes().unwrap(), expected);
            apply(&mut session, UiIntent::Undo);
            assert_eq!(session.to_save_bytes().unwrap(), base);
            apply(&mut session, UiIntent::Redo);
            assert_eq!(session.to_save_bytes().unwrap(), expected);
            apply(&mut session, UiIntent::Redo);
            assert_eq!(session.to_save_bytes().unwrap(), expected);
            apply(&mut session, affix(index, false, true));
            assert_eq!(session.to_save_bytes().unwrap(), base);
        }
        let mut cancelled = EditorSession::from_bytes(&base, "flag-cancel.d2s").unwrap();
        apply(
            &mut cancelled,
            UiIntent::OpenItemForgeDraft {
                item_index: index as i32,
            },
        );
        apply(&mut cancelled, affix(index, true, true));
        apply(&mut cancelled, UiIntent::DiscardItemForgeDraft);
        assert_eq!(cancelled.to_save_bytes().unwrap(), base);
        let mut reopened = EditorSession::from_bytes(&expected, "flag-reopened.d2s").unwrap();
        apply(
            &mut reopened,
            UiIntent::DeleteItem {
                item_index: index as i32,
            },
        );
        assert_eq!(reopened.to_save_bytes().unwrap(), CARRIER);
        proof(&format!("flag-{code}.d2s"), &expected);
    }
}

#[invariant_test]
fn flag_missing_fill_and_owner_value_context_rejections_are_atomic() {
    let (index, expected) =
        manufactured(spec("ci0", 436, true, ManufactureRollPolicy::RollMaximum));
    let (_, base) = manufactured(spec("ci0", 436, false, ManufactureRollPolicy::RollMaximum));
    let mut removed = EditorSession::from_bytes(&expected, "missing-flag.d2s").unwrap();
    apply(
        &mut removed,
        UiIntent::RemoveItemProperty {
            item_index: index as i32,
            stat_id: 152,
        },
    );
    let missing_bytes = removed.to_save_bytes().unwrap();
    assert!(missing(&removed, index));
    apply(&mut removed, affix(index, true, true));
    assert_eq!(removed.to_save_bytes().unwrap(), expected);
    apply(&mut removed, UiIntent::Undo);
    assert_eq!(removed.to_save_bytes().unwrap(), missing_bytes);
    apply(&mut removed, UiIntent::Redo);
    assert_eq!(removed.to_save_bytes().unwrap(), expected);
    for value in [0, 2] {
        let mut session = EditorSession::from_bytes(&expected, "flag-range.d2s").unwrap();
        reject(
            &mut session,
            UiIntent::MutateItemProperty {
                item_index: index as i32,
                stat_id: 152,
                delta: value - 1,
            },
        );
    }
    for value in [0, 1] {
        let mut session = EditorSession::from_bytes(&base, "foreign-flag.d2s").unwrap();
        apply(
            &mut session,
            UiIntent::AddItemProperty {
                item_index: index as i32,
                stat_id: 152,
                value,
                param: 0,
            },
        );
        apply(&mut session, affix(index, true, false));
        let redo = session.to_save_bytes().unwrap();
        apply(&mut session, UiIntent::Undo);
        assert!(session.project().can_redo);
        assert_eq!(
            reject(&mut session, affix(index, true, true)),
            "affix_indestructible_owner_unresolved"
        );
        apply(&mut session, UiIntent::Redo);
        assert_eq!(session.to_save_bytes().unwrap(), redo);
        if value == 0 {
            assert!(missing(&session, index));
            assert_eq!(
                reject(&mut session, affix(index, true, true)),
                "affix_indestructible_owner_unresolved"
            );
        }
    }
    let mut slot = EditorSession::from_bytes(&base, "invalid-flag-slot.d2s").unwrap();
    reject(
        &mut slot,
        UiIntent::SetItemAffixSlot {
            item_index: index as i32,
            slot_index: 2,
            affix_id: Some(404),
            apply_effects: true,
        },
    );
    for code in ["rin", "sbw", "tkf"] {
        let mut invalid = spec(code, 189, true, ManufactureRollPolicy::RollMaximum);
        invalid.kind = ManufactureKind::ManufactureMagic {
            prefix_id: None,
            suffix_id: Some(404),
        };
        assert!(manufacture_v3_item(&invalid, 0xA110_0000).is_err());
    }
    let mut invalid = spec("mac", 189, true, ManufactureRollPolicy::RollMaximum);
    invalid.kind = ManufactureKind::ManufactureRare {
        prefix_ids: vec![189],
        suffix_ids: vec![404],
    };
    assert!(manufacture_v3_item(&invalid, 0xA110_0000).is_err());
}

#[invariant_test]
fn unique_template_uses_the_fixed_flag_without_erasing_other_effects() {
    for roll in [
        ManufactureRollPolicy::RollMinimum,
        ManufactureRollPolicy::RollMaximum,
    ] {
        let mut recipe = spec("9ax", 189, false, roll);
        recipe.kind = ManufactureKind::ManufactureUnique { unique_id: 130 };
        let (index, bytes) = manufactured(recipe);
        let items = read(&bytes);
        wire(&bytes, index);
        collateral(&bytes);
        for (id, value) in [(141, 35), (135, 25), (93, 30), (21, 30), (22, 50)] {
            assert!(
                items[index]
                    .properties
                    .iter()
                    .any(|p| p.stat_id == id && p.value == value)
            );
        }
        assert!(items[index].max_durability.is_some_and(|max| max > 0));
        proof(
            &format!(
                "flag-unique-{}.d2s",
                items[index]
                    .properties
                    .iter()
                    .find(|p| p.stat_id == 17)
                    .unwrap()
                    .value
            ),
            &bytes,
        );
    }
}
