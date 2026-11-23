use d2r_core::domain::item::builder::{AffixRoll, BaseDefenseRoll, SuperiorPhysicalRoll};
use d2r_core::domain::item::entity::D2rV3AuxiliaryData;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{Item, ItemBuilder, ItemHeader, ItemQuality};
use d2r_core::item::HuffmanTree;
use d2r_core::save::{Save, rebuild_item_section, recalculate_checksum};
use d2r_macros::{invariant_test, settled_contract_test};

const DEN: &[u8] = include_bytes!(
    "fixtures/savegames/gameplay/normal/act1/TESTDRUID_Quest1_DenOfEvil_Done_PreAkara.d2s"
);
const BLOOD_RAVEN: &[u8] = include_bytes!(
    "fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_BloodRavenKilled_PreKashya.d2s"
);
const AMAZON_ARMOR: &[u8] =
    include_bytes!("fixtures/savegames/beta/amazon_v105_slice2_equipment.d2s");

fn base(code: &str, id: u32, mode: u8, slot: u8, x: u8) -> ItemBuilder {
    ItemBuilder::new()
        .header(ItemHeader {
            flags: 8_388_624,
            is_identified: true,
            ..Default::default()
        })
        .code(code)
        .version(101)
        .identity(id, 1)
        .placement(mode, slot, x, 0, 0)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(u8::from(mode == 0)),
            ..Default::default()
        })
}

fn profile(item: &Item) -> Vec<(u32, i32)> {
    item.properties
        .iter()
        .map(|p| {
            assert_eq!(p.param, 0);
            (p.stat_id, p.value)
        })
        .collect()
}

fn bits(bytes: &[u8], item: &Item) -> Vec<bool> {
    (item.range.start..item.range.end)
        .map(|bit| bytes[bit as usize / 8] & (1 << (bit % 8)) != 0)
        .collect()
}

fn javelin(quantity: u32) -> Item {
    base("jav ", 2_623_493_839, 0, 0, 3)
        .generated_superior(
            3,
            &AffixRoll::Minimum,
            SuperiorPhysicalRoll {
                current_durability: Some(1),
                quantity: Some(quantity),
                ..Default::default()
            },
        )
        .unwrap()
        .build()
}

#[invariant_test]
fn generated_superior_javelin_restores_its_natural_stack() {
    let tree = HuffmanTree::new();
    let original = PlayerItemStream::read(DEN, &tree).unwrap();
    assert_eq!(original.dialect, ItemStreamDialect::D2rV3);
    let target = &original.items[9];
    assert_eq!(target.code.trim(), "jav");
    assert_eq!((target.range.start, target.range.end), (8512, 8728));
    let authored = javelin(51);
    assert!(
        authored.bits.is_empty() && authored.segments.is_empty() && authored.gap_bits.is_empty()
    );
    assert_eq!((authored.range.start, authored.range.end), (0, 0));
    assert_eq!(
        (
            authored.quantity,
            authored.current_durability,
            authored.max_durability
        ),
        (Some(51), Some(1), Some(2))
    );
    assert_eq!(profile(&authored), [(19, 1), (22, 1), (160, 1), (511, 0)]);
    let source_bits = bits(DEN, target);
    assert_eq!(authored.to_bits_d2r_v3(&tree).unwrap(), source_bits);
    let changed = javelin(50).to_bits_d2r_v3(&tree).unwrap();
    assert_eq!(changed.len(), source_bits.len());
    assert_eq!(
        changed
            .iter()
            .zip(&source_bits)
            .filter(|(a, b)| a != b)
            .count(),
        1
    );

    let mut items = original.items;
    items.remove(9);
    let vacant = rebuild_item_section(DEN, &items, &tree, false).unwrap();
    let mut parsed = PlayerItemStream::read(&vacant, &tree).unwrap();
    assert_eq!(parsed.dialect, ItemStreamDialect::D2rV3);
    assert_eq!(parsed.items.len(), items.len());
    for (old, new) in items.iter().zip(&parsed.items) {
        assert_eq!(bits(DEN, old), bits(&vacant, new));
    }
    parsed.items.insert(9, authored);
    let output = rebuild_item_section(&vacant, &parsed.items, &tree, false).unwrap();
    assert_eq!(output, DEN);
    let mut parsed = PlayerItemStream::read(&output, &tree).unwrap();
    assert_eq!(parsed.dialect, ItemStreamDialect::D2rV3);
    let item = parsed.items.remove(9);
    assert_eq!(
        (item.quantity, item.current_durability, item.max_durability),
        (Some(51), Some(1), Some(2))
    );
    assert_eq!(profile(&item), [(19, 1), (22, 1), (160, 1), (511, 0)]);
    assert_eq!(bits(&output, &item), source_bits);
    assert_eq!(
        rebuild_item_section(&output, &parsed.items, &tree, false).unwrap(),
        vacant
    );
    assert_eq!(
        Save::from_bytes(&output).unwrap().header.checksum,
        recalculate_checksum(&output).unwrap()
    );
    emit("manufactured-superior-javelin.d2s", &output);
}

