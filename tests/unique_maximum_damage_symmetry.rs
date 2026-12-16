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

const CASES: &[(i32, &str, &[(u32, i32)])] = &[
    (6, "bax", &[(24, 9)]),
    (37, "flb", &[(22, 15), (24, 15)]),
    (39, "dgr", &[(22, 15)]),
    (74, "fhl", &[(22, 8), (24, 8), (160, 8)]),
];
fn unique(id: i32, code: &str, maximum: bool) -> ManufactureItemSpec {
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
fn maxima(item: &Item) -> Vec<(u32, i32)> {
    item.properties
        .iter()
        .filter(|p| [22, 24, 160].contains(&p.stat_id))
        .map(|p| (p.stat_id, p.value))
        .collect()
}
fn wire(bytes: &[u8], index: usize, expected: &[(u32, i32)]) {
    let items = read(bytes);
    assert_eq!(maxima(&items[index]), expected);
    for &(id, value) in expected {
        let p = items[index]
            .properties
            .iter()
            .find(|p| p.stat_id == id)
            .unwrap();
        assert_eq!((p.param, p.raw_value), (0, value));
        assert!(p.is_verified() && !p.is_opaque && p.opaque_bits.is_none());
        let field: Vec<_> = (0..9)
            .map(|b| id & (1 << b) != 0)
            .chain((0..7).map(|b| value & (1 << b) != 0))
            .collect();
        assert_eq!(bits(bytes, p.range.end - 16, p.range.end), field);
    }
}
fn convert(index: usize, id: i32) -> UiIntent {
    UiIntent::ConvertItemToUnique {
        item_index: index as i32,
        unique_id: id,
        allow_any_base: false,
    }
}

#[invariant_test]
fn gull_factory_uses_host_maximum_and_preserves_negative_mana() {
    for maximum in [false, true] {
        for code in ["dgr", ""] {
            let item = manufacture_v3_item(&unique(39, code, maximum), 0xA119_0001).unwrap();
            assert!(item.bits.is_empty() && item.segments.is_empty());
            assert_eq!(maxima(&item), [(22, 15)]);
            assert_eq!(value(&item, 21), Some(1));
            assert_eq!(value(&item, 9), Some(-5));
            assert_eq!(value(&item, 80), Some(100));
            assert_eq!(item.properties.len(), 5);
            let (index, save) = manufactured(unique(39, code, maximum));
            wire(&save, index, &[(22, 15)]);
            collateral(&save);
            let items = read(&save);
            let mana = items[index]
                .properties
                .iter()
                .find(|p| p.stat_id == 9)
                .unwrap();
            assert_eq!((mana.value, mana.raw_value), (-5, 27));
        }
    }
}

#[invariant_test]
fn canonical_unique_maximum_profiles_keep_channels_physical_and_coded_companions() {
    for &(id, code, expected) in CASES {
        for maximum in [false, true] {
            let mut plain = unique(id, code, maximum);
            plain.kind = ManufactureKind::ManufactureNormal;
            let physical = manufacture_v3_item(&plain, 0xA119_0001).unwrap();
            let model = manufacture_v3_item(&unique(id, code, maximum), 0xA119_0001).unwrap();
            assert!(model.bits.is_empty() && model.segments.is_empty());
            assert_eq!(maxima(&model), expected);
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
            let (index, save) = manufactured(unique(id, code, maximum));
            let (_, inferred) = manufactured(unique(id, "", maximum));
            assert_eq!(save, inferred);
            wire(&save, index, expected);
            collateral(&save);
            let parsed = read(&save);
            assert_eq!(
                model
                    .properties
                    .iter()
                    .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
                    .collect::<Vec<_>>(),
                parsed[index]
                    .properties
                    .iter()
                    .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
                    .collect::<Vec<_>>()
            );
            proof(&format!("unique-max-{id}-{maximum}.d2s"), &save);
        }
    }
}

#[invariant_test]
fn product_unique_conversion_matches_minimum_factory_direct_draft_and_history() {
    for &(id, code, expected_keys) in CASES {
        let mut normal = unique(id, code, false);
        normal.kind = ManufactureKind::ManufactureNormal;
        let (index, base) = manufactured(normal);
        let (_, expected) = manufactured(unique(id, code, false));
        for draft in [false, true] {
            let mut session = EditorSession::from_bytes(&base, "unique-max-convert.d2s").unwrap();
            if draft {
                apply(
                    &mut session,
                    UiIntent::OpenItemForgeDraft {
                        item_index: index as i32,
                    },
                );
            }
            apply(&mut session, convert(index, id));
            if draft {
                assert_eq!(session.to_save_bytes().unwrap(), base);
                apply(&mut session, UiIntent::ApplyItemForgeDraft);
            }
            assert_eq!(
                session.to_save_bytes().unwrap(),
                expected,
                "minimum conversion policy for {id}/{code}/{draft}"
            );
            wire(&expected, index, expected_keys);
            collateral(&expected);
            apply(&mut session, UiIntent::Undo);
            assert_eq!(session.to_save_bytes().unwrap(), base);
            apply(&mut session, UiIntent::Redo);
            assert_eq!(session.to_save_bytes().unwrap(), expected);
            apply(&mut session, convert(index, id));
            assert_eq!(session.to_save_bytes().unwrap(), expected);
            apply(&mut session, UiIntent::Undo);
            assert_eq!(session.to_save_bytes().unwrap(), expected);
            apply(&mut session, UiIntent::Undo);
            assert_eq!(session.to_save_bytes().unwrap(), base);
            apply(&mut session, UiIntent::Redo);
            apply(&mut session, UiIntent::Redo);
            assert_eq!(session.to_save_bytes().unwrap(), expected);
        }
        let mut cancel = EditorSession::from_bytes(&base, "unique-max-cancel.d2s").unwrap();
        apply(
            &mut cancel,
            UiIntent::OpenItemForgeDraft {
                item_index: index as i32,
            },
        );
        apply(&mut cancel, convert(index, id));
        apply(&mut cancel, UiIntent::DiscardItemForgeDraft);
        assert_eq!(cancel.to_save_bytes().unwrap(), base);
        let mut reopened = EditorSession::from_bytes(&expected, "unique-max-reopen.d2s").unwrap();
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
fn declared_free_base_constructor_uses_actual_host_and_keeps_quantity() {
    for (code, channels, quantity) in [
        ("dgr", vec![22], None),
        ("bax", vec![24], None),
        ("flb", vec![22, 24], None),
        ("tax", vec![22, 160], Some(47)),
        ("rin", vec![22, 24, 160], None),
    ] {
        let base = || {
            let builder = ItemBuilder::new()
                .header(ItemHeader {
                    flags: 0x0080_0010,
                    version: 101,
                    is_identified: true,
                    ..Default::default()
                })
                .code(format!("{code:<4}"))
                .identity(0xA119_0020, 85)
                .quality(ItemQuality::Normal)
                .placement(0, 0, 0, 0, 0)
                .d2r_v3_auxiliary(D2rV3AuxiliaryData {
                    save_version: 105,
                    stored_in: Some(1),
                    ..Default::default()
                });
            if code == "rin" {
                builder
            } else {
                builder
                    .generated_base_physical_with_quantity(None, None, quantity)
                    .unwrap()
            }
        };
        let physical = base().build();
        for roll in [AffixRoll::Minimum, AffixRoll::Maximum] {
            let authored = base()
                .generated_unique_template_with_base_policy(6, &roll, true)
                .unwrap()
                .build();
            assert!(authored.bits.is_empty() && authored.segments.is_empty());
            assert_eq!(
                maxima(&authored),
                channels.iter().map(|&id| (id, 9)).collect::<Vec<_>>()
            );
            assert_eq!(
                (
                    authored.defense,
                    authored.max_durability,
                    authored.current_durability,
                    authored.quantity
                ),
                (
                    physical.defense,
                    physical.max_durability,
                    physical.current_durability,
                    physical.quantity
                )
            );
            let emitted = authored.to_bits_d2r_v3(&HuffmanTree::new()).unwrap();
            let mut container = vec![0; 4 + emitted.len().div_ceil(8)];
            container[..4].copy_from_slice(b"JM\x01\x00");
            for (bit, value) in emitted.iter().enumerate() {
                if *value {
                    container[4 + bit / 8] |= 1 << (bit % 8);
                }
            }
            let parsed =
                Item::read_counted_list_d2r_v3(&container, 0, &HuffmanTree::new(), 105).unwrap();
            assert_eq!(parsed.len(), 1);
            assert_eq!(maxima(&parsed[0]), maxima(&authored));
            assert_eq!(parsed[0].quantity, quantity);
            assert_eq!(
                authored
                    .properties
                    .iter()
                    .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
                    .collect::<Vec<_>>(),
                parsed[0]
                    .properties
                    .iter()
                    .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
                    .collect::<Vec<_>>()
            );
        }
    }
}

#[invariant_test]
fn invalid_source_rolls_and_conversion_context_preserve_actual_redo() {
    let (index, save) = manufactured(unique(39, "dgr", false));
    let mut session = EditorSession::from_bytes(&save, "unique-max-rejection.d2s").unwrap();
    apply(
        &mut session,
        UiIntent::DeleteItem {
            item_index: index as i32,
        },
    );
    let redo = session.to_save_bytes().unwrap();
    apply(&mut session, UiIntent::Undo);
    for value in [0, 14, 16, 128] {
        let mut spec = unique(39, "dgr", false);
        spec.roll = ManufactureRollPolicy::RollUnique {
            values: vec![(1, 1), (2, value), (3, 100), (4, -5)],
        };
        assert_eq!(
            reject(
                &mut session,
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
            &mut session,
            UiIntent::ManufactureItem {
                spec: unique(39, "bax", false),
                target_container: ShopSpawnTarget::SpawnInventory
            }
        ),
        "template_base_mismatch"
    );
    assert_eq!(
        reject(&mut session, convert(index, 6)),
        "unique_base_mismatch"
    );
    apply(&mut session, UiIntent::Redo);
    assert_eq!(session.to_save_bytes().unwrap(), redo);
}
