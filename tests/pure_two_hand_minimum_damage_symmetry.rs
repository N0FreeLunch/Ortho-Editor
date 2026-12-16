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

const CASES: &[(i32, &str, i32, i32)] = &[
    (8, "gax", 14, 14),
    (9, "gix", 8, 8),
    (43, "spr", 10, 10),
    (60, "hbw", 1, 1),
    (193, "8l8", 5, 10),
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
fn damage(item: &Item) -> Vec<(u32, i32)> {
    item.properties
        .iter()
        .filter(|p| [21, 23, 159].contains(&p.stat_id))
        .map(|p| (p.stat_id, p.value))
        .collect()
}
fn profile(item: &Item) -> Vec<(u32, u32, i32, i32)> {
    item.properties
        .iter()
        .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
        .collect()
}
fn expected(id: i32, max: bool) -> Vec<(u32, i32)> {
    let pair = |a, b| if max { b } else { a };
    match id {
        8 => vec![
            (9, 25),
            (17, pair(50, 80)),
            (18, pair(50, 80)),
            (23, 14),
            (48, 15),
            (49, 35),
            (62, pair(10, 13)),
            (89, 4),
            (511, 0),
        ],
        9 => vec![
            (0, pair(20, 30)),
            (17, pair(80, 120)),
            (18, pair(80, 120)),
            (23, 8),
            (24, pair(15, 25)),
            (91, 20),
            (136, 33),
            (511, 0),
        ],
        43 => vec![
            (19, 35),
            (23, 10),
            (48, 3),
            (49, 6),
            (89, 2),
            (122, 100),
            (511, 0),
        ],
        60 => vec![
            (17, pair(40, 50)),
            (18, pair(40, 50)),
            (19, 50),
            (23, 1),
            (24, 3),
            (93, 30),
            (157, 3),
            (511, 0),
        ],
        193 => vec![
            (7, 50),
            (17, pair(190, 230)),
            (18, pair(190, 230)),
            (23, pair(5, 10)),
            (24, pair(20, 30)),
            (32, 80),
            (81, 1),
            (83, 2),
            (511, 0),
        ],
        _ => unreachable!(),
    }
}
fn wire(bytes: &[u8], index: usize, expected: &[(u32, i32)]) {
    let parsed = read(bytes);
    assert_eq!(damage(&parsed[index]), expected);
    for &(id, value) in expected {
        let p = parsed[index]
            .properties
            .iter()
            .find(|p| p.stat_id == id)
            .unwrap();
        let width = d2r_core::domain::stats::stat_save_bits(id).unwrap();
        assert_eq!(width, 6);
        assert_eq!((p.param, p.raw_value), (0, value));
        assert!(p.is_verified() && !p.is_opaque && p.opaque_bits.is_none());
        let field: Vec<_> = (0..9)
            .map(|b| id & (1 << b) != 0)
            .chain((0..width).map(|b| value & (1 << b) != 0))
            .collect();
        assert_eq!(
            bits(bytes, p.range.end - u64::from(width) - 9, p.range.end),
            field
        );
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
fn canonical_pure_two_hand_factory_preserves_all_source_effects_and_wire_channels() {
    for &(id, code, min, max) in CASES {
        for maximum in [false, true] {
            let spec = unique(id, code, maximum);
            let mut normal = spec.clone();
            normal.kind = ManufactureKind::ManufactureNormal;
            let physical = manufacture_v3_item(&normal, 0xA1210001).unwrap();
            let model = manufacture_v3_item(&spec, 0xA1210001).unwrap();
            assert!(model.bits.is_empty() && model.segments.is_empty());
            assert_eq!(
                model
                    .properties
                    .iter()
                    .map(|p| (p.stat_id, p.value))
                    .collect::<Vec<_>>(),
                expected(id, maximum)
            );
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
            wire(&save, index, &[(23, if maximum { max } else { min })]);
            collateral(&save);
            assert_eq!(profile(&read(&save)[index]), profile(&model));
            proof(&format!("pure-min-{id}-{maximum}.d2s"), &save);
        }
    }
}

#[invariant_test]
fn magic_factory_and_direct_draft_forge_share_secondary_minimum_and_history() {
    for &(_, code, _, _) in CASES {
        let mut base_spec = unique(9, code, true);
        base_spec.kind = ManufactureKind::ManufactureMagic {
            prefix_id: Some(189),
            suffix_id: None,
        };
        let (index, base) = manufactured(base_spec.clone());
        let mut full_spec = base_spec.clone();
        full_spec.kind = ManufactureKind::ManufactureMagic {
            prefix_id: Some(189),
            suffix_id: Some(223),
        };
        let (_, expected) = manufactured(full_spec);
        wire(&expected, index, &[(23, 2)]);
        collateral(&expected);
        let intent = |affix_id| UiIntent::SetItemAffixSlot {
            item_index: index as i32,
            slot_index: 1,
            affix_id,
            apply_effects: true,
        };
        for draft in [false, true] {
            let mut s = EditorSession::from_bytes(&base, "pure-min-magic.d2s").unwrap();
            if draft {
                apply(
                    &mut s,
                    UiIntent::OpenItemForgeDraft {
                        item_index: index as i32,
                    },
                );
            }
            apply(&mut s, intent(Some(223)));
            if draft {
                assert_eq!(s.to_save_bytes().unwrap(), base);
                apply(&mut s, UiIntent::ApplyItemForgeDraft);
            }
            assert_eq!(s.to_save_bytes().unwrap(), expected);
            apply(&mut s, UiIntent::Undo);
            assert_eq!(s.to_save_bytes().unwrap(), base);
            apply(&mut s, UiIntent::Redo);
            assert_eq!(s.to_save_bytes().unwrap(), expected);
            apply(&mut s, intent(Some(223)));
            assert_eq!(s.to_save_bytes().unwrap(), expected);
            apply(&mut s, intent(None));
            assert_eq!(s.to_save_bytes().unwrap(), base);
            apply(&mut s, UiIntent::Undo);
            assert_eq!(s.to_save_bytes().unwrap(), expected);
        }
        let mut cancel = EditorSession::from_bytes(&base, "pure-min-cancel.d2s").unwrap();
        apply(
            &mut cancel,
            UiIntent::OpenItemForgeDraft {
                item_index: index as i32,
            },
        );
        apply(&mut cancel, intent(Some(223)));
        apply(&mut cancel, UiIntent::DiscardItemForgeDraft);
        assert_eq!(cancel.to_save_bytes().unwrap(), base);
    }
}

#[invariant_test]
fn direct_draft_unique_conversion_matches_complete_minimum_factory() {
    for &(id, code, min, _) in CASES {
        let mut normal = unique(id, code, false);
        normal.kind = ManufactureKind::ManufactureNormal;
        let (index, base) = manufactured(normal);
        let (_, expected) = manufactured(unique(id, code, false));
        for draft in [false, true] {
            let mut s = EditorSession::from_bytes(&base, "pure-min-unique.d2s").unwrap();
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
            wire(&expected, index, &[(23, min)]);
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
        let mut reopened = EditorSession::from_bytes(&expected, "pure-min-reopen.d2s").unwrap();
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
fn declared_free_host_profiles_keep_minimum_channels_and_throw_quantity() {
    for (code, channels, quantity) in [
        ("dgr", vec![21], None),
        ("gax", vec![23], None),
        ("flb", vec![21, 23], None),
        ("tax", vec![21, 159], Some(47)),
        ("rin", vec![21, 23, 159], None),
    ] {
        let base = || {
            let b = ItemBuilder::new()
                .header(ItemHeader {
                    flags: 0x00800010,
                    is_identified: true,
                    ..Default::default()
                })
                .version(101)
                .code(format!("{code:<4}"))
                .identity(0xA1210040, 85)
                .quality(ItemQuality::Normal)
                .placement(0, 0, 0, 0, 0)
                .d2r_v3_auxiliary(D2rV3AuxiliaryData {
                    save_version: 105,
                    stored_in: Some(1),
                    ..Default::default()
                });
            if code == "rin" {
                b
            } else {
                b.generated_base_physical_with_quantity(None, None, quantity)
                    .unwrap()
            }
        };
        let physical = base().build();
        for roll in [AffixRoll::Minimum, AffixRoll::Maximum] {
            let item = base()
                .generated_unique_template_with_base_policy(43, &roll, true)
                .unwrap()
                .build();
            assert!(item.bits.is_empty() && item.segments.is_empty());
            assert_eq!(
                damage(&item),
                channels.iter().map(|&id| (id, 10)).collect::<Vec<_>>()
            );
            assert_eq!(
                (
                    item.defense,
                    item.max_durability,
                    item.current_durability,
                    item.quantity
                ),
                (
                    physical.defense,
                    physical.max_durability,
                    physical.current_durability,
                    physical.quantity
                )
            );
            let emitted = item.to_bits_d2r_v3(&HuffmanTree::new()).unwrap();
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
            assert_eq!(profile(&parsed[0]), profile(&item));
            assert_eq!(parsed[0].quantity, quantity);
        }
    }
}

#[invariant_test]
fn invalid_minimum_source_rolls_and_base_context_preserve_actual_redo() {
    let (index, save) = manufactured(unique(193, "8l8", false));
    let mut s = EditorSession::from_bytes(&save, "pure-min-reject.d2s").unwrap();
    apply(
        &mut s,
        UiIntent::DeleteItem {
            item_index: index as i32,
        },
    );
    let redo = s.to_save_bytes().unwrap();
    apply(&mut s, UiIntent::Undo);
    for amount in [0, 4, 11, 128] {
        let mut spec = unique(193, "8l8", false);
        spec.roll = ManufactureRollPolicy::RollUnique {
            values: vec![
                (1, 2),
                (2, 190),
                (3, 80),
                (4, 1),
                (5, 50),
                (6, amount),
                (7, 20),
            ],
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
                spec: unique(9, "gax", false),
                target_container: ShopSpawnTarget::SpawnInventory
            }
        ),
        "template_base_mismatch"
    );
    assert_eq!(reject(&mut s, convert(index, 9)), "unique_base_mismatch");
    apply(&mut s, UiIntent::Redo);
    assert_eq!(s.to_save_bytes().unwrap(), redo);
}
