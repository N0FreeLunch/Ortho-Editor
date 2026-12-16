use d2r_core::domain::item::builder::AffixRoll;
use d2r_core::domain::item::entity::D2rV3AuxiliaryData;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{HuffmanTree, Item, ItemBuilder, ItemHeader, ItemQuality};
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy, manufacture_v3_item,
};
use d2r_core::projection::{EditorSession, ShopSpawnTarget, UiIntent};
use d2r_core::save::rebuild_item_section;
use d2r_macros::invariant_test;
use std::io::Write;

const CARRIER: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/savegames/retail/amazon_initial.d2s"
));
const NATIVE: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/savegames/gameplay/normal/act2/TESTDRUID_Q3_AmuletFoundNoTalk.d2s"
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

fn unique(id: i32, code: &str, maximum: bool) -> ManufactureItemSpec {
    ManufactureItemSpec {
        code: code.into(),
        kind: ManufactureKind::ManufactureUnique { unique_id: id },
        roll: if maximum {
            ManufactureRollPolicy::RollMaximum
        } else {
            ManufactureRollPolicy::RollMinimum
        },
        item_level: Some(14),
        quantity: None,
        ethereal: false,
        sockets: None,
        staffmods: vec![],
        automagic_row_id: None,
        graphics: (id == 123).then_some(1),
    }
}
fn property_edit(index: usize, stat: i32, delta: i32) -> UiIntent {
    UiIntent::MutateItemProperty {
        item_index: index as i32,
        stat_id: stat,
        delta,
    }
}
fn assert_viper(item: &Item) {
    assert_eq!(item.code.trim(), "vip");
    assert_eq!(item.unique_id, Some(123));
    assert_eq!(item.header.quality, Some(ItemQuality::Unique));
    assert_eq!(
        item.properties
            .iter()
            .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
            .collect::<Vec<_>>(),
        vec![
            (7, 0, 10, 42),
            (9, 0, 10, 42),
            (45, 0, 25, 225),
            (511, 0, 0, 0)
        ]
    );
}
fn viper_wire(bytes: &[u8], index: usize) {
    let items = read(bytes);
    let item = &items[index];
    assert_viper(item);
    for (id, raw, width) in [(7, 42, 9), (9, 42, 8), (45, 225, 9)] {
        let p = item.properties.iter().find(|p| p.stat_id == id).unwrap();
        let field: Vec<_> = (0..9)
            .map(|b| id & (1 << b) != 0)
            .chain((0..width).map(|b| raw & (1 << b) != 0))
            .collect();
        assert_eq!(bits(bytes, p.range.end - 9 - width, p.range.end), field);
    }
}

#[invariant_test]
fn native_viper_is_manufactured_from_coded_slots_with_208_bit_symmetry() {
    let original = read(NATIVE);
    assert_eq!(original.len(), 44);
    assert_eq!(
        (original[41].range.start, original[41].range.end),
        (12896, 13104)
    );
    assert_viper(&original[41]);
    let expected = bits(NATIVE, 12896, 13104);
    for roll in [AffixRoll::Minimum, AffixRoll::Maximum] {
        let authored = ItemBuilder::new()
            .header(ItemHeader {
                flags: 0x0080_0010,
                version: 101,
                is_identified: true,
                ..Default::default()
            })
            .code("vip ")
            .identity(3_987_908_670, 14)
            .quality(ItemQuality::Normal)
            .placement(0, 0, 4, 3, 0)
            .graphics(Some(1))
            .d2r_v3_auxiliary(D2rV3AuxiliaryData {
                save_version: 105,
                stored_in: Some(1),
                ..Default::default()
            })
            .generated_unique_template(123, &roll)
            .unwrap()
            .build();
        assert!(authored.bits.is_empty() && authored.segments.is_empty());
        assert_viper(&authored);
        let generated = authored.to_bits_d2r_v3(&HuffmanTree::new()).unwrap();
        assert_eq!(generated.len(), 208);
        assert_eq!(
            generated.iter().zip(&expected).position(|(a, b)| a != b),
            None
        );
        let mut items = read(NATIVE);
        items[41] = authored;
        let save = rebuild_item_section(NATIVE, &items, &HuffmanTree::new(), false).unwrap();
        assert_eq!(save, NATIVE);
        viper_wire(&save, 41);
    }
}