fn emit(name: &str, bytes: &[u8]) {
    if let Some(directory) = std::env::var_os("ORTHO_SUPERIOR_PROOF_DIR") {
        use std::io::Write;
        let path = std::path::PathBuf::from(directory).join(name);
        std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)
            .unwrap()
            .write_all(bytes)
            .unwrap();
    }
}

#[invariant_test]
fn generated_superior_boots_match_natural_enhanced_defense_and_durability() {
    let huffman = HuffmanTree::new();
    let source = PlayerItemStream::read(AMAZON_ARMOR, &huffman).unwrap();
    assert_eq!(source.dialect, ItemStreamDialect::D2rV3);
    let mut remaining = source.items;
    let reference = remaining.remove(7);
    assert_eq!(reference.code.trim(), "lbt");
    assert_eq!((reference.range.start, reference.range.end), (8240, 8440));
    let authored = base("lbt ", 1_707_591_038, 1, 9, 9)
        .identity(1_707_591_038, 6)
        .generated_superior(
            7,
            &AffixRoll::Values(vec![(1, 15), (2, 14)]),
            Default::default(),
        )
        .unwrap()
        .build();
    assert!(
        authored.bits.is_empty() && authored.segments.is_empty() && authored.gap_bits.is_empty()
    );
    assert_eq!((authored.range.start, authored.range.end), (0, 0));
    assert_eq!(profile(&authored), [(16, 15), (75, 14), (511, 0)]);
    assert_eq!(
        authored.to_bits_d2r_v3(&huffman).unwrap(),
        bits(AMAZON_ARMOR, &reference)
    );
    let removed = rebuild_item_section(AMAZON_ARMOR, &remaining, &huffman, false).unwrap();
    let mut remaining_parsed = PlayerItemStream::read(&removed, &huffman).unwrap();
    assert_eq!(remaining_parsed.dialect, ItemStreamDialect::D2rV3);
    assert_eq!(remaining_parsed.items.len(), remaining.len());
    for (old, new) in remaining.iter().zip(&remaining_parsed.items) {
        assert_eq!(bits(AMAZON_ARMOR, old), bits(&removed, new));
    }
    remaining_parsed.items.insert(7, authored);
    let generated =
        rebuild_item_section(&removed, &remaining_parsed.items, &huffman, false).unwrap();
    assert_eq!(generated, AMAZON_ARMOR);
    let mut parsed = PlayerItemStream::read(&generated, &huffman).unwrap();
    assert_eq!(parsed.dialect, ItemStreamDialect::D2rV3);
    let item = parsed.items.remove(7);
    assert_eq!(
        (item.defense, item.current_durability, item.max_durability),
        (Some(4), Some(13), Some(12))
    );
    assert_eq!(profile(&item), [(16, 15), (75, 14), (511, 0)]);
    assert_eq!(
        rebuild_item_section(&generated, &parsed.items, &huffman, false).unwrap(),
        removed
    );
    emit("manufactured-superior-boots.d2s", &generated);
}

#[settled_contract_test]
fn source_subtypes_apply_rolls_and_type_specific_channels() {
    let cases = [
        ("ktr", 0, &[(19, 3)][..]),
        ("ktr", 1, &[(17, 15), (18, 15)]),
        ("cap", 2, &[(16, 15)]),
        ("jav", 3, &[(19, 3), (22, 1), (160, 1)]),
        ("cap", 4, &[(75, 15)]),
        ("ktr", 5, &[(19, 3), (75, 15)]),
        ("ktr", 6, &[(17, 15), (18, 15), (75, 15)]),
        ("cap", 7, &[(16, 15), (75, 15)]),
    ];
    for (code, subtype, expected) in cases {
        let item = base(code, 100, 0, 0, 0)
            .generated_superior(subtype, &AffixRoll::Maximum, Default::default())
            .unwrap()
            .build();
        assert_eq!(item.quality, Some(ItemQuality::High));
        assert_eq!(item.low_high_graphic_bits, Some(subtype));
        assert_eq!(profile(&item), [expected, &[(511, 0)]].concat());
    }
}

