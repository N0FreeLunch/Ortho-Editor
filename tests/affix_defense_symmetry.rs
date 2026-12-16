use d2r_core::domain::item::builder::{AffixChoice, AffixRoll, BaseDefenseRoll};
use d2r_core::domain::item::entity::D2rV3AuxiliaryData;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{
    HuffmanTree, Item, ItemBuilder, ItemEditorExt, ItemHeader, ItemQuality,
};
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy, manufacture_v3_item,
};
use d2r_core::save::{Save, rebuild_item_section, recalculate_checksum};
use d2r_macros::{invariant_test, settled_contract_test};

const BOOTS: &[u8] = include_bytes!(
    "fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_Rogue_Stats_Verify.d2s"
);
const MASK: &[u8] = include_bytes!("fixtures/savegames/gameplay/normal/act4/ProbeTester.d2s");

fn base(code: &str, id: u32, level: u8, location: u8, flags: u32) -> ItemBuilder {
    ItemBuilder::new()
        .header(ItemHeader {
            flags,
            is_identified: true,
            ..Default::default()
        })
        .code(format!("{code: <4}"))
        .version(101)
        .identity(id, level)
        .quality(ItemQuality::Normal)
        .placement(1, location, location, 0, 0)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(0),
            ..Default::default()
        })
}

fn exact(id: u16, value: i32) -> Option<AffixChoice> {
    Some(AffixChoice::new(id, AffixRoll::Values(vec![(1, value)])))
}

fn items(bytes: &[u8], tree: &HuffmanTree) -> Vec<Item> {
    let parsed = PlayerItemStream::read(bytes, tree).unwrap();
    assert_eq!(parsed.dialect, ItemStreamDialect::D2rV3);
    let header = Save::from_bytes(bytes).unwrap().header;
    assert_eq!(header.file_size as usize, bytes.len());
    assert_eq!(header.checksum, recalculate_checksum(bytes).unwrap());
    parsed.items
}

fn bits(bytes: &[u8], item: &Item) -> Vec<bool> {
    (item.range.start..item.range.end)
        .map(|pos| (bytes[(pos / 8) as usize] & (1 << (pos % 8))) != 0)
        .collect()
}

fn assert_defense(item: &Item, stored: u32, bonus: i32) {
    assert_eq!(item.defense, Some(stored));
    assert_eq!(item.body.defense, Some(stored));
    assert_eq!(
        item.properties
            .iter()
            .find(|p| p.stat_id == 16 && p.param == 0)
            .unwrap()
            .value,
        bonus
    );
}

fn manufacture_native(save: &[u8], index: usize, bounds: (u64, u64), created: Item) {
    let tree = HuffmanTree::new();
    let mut source = items(save, &tree);
    let target = source.remove(index);
    assert_eq!((target.range.start, target.range.end), bounds);
    assert!(created.bits.is_empty() && created.segments.is_empty());
    assert_eq!(created.to_bits_d2r_v3(&tree).unwrap(), bits(save, &target));
    let vacant = rebuild_item_section(save, &source, &tree, false).unwrap();
    let mut reloaded = items(&vacant, &tree);
    assert_eq!(reloaded.len(), source.len());
    for (old, new) in source.iter().zip(&reloaded) {
        assert_eq!(bits(save, old), bits(&vacant, new));
    }
    reloaded.insert(index, created);
    assert_eq!(
        rebuild_item_section(&vacant, &reloaded, &tree, false).unwrap(),
        save
    );
}

#[invariant_test]
fn native_magic_boots_derive_defense_and_roundtrip_all_item_bits() {
    let authored = base("mbl", 1_609_868_244, 13, 8, 0x0080_2010)
        .generated_base_physical(Some(BaseDefenseRoll::Minimum), Some(16))
        .unwrap()
        .generated_magic_affixes(exact(143, 14), None)
        .unwrap()
        .build();
    assert_defense(&authored, 6, 14);
    manufacture_native(BOOTS, 29, (11464, 11664), authored);
}

#[invariant_test]
fn ethereal_rare_mask_applies_ethereal_scaling_after_source_max_plus_one() {
    let authored = base("msk", 826_988_867, 26, 1, 0x0080_0010)
        .generated_ethereal_base_physical(Some(BaseDefenseRoll::Minimum), Some(11), None)
        .unwrap()
        .generated_rare_affixes(
            [193, 47],
            [
                exact(267, 2),
                exact(306, 7),
                exact(144, 29),
                exact(402, 3),
                exact(370, 20),
                exact(368, 25),
            ],
        )
        .unwrap()
        .build();
    assert!(authored.header.is_ethereal);
    assert_defense(&authored, 42, 29);
    manufacture_native(MASK, 21, (11240, 11584), authored);
}

#[settled_contract_test]
fn only_known_generated_base_state_is_derived_when_composing_selected_armor() {
    let plain = base("vbt", 1234, 85, 6, 0x0080_0010)
        .generated_base_physical(Some(BaseDefenseRoll::Minimum), Some(14))
        .unwrap();
    let ordinary = plain.clone().build().defense;
    assert_eq!(ordinary, Some(5));
    let bonus = || exact(143, 17);
    let enhanced = plain.generated_magic_affixes(bonus(), None).unwrap();
    assert_defense(&enhanced.clone().build(), 7, 17);
    let repeated = enhanced.generated_magic_affixes(bonus(), None).unwrap();
    assert_defense(&repeated.clone().build(), 7, 17);
    let without = repeated
        .generated_magic_affixes(None, exact(402, 3))
        .unwrap()
        .build();
    assert_eq!(without.defense, ordinary);
    assert!(without.properties.iter().all(|p| p.stat_id != 16));

    let tree = HuffmanTree::new();
    let mut imported = items(BOOTS, &tree).remove(29);
    imported.edit().set_defense(5).commit();
    let edited = ItemBuilder::with_item(imported)
        .generated_magic_affixes(exact(143, 14), None)
        .unwrap()
        .build();
    assert_defense(&edited, 5, 14);
}

#[settled_contract_test]
fn forge_manufacture_separates_defense_prefix_from_other_affixes() {
    let tree = HuffmanTree::new();
    let mut spec = ManufactureItemSpec {
        code: "mbl".into(),
        kind: ManufactureKind::ManufactureMagic {
            prefix_id: Some(143),
            suffix_id: None,
        },
        roll: ManufactureRollPolicy::RollMinimum,
        item_level: Some(85),
        quantity: None,
        ethereal: false,
        sockets: None,
        staffmods: Vec::new(),
        automagic_row_id: None,
        graphics: None,
    };
    let made = manufacture_v3_item(&spec, 11).unwrap();
    let save = rebuild_item_section(BOOTS, &[made], &tree, false).unwrap();
    assert_defense(&items(&save, &tree)[0], 6, 10);

    spec.kind = ManufactureKind::ManufactureMagic {
        prefix_id: Some(213),
        suffix_id: None,
    };
    let stamina = manufacture_v3_item(&spec, 12).unwrap();
    assert_eq!(stamina.defense, Some(5));
    assert!(
        stamina
            .properties
            .iter()
            .any(|p| p.stat_id == 11 && p.value > 0)
    );
    assert!(stamina.properties.iter().all(|p| p.stat_id != 16));
}