#[invariant_test]
fn unique_viper_explicit_inferred_factory_and_product_history_agree() {
    let mut fixed = None;
    for maximum in [false, true] {
        for code in ["vip", ""] {
            let model = manufacture_v3_item(&unique(123, code, maximum), 0xA117_0001).unwrap();
            assert!(model.bits.is_empty() && model.segments.is_empty());
            assert_viper(&model);
            let (index, expected) = manufactured(unique(123, code, maximum));
            if let Some(ref first) = fixed {
                assert_eq!(&expected, first);
            } else {
                fixed = Some(expected.clone());
            }
            viper_wire(&expected, index);
            collateral(&expected);
            for draft in [false, true] {
                let mut session = EditorSession::from_bytes(&expected, "viper-edit.d2s").unwrap();
                apply(
                    &mut session,
                    UiIntent::SetAffixRangeStrict {
                        item_index: index as i32,
                        stat_id: 45,
                        param: 0,
                        strict: false,
                    },
                );
                if draft {
                    apply(
                        &mut session,
                        UiIntent::OpenItemForgeDraft {
                            item_index: index as i32,
                        },
                    );
                }
                apply(&mut session, property_edit(index, 45, 1));
                if draft {
                    assert_eq!(session.to_save_bytes().unwrap(), expected);
                    apply(&mut session, UiIntent::ApplyItemForgeDraft);
                }
                let changed = session.to_save_bytes().unwrap();
                assert_eq!(value(&read(&changed)[index], 45), Some(26));
                collateral(&changed);
                apply(&mut session, UiIntent::Undo);
                assert_eq!(session.to_save_bytes().unwrap(), expected);
                apply(&mut session, UiIntent::Redo);
                assert_eq!(session.to_save_bytes().unwrap(), changed);
                apply(&mut session, property_edit(index, 45, -1));
                assert_eq!(session.to_save_bytes().unwrap(), expected);
            }
            let mut session = EditorSession::from_bytes(CARRIER, "viper-history.d2s").unwrap();
            apply(
                &mut session,
                UiIntent::ManufactureItem {
                    spec: unique(123, code, maximum),
                    target_container: ShopSpawnTarget::SpawnInventory,
                },
            );
            assert_eq!(session.to_save_bytes().unwrap(), expected);
            apply(&mut session, UiIntent::Undo);
            assert_eq!(session.to_save_bytes().unwrap(), CARRIER);
            apply(&mut session, UiIntent::Redo);
            assert_eq!(session.to_save_bytes().unwrap(), expected);
            let mut reopened = EditorSession::from_bytes(&expected, "viper-reopen.d2s").unwrap();
            apply(
                &mut reopened,
                UiIntent::DeleteItem {
                    item_index: index as i32,
                },
            );
            assert_eq!(reopened.to_save_bytes().unwrap(), CARRIER);
            proof(
                &format!(
                    "unique-viper-{}-{maximum}.d2s",
                    if code.is_empty() {
                        "inferred"
                    } else {
                        "explicit"
                    }
                ),
                &expected,
            );
        }
    }
}

#[invariant_test]
fn invalid_quality_disabled_and_invalid_roll_rejections_preserve_real_redo() {
    let (index, save) = manufactured(unique(123, "", true));
    let mut session = EditorSession::from_bytes(&save, "viper-rejections.d2s").unwrap();
    assert_eq!(
        reject(&mut session, property_edit(index, 45, 1)),
        "affix_stat_value_out_of_range"
    );
    apply(
        &mut session,
        UiIntent::SetAffixRangeStrict {
            item_index: index as i32,
            stat_id: 45,
            param: 0,
            strict: false,
        },
    );
    apply(&mut session, property_edit(index, 45, 1));
    let redo = session.to_save_bytes().unwrap();
    apply(&mut session, UiIntent::Undo);
    let mut magic = unique(123, "vip", true);
    magic.kind = ManufactureKind::ManufactureMagic {
        prefix_id: Some(199),
        suffix_id: None,
    };
    for (spec, expected) in [
        (magic, "v3_serialize_rejected"),
        (unique(263, "", true), "disabled_unique_template"),
        (unique(123, "rin", true), "template_base_mismatch"),
    ] {
        assert_eq!(
            reject(
                &mut session,
                UiIntent::ManufactureItem {
                    spec,
                    target_container: ShopSpawnTarget::SpawnInventory
                }
            ),
            expected
        );
    }
    let mut invalid = unique(123, "", true);
    invalid.roll = ManufactureRollPolicy::RollUnique {
        values: vec![(1, 11), (2, 25), (3, 10)],
    };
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
    apply(&mut session, UiIntent::Redo);
    assert_eq!(session.to_save_bytes().unwrap(), redo);
}
