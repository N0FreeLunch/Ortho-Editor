use d2r_core::data::generated::layout_policy::D2rV3ItemHeaderFlags;
use d2r_core::domain::item::builder::{AffixChoice, AffixRoll, BaseDefenseRoll};
use d2r_core::domain::item::entity::D2rV3AuxiliaryData;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{Item, ItemBuilder, ItemHeader, ItemQuality};
use d2r_core::item::HuffmanTree;
use d2r_core::save::{Save, rebuild_item_section, recalculate_checksum};
use d2r_macros::{invariant_test, settled_contract_test};

const NIGHTMARE: &[u8] =
    include_bytes!("fixtures/savegames/gameplay/normal/act5/TESTDRUID_Start_NightmareEntered.d2s");
const NIHLATHAK: &[u8] =
    include_bytes!("fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest4_NihlathakKilled.d2s");
const PIKE_INDEX: usize = 18;

fn base(code: &str, seed: u32, level: u8) -> ItemBuilder {
    ItemBuilder::new()
        .header(ItemHeader {
            flags: 8_388_624,
            is_identified: true,
            ..Default::default()
        })
        .code(code)
        .version(101)
        .placement(0, 0, 2, 0, 4)
        .quality(ItemQuality::Normal)
        .identity(seed, level)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(5),
            ..Default::default()
        })
}

fn pike(wear: Option<u16>) -> ItemBuilder {
    base("pik ", 2_783_509_027, 40)
        .generated_ethereal_base_physical(None, wear, None)
        .unwrap()
}

fn read(bytes: &[u8], tree: &HuffmanTree) -> PlayerItemStream {
    let stream = PlayerItemStream::read(bytes, tree).unwrap();
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    stream
}

fn bits(bytes: &[u8], item: &Item) -> Vec<bool> {
    (item.range.start..item.range.end)
        .map(|bit| bytes[bit as usize / 8] & (1 << (bit % 8)) != 0)
        .collect()
}

fn assert_physical(item: &Item, current: u32, maximum: u32) {
    assert!(item.header.is_ethereal && item.is_ethereal);
    assert_ne!(item.header.flags & D2rV3ItemHeaderFlags::ETHEREAL, 0);
    assert_eq!(item.current_durability, Some(current));
    assert_eq!(item.body.current_durability, Some(current));
    assert_eq!(item.max_durability, Some(maximum));
    assert_eq!(item.body.max_durability, Some(maximum));
}

