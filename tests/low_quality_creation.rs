use d2r_core::domain::item::builder::{LowQualityDurability, LowQualityPhysicalFields};
use d2r_core::domain::item::entity::D2rV3AuxiliaryData;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{Item, ItemBuilder, ItemHeader, ItemQuality};
use d2r_core::item::HuffmanTree;
use d2r_core::save::{Save, rebuild_item_section, recalculate_checksum};
use d2r_macros::{invariant_test, settled_contract_test};

const SOURCE: &[u8] = include_bytes!("fixtures/savegames/beta/amazon_v105_slice2_equipment.d2s");
const CAP_INDEX: usize = 8;
const CAP_FIELDS: LowQualityPhysicalFields = LowQualityPhysicalFields {
    defense: Some(3),
    durability: Some(LowQualityDurability {
        current: 1,
        maximum: 3,
    }),
    quantity: None,
};

fn base(code: &str, seed: u32, mode: u8, location: u8, x: u8) -> ItemBuilder {
    ItemBuilder::new()
        .header(ItemHeader {
            flags: 8_388_624,
            is_identified: true,
            ..Default::default()
        })
        .code(code)
        .version(101)
        .identity(seed, 1)
        .placement(mode, location, x, 0, 0)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(u8::from(mode == 0)),
            ..Default::default()
        })
}

fn cap(subtype: u8) -> Item {
    base("cap ", 958_277_232, 1, 1, 1)
        .generated_low_quality(subtype, CAP_FIELDS)
        .unwrap()
        .build()
}

fn bits(bytes: &[u8], item: &Item) -> Vec<bool> {
    (item.range.start..item.range.end)
        .map(|bit| bytes[bit as usize / 8] & (1 << (bit % 8)) != 0)
        .collect()
}

fn read(bytes: &[u8], tree: &HuffmanTree) -> PlayerItemStream {
    let stream = PlayerItemStream::read(bytes, tree).unwrap();
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    stream
}

fn assert_fields(item: &Item, subtype: u8, fields: LowQualityPhysicalFields) {
    let maximum = fields.durability.map_or(0, |wear| wear.maximum);
    let current = fields.durability.map(|wear| wear.current);
    assert_eq!(item.quality, Some(ItemQuality::Low));
    assert_eq!(item.low_high_graphic_bits, Some(subtype));
    assert_eq!(item.defense, fields.defense);
    assert_eq!(item.body.defense, fields.defense);
    assert_eq!(item.current_durability, current);
    assert_eq!(item.body.current_durability, current);
    assert_eq!(item.max_durability, Some(maximum));
    assert_eq!(item.body.max_durability, Some(maximum));
    assert_eq!(item.quantity, fields.quantity);
    assert_eq!(item.body.quantity, fields.quantity);
    assert!(item.properties_complete);
    assert!(item.properties.iter().all(|entry| entry.stat_id == 511));
    assert_eq!(item.properties, item.stats.properties);
}

#[invariant_test]
fn generated_cracked_cap_restores_the_natural_item_and_save() {
    let tree = HuffmanTree::new();
    let mut original = read(SOURCE, &tree).items;
    let native = original.remove(CAP_INDEX);
    assert_eq!(native.code.trim(), "cap");
    assert_eq!((native.range.start, native.range.end), (8440, 8608));
    assert_fields(&native, 1, CAP_FIELDS);

    let authored = cap(1);
    assert!(
        authored.bits.is_empty() && authored.segments.is_empty() && authored.gap_bits.is_empty()
    );
    assert_eq!((authored.range.start, authored.range.end), (0, 0));
    assert_fields(&authored, 1, CAP_FIELDS);
    let expected = bits(SOURCE, &native);
    assert_eq!(authored.to_bits_d2r_v3(&tree).unwrap(), expected);
    let different_subtype = cap(0).to_bits_d2r_v3(&tree).unwrap();
    assert_eq!(different_subtype.len(), expected.len());
    assert_eq!(
        different_subtype
            .iter()
            .zip(&expected)
            .filter(|(a, b)| a != b)
            .count(),
        1
    );

    let vacant = rebuild_item_section(SOURCE, &original, &tree, false).unwrap();
    let mut remaining = read(&vacant, &tree).items;
    assert_eq!(remaining.len(), 15);
    for (old, new) in original.iter().zip(&remaining) {
        assert_eq!(bits(SOURCE, old), bits(&vacant, new));
    }
    remaining.insert(CAP_INDEX, authored);
    let output = rebuild_item_section(&vacant, &remaining, &tree, false).unwrap();
    assert_eq!(output, SOURCE);
    assert_eq!(
        Save::from_bytes(&output).unwrap().header.checksum,
        recalculate_checksum(&output).unwrap()
    );
    let mut reparsed = read(&output, &tree).items;
    let restored = reparsed.remove(CAP_INDEX);
    assert_fields(&restored, 1, CAP_FIELDS);
    assert_eq!(bits(&output, &restored), expected);
    assert_eq!(
        rebuild_item_section(&output, &reparsed, &tree, false).unwrap(),
        vacant
    );

    if let Some(directory) = std::env::var_os("ORTHO_LOW_QUALITY_PROOF_DIR") {
        use std::io::Write;
        let path = std::path::PathBuf::from(directory).join("manufactured-cracked-cap.d2s");
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .unwrap()
            .write_all(&output)
            .unwrap();
    }
}

