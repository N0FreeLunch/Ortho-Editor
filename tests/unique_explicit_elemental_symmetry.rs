use d2r_core::domain::item::builder::AffixRoll;
use d2r_core::domain::item::entity::D2rV3AuxiliaryData;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{HuffmanTree, Item, ItemBuilder, ItemHeader, ItemQuality};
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

const NATIVE: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/savegames/gameplay/normal/act4/TESTDRUID_Act4_HellforgeHammer.d2s"
));
const CASES: &[(i32, &str, u32, i32, i32, i32)] = &[
    (126, "hfh", 48, 5, 20, 20),
    (127, "qf1", 50, 1, 20, 20),
    (128, "qf2", 50, 1, 40, 40),
    (2, "2ax", 48, 8, 12, 12),
    (3, "mpi", 50, 1, 12, 15),
    (122, "rin", 50, 1, 12, 12),
];
fn unique(id: i32, code: &str, max: bool) -> ManufactureItemSpec {
    ManufactureItemSpec {
        code: code.into(),
        kind: ManufactureKind::ManufactureUnique { unique_id: id },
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
fn profile(item: &Item) -> Vec<(u32, u32, i32, i32)> {
    item.properties
        .iter()
        .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
        .collect()
}
fn base_kind(code: &str) -> ManufactureKind {
    if code == "rin" {
        ManufactureKind::ManufactureMagic {
            prefix_id: Some(304),
            suffix_id: None,
        }
    } else {
        ManufactureKind::ManufactureNormal
    }
}
fn elemental(item: &Item) -> Vec<(u32, i32)> {
    item.properties
        .iter()
        .filter(|p| [48, 49, 50, 51].contains(&p.stat_id))
        .map(|p| (p.stat_id, p.value))
        .collect()
}
fn wire(bytes: &[u8], index: usize, first: u32, min: i32, max: i32) {
    let parsed = read(bytes);
    let item = &parsed[index];
    assert_eq!(elemental(item), vec![(first, min), (first + 1, max)]);
    let a = item.properties.iter().find(|p| p.stat_id == first).unwrap();
    let b = item
        .properties
        .iter()
        .find(|p| p.stat_id == first + 1)
        .unwrap();
    let wa = d2r_core::domain::stats::stat_save_bits(first).unwrap();
    let wb = d2r_core::domain::stats::stat_save_bits(first + 1).unwrap();
    assert_eq!(a.range.end - a.range.start, u64::from(wa) + 9);
    assert_eq!(b.range.start, a.range.end);
    assert_eq!(b.range.end - b.range.start, u64::from(wb));
    for (p, v) in [(a, min), (b, max)] {
        assert_eq!((p.param, p.raw_value), (0, v));
        assert!(p.is_verified() && !p.is_opaque && p.opaque_bits.is_none());
    }
    let expected: Vec<_> = (0..9)
        .map(|n| first & (1 << n) != 0)
        .chain((0..wa).map(|n| min & (1 << n) != 0))
        .chain((0..wb).map(|n| max & (1 << n) != 0))
        .collect();
    assert_eq!(bits(bytes, a.range.start, b.range.end), expected);
}
fn convert(index: usize, id: i32) -> UiIntent {
    UiIntent::ConvertItemToUnique {
        item_index: index as i32,
        unique_id: id,
        allow_any_base: false,
    }
}

#[invariant_test]
fn native_hammer_is_manufactured_from_zero_with_full_224_bit_and_save_identity() {
    let original = read(NATIVE);
    assert_eq!(original.len(), 49);
    assert_eq!(
        (original[45].range.start, original[45].range.end),
        (14656, 14880)
    );
    assert_eq!(original[45].unique_id, Some(126));
    for (n, roll) in [
        AffixRoll::Minimum,
        AffixRoll::Maximum,
        AffixRoll::Values(vec![(1, 5), (2, 20), (3, 40), (4, 35)]),
    ]
    .iter()
    .enumerate()
    {
        let item = ItemBuilder::new()
            .header(ItemHeader {
                flags: 0x00800010,
                is_identified: true,
                ..Default::default()
            })
            .version(101)
            .code("hfh ")
            .identity(1597939544, 28)
            .quality(ItemQuality::Normal)
            .placement(0, 0, 0, 0, 3)
            .d2r_v3_auxiliary(D2rV3AuxiliaryData {
                save_version: 105,
                stored_in: Some(4),
                ..Default::default()
            })
            .generated_base_physical(None, Some(28))
            .unwrap()
            .generated_unique_template(126, roll)
            .unwrap()
            .build();
        assert!(item.bits.is_empty() && item.segments.is_empty());
        assert_eq!(
            (item.max_durability, item.current_durability),
            (Some(55), Some(28))
        );
        assert_eq!(
            profile(&item),
            vec![
                (31, 0, 35, 45),
                (39, 0, 40, 240),
                (48, 0, 5, 5),
                (49, 0, 20, 20),
                (511, 0, 0, 0)
            ]
        );
        let emitted = item.to_bits_d2r_v3(&HuffmanTree::new()).unwrap();
        assert_eq!(emitted.len(), 224);
        assert_eq!(emitted, bits(NATIVE, 14656, 14880));
        let mut items = read(NATIVE);
        items[45] = item;
        let save = d2r_core::save::rebuild_item_section(NATIVE, &items, &HuffmanTree::new(), false)
            .unwrap();
        assert_eq!(save, NATIVE);
        wire(&save, 45, 48, 5, 20);
        if n == 0 {
            proof("native-hammer.d2s", &save);
        }
    }
}

#[invariant_test]
fn fixed_variable_and_nonweapon_unique_factories_preserve_complete_grouped_channels() {
    for &(id, code, first, min, max_lo, max_hi) in CASES {
        for maximum in [false, true] {
            let spec = unique(id, code, maximum);
            let mut normal = spec.clone();
            normal.kind = base_kind(code);
            let physical = manufacture_v3_item(&normal, 0xA1230001).unwrap();
            let model = manufacture_v3_item(&spec, 0xA1230001).unwrap();
            assert!(model.bits.is_empty() && model.segments.is_empty());
            assert_eq!(
                (
                    model.defense,
                    model.max_durability,
                    model.current_durability,
                    model.quantity
                ),
                (
                    physical.defense,
                    physical.max_durability,
                    physical.current_durability,
                    physical.quantity
                )
            );
            let (index, save) = manufactured(spec);
            let (_, inferred) = manufactured(unique(id, "", maximum));
            assert_eq!(save, inferred);
            wire(
                &save,
                index,
                first,
                min,
                if maximum { max_hi } else { max_lo },
            );
            assert_eq!(profile(&read(&save)[index]), profile(&model));
            collateral(&save);
            proof(&format!("explicit-element-{id}-{maximum}.d2s"), &save);
        }
    }
}

#[invariant_test]
fn direct_draft_conversion_matches_independent_minimum_factory_and_history() {
    for &(id, code, first, min, max, _) in CASES {
        let mut normal = unique(id, code, false);
        normal.kind = base_kind(code);
        let (index, base) = manufactured(normal);
        let (_, expected) = manufactured(unique(id, code, false));
        for draft in [false, true] {
            let mut s = EditorSession::from_bytes(&base, "explicit-element-convert.d2s").unwrap();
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
            assert_eq!(s.to_save_bytes().unwrap(), expected);
            wire(&expected, index, first, min, max);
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
        let mut cancel = EditorSession::from_bytes(&base, "explicit-element-cancel.d2s").unwrap();
        apply(
            &mut cancel,
            UiIntent::OpenItemForgeDraft {
                item_index: index as i32,
            },
        );
        apply(&mut cancel, convert(index, id));
        apply(&mut cancel, UiIntent::DiscardItemForgeDraft);
        assert_eq!(cancel.to_save_bytes().unwrap(), base);
        let mut reopened =
            EditorSession::from_bytes(&expected, "explicit-element-reopen.d2s").unwrap();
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
fn independently_selected_scalar_operands_share_the_existing_pair_codec() {
    let mut spec = unique(3, "mpi", false);
    spec.roll = ManufactureRollPolicy::RollUnique {
        values: vec![(1, 2), (2, 20), (3, 1), (4, 13), (5, 75), (6, 80), (7, 15)],
    };
    let (index, save) = manufactured(spec);
    wire(&save, index, 50, 1, 13);
    let parsed = read(&save);
    for (id, value) in [(19, 75), (17, 80), (18, 80)] {
        assert_eq!(
            parsed[index]
                .properties
                .iter()
                .find(|p| p.stat_id == id)
                .unwrap()
                .value,
            value
        );
    }
    collateral(&save);
    proof("explicit-element-mixed.d2s", &save);
}

#[invariant_test]
fn invalid_complete_source_rolls_and_context_leave_actual_redo_unchanged() {
    let (index, save) = manufactured(unique(3, "mpi", false));
    let mut s = EditorSession::from_bytes(&save, "explicit-element-reject.d2s").unwrap();
    apply(
        &mut s,
        UiIntent::DeleteItem {
            item_index: index as i32,
        },
    );
    let redo = s.to_save_bytes().unwrap();
    apply(&mut s, UiIntent::Undo);
    for max in [0, 11, 16, 1024] {
        let mut spec = unique(3, "mpi", false);
        spec.roll = ManufactureRollPolicy::RollUnique {
            values: vec![(1, 2), (2, 20), (3, 1), (4, max), (5, 50), (6, 60), (7, 15)],
        };
        assert_eq!(
            reject(
                &mut s,
                UiIntent::ManufactureItem {
                    spec,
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
                spec: unique(126, "qf1", false),
                target_container: ShopSpawnTarget::SpawnInventory
            }
        ),
        "template_base_mismatch"
    );
    assert_eq!(reject(&mut s, convert(index, 126)), "unique_base_mismatch");
    apply(&mut s, UiIntent::Redo);
    assert_eq!(s.to_save_bytes().unwrap(), redo);
}