#[settled_contract_test]
fn superior_percent_damage_and_enhanced_defense_roundtrip_through_save_api() {
    let tree = HuffmanTree::new();
    let before = PlayerItemStream::read(BLOOD_RAVEN, &tree).unwrap();
    let mut items = before.items;
    let claw = |value| {
        base("ktr ", 1_221_023_928, 1, 4, 4)
            .generated_superior(
                6,
                &AffixRoll::Values(vec![(1, value), (2, 10)]),
                Default::default(),
            )
            .unwrap()
            .build()
    };
    let below = claw(14);
    assert_eq!(profile(&below), [(22, 1), (75, 10), (511, 0)]);
    let above = claw(15);
    items[31] = above;
    let armor = base("cap ", 1_000_000_017, 1, 1, 1)
        .generated_superior(7, &AffixRoll::Maximum, Default::default())
        .unwrap()
        .build();
    items[10] = armor;
    let edited = rebuild_item_section(BLOOD_RAVEN, &items, &tree, false).unwrap();
    let decoded = PlayerItemStream::read(&edited, &tree).unwrap();
    assert_eq!(decoded.dialect, ItemStreamDialect::D2rV3);
    assert_eq!(
        profile(&decoded.items[31]),
        [(17, 15), (18, 15), (75, 10), (511, 0)]
    );
    assert_eq!(
        (
            decoded.items[31].current_durability,
            decoded.items[31].max_durability
        ),
        (Some(52), Some(48))
    );
    assert_eq!(profile(&decoded.items[10]), [(16, 15), (75, 15), (511, 0)]);
    assert_eq!(
        (
            decoded.items[10].defense,
            decoded.items[10].current_durability,
            decoded.items[10].max_durability
        ),
        (Some(6), Some(13), Some(12))
    );
}

#[settled_contract_test]
fn superior_rejects_incompatible_owned_fields_and_unencodable_choices() {
    let check = |host: ItemBuilder, id, roll: &AffixRoll, physical| {
        host.generated_superior(id, roll, physical)
            .unwrap_err()
            .code
    };
    let cap = base("cap", 0, 0, 0, 0);
    let claw = base("ktr", 0, 0, 0, 0);
    assert_eq!(
        check(cap.clone(), 8, &AffixRoll::Maximum, Default::default()),
        "unknown_superior_subtype"
    );
    assert_eq!(
        check(cap.clone(), 6, &AffixRoll::Maximum, Default::default()),
        "ineligible_superior_subtype"
    );
    assert_eq!(
        check(
            cap,
            7,
            &AffixRoll::Maximum,
            SuperiorPhysicalRoll {
                defense: Some(BaseDefenseRoll::Exact(5)),
                ..Default::default()
            }
        ),
        "invalid_superior_defense"
    );
    assert_eq!(
        check(
            claw.clone(),
            6,
            &AffixRoll::Values(vec![(1, 5), (1, 11)]),
            Default::default()
        ),
        "invalid_roll_slots"
    );
    assert_eq!(
        check(
            claw.clone(),
            6,
            &AffixRoll::Values(vec![(1, 16), (2, 11)]),
            Default::default()
        ),
        "roll_out_of_range"
    );
    assert_eq!(
        check(
            claw.clone(),
            6,
            &AffixRoll::Minimum,
            SuperiorPhysicalRoll {
                current_durability: Some(53),
                ..Default::default()
            }
        ),
        "invalid_superior_durability"
    );
    assert_eq!(
        check(
            claw.clone(),
            6,
            &AffixRoll::Minimum,
            SuperiorPhysicalRoll {
                quantity: Some(1),
                ..Default::default()
            }
        ),
        "unexpected_superior_quantity"
    );
    assert_eq!(
        check(
            claw.quality(ItemQuality::Normal)
                .generated_base_physical(None, None)
                .unwrap(),
            6,
            &AffixRoll::Minimum,
            Default::default()
        ),
        "unsupported_superior_base_context"
    );
    assert_eq!(
        check(
            base("jav", 0, 0, 0, 0),
            3,
            &AffixRoll::Minimum,
            SuperiorPhysicalRoll {
                quantity: Some(91),
                ..Default::default()
            }
        ),
        "invalid_superior_quantity"
    );
}