#[invariant_test]
fn generated_ethereal_pike_restores_natural_item_and_save() {
    let tree = HuffmanTree::new();
    let mut original = read(NIGHTMARE, &tree).items;
    let reference = original.remove(PIKE_INDEX);
    assert_eq!((reference.range.start, reference.range.end), (11688, 11840));
    assert_eq!(reference.code.trim(), "pik");
    assert_eq!(reference.header.id, Some(2_783_509_027));
    assert_physical(&reference, 13, 13);

    let authored = pike(None).build();
    assert_physical(&authored, 13, 13);
    assert_eq!(authored.defense, None);
    assert_eq!(authored.properties.len(), 1);
    assert_eq!(authored.properties[0].stat_id, 511);
    assert!(authored.properties_complete);
    assert!(
        authored.bits.is_empty() && authored.segments.is_empty() && authored.gap_bits.is_empty()
    );
    assert_eq!((authored.range.start, authored.range.end), (0, 0));
    let expected = bits(NIGHTMARE, &reference);
    assert_eq!(authored.to_bits_d2r_v3(&tree).unwrap(), expected);
    let worn = pike(Some(12)).build().to_bits_d2r_v3(&tree).unwrap();
    assert_eq!(worn.len(), expected.len());
    assert_eq!(
        worn.iter().zip(&expected).filter(|(a, b)| a != b).count(),
        1
    );

    let removed = rebuild_item_section(NIGHTMARE, &original, &tree, false).unwrap();
    let mut remaining = read(&removed, &tree).items;
    assert_eq!(remaining.len(), 50);
    for (before, after) in original.iter().zip(&remaining) {
        assert_eq!(bits(NIGHTMARE, before), bits(&removed, after));
    }
    remaining.insert(PIKE_INDEX, authored);
    let output = rebuild_item_section(&removed, &remaining, &tree, false).unwrap();
    assert_eq!(output, NIGHTMARE);
    let mut reloaded = read(&output, &tree).items;
    assert_physical(&reloaded.remove(PIKE_INDEX), 13, 13);
    assert_eq!(
        rebuild_item_section(&output, &reloaded, &tree, false).unwrap(),
        removed
    );
    assert_eq!(
        Save::from_bytes(&output).unwrap().header.checksum,
        recalculate_checksum(&output).unwrap()
    );

    if let Some(directory) = std::env::var_os("ORTHO_ETHEREAL_PROOF_DIR") {
        use std::io::Write;
        let path = std::path::PathBuf::from(directory).join("manufactured-ethereal-pike.d2s");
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
fn ethereal_creation_composes_identified_affixes_and_typed_quantity() {
    let tree = HuffmanTree::new();
    let original = read(NIGHTMARE, &tree);
    let wand = base("bwn ", 1337, 34)
        .generated_ethereal_base_physical(None, None, None)
        .unwrap()
        .generated_magic_affixes(None, Some(AffixChoice::new(403, AffixRoll::Minimum)))
        .unwrap()
        .build();
    let stack = base("jav ", 1338, 34)
        .generated_ethereal_base_physical(None, Some(1), Some(51))
        .unwrap()
        .build();
    for (item, wear, max, suffix, quantity) in
        [(wand, 8, 8, Some(403), None), (stack, 1, 2, None, Some(51))]
    {
        let mut items = original.items.clone();
        let expected = item.to_bits_d2r_v3(&tree).unwrap();
        items[PIKE_INDEX] = item;
        let output = rebuild_item_section(NIGHTMARE, &items, &tree, false).unwrap();
        let stream = read(&output, &tree);
        let reloaded = &stream.items[PIKE_INDEX];
        assert!(reloaded.header.is_identified);
        assert_physical(reloaded, wear, max);
        assert_eq!(reloaded.magic_suffix, suffix);
        if suffix.is_some() {
            let properties: Vec<_> = reloaded
                .properties
                .iter()
                .map(|p| (p.stat_id, p.param, p.value))
                .collect();
            assert_eq!(properties, [(252, 0, 5), (511, 0, 0)]);
        }
        assert_eq!(reloaded.quantity, quantity);
        assert_eq!(reloaded.body.quantity, quantity);
        let auxiliary = reloaded.body.d2r_v3_auxiliary.as_ref().unwrap();
        assert_eq!(auxiliary.has_quantity, quantity.is_some());
        assert!(auxiliary.concealed_stats.is_none());
        assert_eq!(bits(&output, reloaded), expected);
        assert_eq!(
            rebuild_item_section(&output, &stream.items, &tree, false).unwrap(),
            output
        );
    }
}

#[settled_contract_test]
fn ethereal_creation_validates_wear_defense_and_eligible_bases() {
    let cap = base("cap ", 17, 1)
        .generated_ethereal_base_physical(Some(BaseDefenseRoll::Minimum), None, None)
        .unwrap()
        .build();
    assert_eq!(cap.defense, Some(4));
    assert_eq!(cap.body.defense, Some(4));
    assert_physical(&cap, 7, 7);
    assert_eq!(
        base("cap ", 17, 1)
            .generated_ethereal_base_physical(Some(BaseDefenseRoll::Exact(6)), None, None)
            .unwrap_err(),
        "Defense roll is outside the base range"
    );
    assert!(
        base("pik ", 17, 1)
            .generated_ethereal_base_physical(None, Some(14), None)
            .is_err()
    );
    assert!(
        base("pik ", 17, 1)
            .generated_ethereal_base_physical(None, None, Some(1))
            .is_err()
    );
    assert!(
        base("jav ", 17, 1)
            .generated_ethereal_base_physical(None, None, Some(u32::MAX))
            .is_err()
    );
    for invalid in ["sbw ", "7cr ", "hdm ", "rin "] {
        assert!(
            base(invalid, 17, 1)
                .generated_ethereal_base_physical(None, None, None)
                .is_err(),
            "{invalid}"
        );
    }
    assert!(
        base("cap ", 17, 1)
            .quality(ItemQuality::High)
            .generated_ethereal_base_physical(None, None, None)
            .is_err()
    );
    assert!(
        pike(None)
            .generated_ethereal_base_physical(None, None, None)
            .is_err()
    );
}

#[invariant_test]
fn natural_unidentified_wand_keeps_its_public_list_empty() {
    let tree = HuffmanTree::new();
    let original = read(NIHLATHAK, &tree);
    let wand = &original.items[39];
    assert_eq!((wand.range.start, wand.range.end), (14144, 14376));
    assert_eq!(wand.code.trim(), "bwn");
    assert!(!wand.header.is_identified);
    assert!(wand.properties.is_empty());
    assert_physical(wand, 8, 8);
    assert!(
        wand.body
            .d2r_v3_auxiliary
            .as_ref()
            .unwrap()
            .concealed_stats
            .is_some()
    );
}
