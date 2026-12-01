use d2r_core::data::affix_construction::AFFIX_CREATION_DEFINITIONS;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{HuffmanTree, Item, ItemBuilder, ItemEditorExt};
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy, manufacture_v3_item,
};
use d2r_core::projection::{EditorSession, ShopSpawnTarget, UiIntent};
use d2r_core::save::rebuild_item_section;
use d2r_macros::{invariant_test, settled_contract_test};
use std::io::Write;

const NATIVE: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Start_NightmareEntered.d2s"
));
const CARRIER: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/savegames/retail/amazon_initial.d2s"
));
const CASES: &[(&str, &str, i32)] = &[
    ("cm3", "prefix", 602),
    ("cm3", "prefix", 603),
    ("cm3", "prefix", 604),
    ("cm2", "prefix", 605),
    ("cm2", "prefix", 606),
    ("cm1", "prefix", 607),
    ("rin", "suffix", 228),
    ("rin", "suffix", 229),
    ("rin", "suffix", 230),
    ("rin", "suffix", 231),
    ("amu", "suffix", 229),
    ("ci0", "suffix", 229),
];

fn magic(code: &str, kind: &str, id: Option<i32>, maximum: bool) -> ManufactureItemSpec {
    ManufactureItemSpec {
        code: code.into(),
        kind: ManufactureKind::ManufactureMagic {
            prefix_id: (kind == "prefix").then_some(id).flatten(),
            suffix_id: (kind == "suffix").then_some(id).flatten(),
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

fn composed_magic(code: &str, kind: &str, id: Option<i32>) -> ManufactureItemSpec {
    let mut spec = magic(code, kind, id, true);
    if let ManufactureKind::ManufactureMagic {
        prefix_id,
        suffix_id,
    } = &mut spec.kind
    {
        if kind == "prefix" {
            *suffix_id = Some(match code {
                "cm1" => 347,
                "cm2" => 341,
                "cm3" => 332,
                _ => panic!("unsupported charm control"),
            });
        } else {
            *prefix_id = Some(304);
        }
    }
    spec
}

fn minimum(item: &Item) -> Vec<(u32, u32, i32)> {
    item.properties
        .iter()
        .filter(|p| matches!(p.stat_id, 21 | 23 | 159))
        .map(|p| (p.stat_id, p.param, p.value))
        .collect()
}

fn read(bytes: &[u8]) -> Vec<Item> {
    let stream = PlayerItemStream::read(bytes, &HuffmanTree::new()).unwrap();
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    assert!(stream.diagnostics.is_empty());
    stream.items
}

fn span(bytes: &[u8], start: u64, end: u64) -> Vec<bool> {
    (start..end)
        .map(|bit| bytes[bit as usize / 8] & (1 << (bit % 8)) != 0)
        .collect()
}

fn item_bits(bytes: &[u8], item: &Item) -> Vec<bool> {
    span(bytes, item.range.start, item.range.end)
}

fn apply(session: &mut EditorSession, intent: UiIntent) {
    let result = session.apply_intent(intent);
    assert!(result.ok, "{:?}", result.rejection);
}

fn manufactured(spec: ManufactureItemSpec) -> (usize, Vec<u8>) {
    let mut session = EditorSession::from_bytes(CARRIER, "carrier.d2s").unwrap();
    let index = read(CARRIER).len();
    apply(
        &mut session,
        UiIntent::ManufactureItem {
            spec,
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    );
    (index, session.to_save_bytes().unwrap())
}

fn affix(index: usize, kind: &str, id: Option<i32>) -> UiIntent {
    UiIntent::SetItemAffixSlot {
        item_index: index as i32,
        slot_index: if kind == "prefix" { 0 } else { 1 },
        affix_id: id,
        apply_effects: true,
    }
}

fn proof(name: &str, bytes: &[u8]) {
    if let Some(root) = std::env::var_os("D2R_SYMMETRY_PROOF_DIR") {
        let path = std::path::PathBuf::from(root).join(name);
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .unwrap()
            .write_all(bytes)
            .unwrap();
    }
}

fn collateral(before: &[u8], after: &[u8]) {
    let old = read(before);
    let new = read(after);
    assert_eq!(new.len(), old.len() + 1);
    for (a, b) in old.iter().zip(&new) {
        assert_eq!(item_bits(before, a), item_bits(after, b));
    }
    // Only the file length/checksum and the primary item count precede insertion.
    for bit in 0..old[0].range.start - 16 {
        if !(64..128).contains(&bit) {
            assert_eq!(span(before, bit, bit + 1), span(after, bit, bit + 1));
        }
    }
    assert_eq!(
        span(
            before,
            old.last().unwrap().range.end,
            before.len() as u64 * 8
        ),
        span(after, new.last().unwrap().range.end, after.len() as u64 * 8)
    );
}

#[settled_contract_test]
fn manufacture_nonweapon_minimum_endpoints() {
    for &(code, kind, id) in CASES {
        let source = AFFIX_CREATION_DEFINITIONS
            .iter()
            .find(|d| d.kind == kind && d.id == id as u32)
            .unwrap();
        assert_eq!(source.modifiers.len(), 1);
        assert_eq!(source.modifiers[0].code, "dmg-min");
        for maximum in [false, true] {
            let value = if maximum {
                source.modifiers[0].source_max
            } else {
                source.modifiers[0].source_min
            }
            .unwrap() as i32;
            let item = manufacture_v3_item(&magic(code, kind, Some(id), maximum), 0xA102_0000)
                .unwrap_or_else(|e| panic!("{code}/{kind}/{id}/{maximum}: {}", e.raw_code));
            assert_eq!(
                minimum(&item),
                [(21, 0, value), (23, 0, value), (159, 0, value)]
            );
            assert!(item.bits.is_empty() && item.segments.is_empty());
            assert_eq!(
                if kind == "prefix" {
                    item.magic_prefix
                } else {
                    item.magic_suffix
                },
                Some(id as u16)
            );
            assert_eq!(
                item.properties.iter().filter(|p| p.stat_id != 511).count(),
                3
            );
        }
    }
}

fn bloodfist(armor_roll: i32) -> Item {
    let spec = ManufactureItemSpec {
        code: "vgl".into(),
        kind: ManufactureKind::ManufactureUnique { unique_id: 103 },
        roll: ManufactureRollPolicy::RollUnique {
            values: vec![(1, 5), (2, 40), (3, 30), (4, 10), (5, armor_roll), (6, 10)],
        },
        item_level: Some(22),
        quantity: None,
        ethereal: false,
        sockets: None,
        staffmods: vec![],
        automagic_row_id: None,
        graphics: None,
    };
    let mut item = manufacture_v3_item(&spec, 471_408_693).unwrap();
    item.set_owner_bucket(0, 10, 1);
    let mut item = ItemBuilder::with_item(item)
        .placement(1, 10, 10, 0, 0)
        .build();
    item.edit().set_defense(7).set_durability(14, 14).commit();
    item
}

#[invariant_test]
fn native_bloodfist_factory_matches_full_boundary_and_save() {
    let tree = HuffmanTree::new();
    let mut items = read(NATIVE);
    let native = &items[13];
    assert_eq!(native.code.trim(), "vgl");
    assert_eq!((native.range.start, native.range.end), (10200, 10512));
    assert_eq!(minimum(native), [(21, 0, 5), (23, 0, 5), (159, 0, 5)]);
    let authored = bloodfist(14);
    assert!(authored.bits.is_empty() && authored.segments.is_empty());
    let expected = item_bits(NATIVE, native);
    assert_eq!(authored.to_bits_d2r_v3(&tree).unwrap(), expected);
    let wrong = bloodfist(15).to_bits_d2r_v3(&tree).unwrap();
    assert_eq!(wrong.len(), expected.len());
    assert_ne!(
        wrong, expected,
        "equal-size wrong source roll must fail the oracle"
    );
    items[13] = authored;
    let rebuilt = rebuild_item_section(NATIVE, &items, &tree, false).unwrap();
    assert_eq!(rebuilt, NATIVE);
    proof("native-bloodfist.d2s", &rebuilt);
}

#[invariant_test]
fn nonweapon_forge_direct_and_draft_match_manufacture_and_inverse() {
    for (code, kind, id) in [
        ("cm1", "prefix", 607),
        ("cm2", "prefix", 606),
        ("cm3", "prefix", 603),
        ("rin", "suffix", 229),
        ("amu", "suffix", 229),
        ("ci0", "suffix", 229),
    ] {
        let (index, base) = manufactured(composed_magic(code, kind, None));
        let (_, expected) = manufactured(composed_magic(code, kind, Some(id)));
        collateral(CARRIER, &expected);
        assert_eq!(minimum(&read(&expected)[index]).len(), 3);
        for draft in [false, true] {
            let mut session = EditorSession::from_bytes(&base, "nonweapon.d2s").unwrap();
            if draft {
                apply(
                    &mut session,
                    UiIntent::OpenItemForgeDraft {
                        item_index: index as i32,
                    },
                );
            }
            apply(&mut session, affix(index, kind, Some(id)));
            if draft {
                assert_eq!(session.to_save_bytes().unwrap(), base);
                apply(&mut session, UiIntent::ApplyItemForgeDraft);
            }
            assert_eq!(
                session.to_save_bytes().unwrap(),
                expected,
                "{code}/draft={draft}"
            );
            apply(&mut session, UiIntent::Undo);
            assert_eq!(session.to_save_bytes().unwrap(), base);
            apply(&mut session, UiIntent::Redo);
            assert_eq!(session.to_save_bytes().unwrap(), expected);
            apply(&mut session, affix(index, kind, Some(id)));
            assert_eq!(session.to_save_bytes().unwrap(), expected);
            apply(&mut session, affix(index, kind, None));
            assert_eq!(session.to_save_bytes().unwrap(), base);
        }
        let mut cancelled = EditorSession::from_bytes(&base, "cancel.d2s").unwrap();
        apply(
            &mut cancelled,
            UiIntent::OpenItemForgeDraft {
                item_index: index as i32,
            },
        );
        apply(&mut cancelled, affix(index, kind, Some(id)));
        apply(&mut cancelled, UiIntent::DiscardItemForgeDraft);
        assert_eq!(cancelled.to_save_bytes().unwrap(), base);
        let mut reopened = EditorSession::from_bytes(&expected, "reopened.d2s").unwrap();
        apply(
            &mut reopened,
            UiIntent::DeleteItem {
                item_index: index as i32,
            },
        );
        assert_eq!(reopened.to_save_bytes().unwrap(), CARRIER);
        proof(&format!("nonweapon-{code}.d2s"), &expected);
    }
}

#[invariant_test]
fn nonweapon_minimum_rejections_preserve_state_and_redo() {
    match manufacture_v3_item(&magic("cm1", "prefix", Some(602), true), 0xA102_0000) {
        Err(error) => assert_eq!(error.raw_code, "ineligible_item_type"),
        Ok(_) => panic!("large-charm-only prefix admitted on small charm"),
    }
    let (index, source) = manufactured(composed_magic("rin", "suffix", Some(229)));
    let mut altered = EditorSession::from_bytes(&source, "alter.d2s").unwrap();
    apply(
        &mut altered,
        UiIntent::MutateItemProperty {
            item_index: index as i32,
            stat_id: 21,
            delta: -1,
        },
    );
    let bytes = altered.to_save_bytes().unwrap();
    assert_eq!(
        minimum(&read(&bytes)[index]),
        [(21, 0, 4), (23, 0, 5), (159, 0, 5)]
    );
    let mut session = EditorSession::from_bytes(&bytes, "unequal.d2s").unwrap();
    apply(
        &mut session,
        UiIntent::MutateItemProperty {
            item_index: index as i32,
            stat_id: 23,
            delta: -1,
        },
    );
    let redo_output = session.to_save_bytes().unwrap();
    apply(&mut session, UiIntent::Undo);
    assert_eq!(session.to_save_bytes().unwrap(), bytes);
    let before = session.project();
    assert!(before.can_redo);
    let rejected = session.apply_intent(affix(index, "suffix", None));
    assert!(!rejected.ok);
    assert_eq!(
        rejected.rejection.unwrap().raw_code,
        "affix_flat_damage_unresolved"
    );
    let after = session.project();
    assert_eq!(format!("{:?}", after.items), format!("{:?}", before.items));
    assert_eq!(
        (after.dirty, after.can_undo, after.can_redo),
        (before.dirty, before.can_undo, before.can_redo)
    );
    assert_eq!(session.to_save_bytes().unwrap(), bytes);
    apply(&mut session, UiIntent::Redo);
    assert_eq!(session.to_save_bytes().unwrap(), redo_output);
}