#[settled_contract_test]
fn low_subtypes_cover_armor_weapons_and_quantity_ownership() {
    let tree = HuffmanTree::new();
    let leaf = LowQualityPhysicalFields {
        durability: Some(LowQualityDurability {
            current: 0,
            maximum: 3,
        }),
        ..Default::default()
    };
    let cases = [
        ("cap ", CAP_FIELDS),
        ("ktr ", leaf),
        (
            "jav ",
            LowQualityPhysicalFields {
                durability: Some(LowQualityDurability {
                    current: 1,
                    maximum: 1,
                }),
                quantity: Some(51),
                ..Default::default()
            },
        ),
        ("sbw ", LowQualityPhysicalFields::default()),
    ];
    for (subtype, (code, fields)) in cases.into_iter().enumerate() {
        let subtype = subtype as u8;
        let mut items = read(SOURCE, &tree).items;
        let mut authored = base(code, 17, 0, 0, 0)
            .generated_low_quality(subtype, fields)
            .unwrap()
            .build();
        assert_fields(&authored, subtype, fields);
        let expected = authored.to_bits_d2r_v3(&tree).unwrap();
        items[CAP_INDEX] = authored;
        let output = rebuild_item_section(SOURCE, &items, &tree, false).unwrap();
        let parsed = read(&output, &tree);
        authored = parsed.items[CAP_INDEX].clone();
        assert_eq!(authored.code.trim(), code.trim());
        assert_fields(&authored, subtype, fields);
        assert_eq!(bits(&output, &authored), expected);
        assert_eq!(
            rebuild_item_section(&output, &parsed.items, &tree, false).unwrap(),
            output
        );
    }
}

#[settled_contract_test]
fn low_creation_rejects_fields_with_inconsistent_owners() {
    let blank_cap = || base("cap ", 17, 1, 1, 1);
    assert_eq!(
        blank_cap()
            .generated_low_quality(4, CAP_FIELDS)
            .unwrap_err()
            .code,
        "unknown_low_quality_subtype"
    );
    for fields in [
        LowQualityPhysicalFields {
            defense: None,
            ..CAP_FIELDS
        },
        LowQualityPhysicalFields {
            defense: Some(u32::MAX),
            ..CAP_FIELDS
        },
    ] {
        assert_eq!(
            blank_cap()
                .generated_low_quality(1, fields)
                .unwrap_err()
                .code,
            "invalid_low_quality_defense"
        );
    }
    for durability in [
        None,
        Some(LowQualityDurability {
            current: 4,
            maximum: 3,
        }),
        Some(LowQualityDurability {
            current: 1,
            maximum: 13,
        }),
    ] {
        let fields = LowQualityPhysicalFields {
            durability,
            ..CAP_FIELDS
        };
        assert_eq!(
            blank_cap()
                .generated_low_quality(1, fields)
                .unwrap_err()
                .code,
            "invalid_low_quality_durability"
        );
    }
    let fields = LowQualityPhysicalFields {
        quantity: Some(1),
        ..CAP_FIELDS
    };
    assert_eq!(
        blank_cap()
            .generated_low_quality(1, fields)
            .unwrap_err()
            .code,
        "unexpected_low_quality_quantity"
    );
    let fields = LowQualityPhysicalFields {
        durability: Some(LowQualityDurability {
            current: 1,
            maximum: 1,
        }),
        quantity: Some(u32::MAX),
        ..Default::default()
    };
    assert_eq!(
        base("jav ", 17, 0, 0, 0)
            .generated_low_quality(1, fields)
            .unwrap_err()
            .code,
        "invalid_low_quality_quantity"
    );
    assert_eq!(
        blank_cap()
            .quality(ItemQuality::Magic)
            .generated_low_quality(1, CAP_FIELDS)
            .unwrap_err()
            .code,
        "unsupported_low_quality_base_context"
    );
}
