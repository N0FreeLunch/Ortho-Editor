use d2r_core::domain::item::builder::{AffixChoice, AffixRoll};
use d2r_core::domain::item::entity::D2rV3AuxiliaryData;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{Item, ItemBuilder, ItemHeader, ItemQuality};
use d2r_core::item::HuffmanTree;
use d2r_core::projection::{EditorSession, UiIntent};
use d2r_core::save::rebuild_item_section;
use d2r_macros::{invariant_test, settled_contract_test};

const RARE_SAVE: &[u8] = include_bytes!(
    "fixtures/savegames/gameplay/normal/act3/TESTASSASSIN_Act3_LightningMercLvl25.d2s"
);
const KATAR_SAVE: &[u8] = include_bytes!(
    "fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_BloodRavenKilled_PreKashya.d2s"
);

fn base(code: &str, flags: u32, id: u32, level: u8, stored_in: u8) -> ItemBuilder {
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
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(stored_in),
            ..Default::default()
        })
}

fn exact(id: u16, value: i32) -> Option<AffixChoice> {
    Some(AffixChoice::new(id, AffixRoll::Values(vec![(1, value)])))
}

fn items(bytes: &[u8], tree: &HuffmanTree) -> Vec<Item> {
    let stream = PlayerItemStream::read(bytes, tree).unwrap();
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    stream.items
}

fn damage(item: &Item) -> Vec<(u32, i32)> {
    item.properties
        .iter()
        .filter(|p| [22, 24, 160].contains(&p.stat_id))
        .map(|p| (p.stat_id, p.value))
        .collect()
}

fn bit(bytes: &[u8], offset: u64) -> bool {
    bytes[offset as usize / 8] & (1 << (offset % 8)) != 0
}

fn native_inverse(
    source: &[u8],
    index: usize,
    authored: Item,
    width: u64,
    tree: &HuffmanTree,
) -> Vec<u8> {
    let mut inventory = items(source, tree);
    let before = inventory.remove(index);
    assert_eq!(before.range.end - before.range.start, width);
    assert!(authored.bits.is_empty() && authored.segments.is_empty());
    assert_eq!(
        authored.to_bits_d2r_v3(tree).unwrap(),
        (before.range.start..before.range.end)
            .map(|i| bit(source, i))
            .collect::<Vec<_>>()
    );
    let without = rebuild_item_section(source, &inventory, tree, false).unwrap();
    assert_eq!(items(&without, tree).len(), inventory.len());
    inventory.insert(index, authored);
    let restored = rebuild_item_section(&without, &inventory, tree, false).unwrap();
    assert_eq!(restored, source);
    restored
}

fn proof(name: &str, bytes: &[u8]) {
    if let Some(dir) = std::env::var_os("ORTHO_FLAT_DAMAGE_PROOF_DIR") {
        use std::io::Write;
        let path = std::path::PathBuf::from(dir).join(name);
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .unwrap()
            .write_all(bytes)
            .unwrap();
    }
}

fn authored_rare_ring(max_damage: Option<AffixChoice>) -> Item {
    base("rin", 0x0080_0010, 2_629_050_131, 28, 5)
        .placement(0, 0, 9, 8, 4)
        .graphics(Some(4))
        .generated_rare_affixes(
            [166, 122],
            [
                exact(239, 25),
                exact(745, 3),
                exact(214, 14),
                max_damage,
                exact(389, 10),
                exact(781, 3),
            ],
        )
        .unwrap()
        .build()
}

#[invariant_test]
fn full_rare_ring_combines_all_affixes_and_matches_native_save() {
    let tree = HuffmanTree::new();
    let authored = authored_rare_ring(exact(195, 1));
    assert_eq!(damage(&authored), [(22, 1), (24, 1), (160, 1)]);
    let restored = native_inverse(RARE_SAVE, 38, authored, 384, &tree);
    proof("rare-ring-full.d2s", &restored);
}

fn forge_slot(
    item_index: i32,
    slot_index: i32,
    affix_id: Option<i32>,
    apply_effects: bool,
) -> UiIntent {
    UiIntent::SetItemAffixSlot {
        item_index,
        slot_index,
        affix_id,
        apply_effects,
    }
}

fn forge_edit(bytes: &[u8], intent: UiIntent) -> Vec<u8> {
    let mut session = EditorSession::from_bytes(bytes, "forge-maximum-damage.d2s").unwrap();
    let result = session.apply_intent(intent);
    assert!(result.ok, "{:?}", result.rejection);
    session.to_save_bytes().unwrap()
}

#[invariant_test]
fn forge_fills_host_damage_channels_and_reverses_each_manufactured_control() {
    let tree = HuffmanTree::new();
    for (code, expected) in [
        ("hax", &[(22, 1)][..]),
        ("gix", &[(24, 1)][..]),
        ("rin", &[(22, 1), (24, 1), (160, 1)][..]),
    ] {
        let author = |suffix| {
            let host = base(code, 0x0080_0010, 312_123, 50, 1).placement(0, 0, 0, 0, 0);
            let host = if code == "rin" {
                host
            } else {
                host.generated_base_physical(None, None).unwrap()
            };
            let item = host
                .generated_magic_affixes(exact(26, 20), suffix)
                .unwrap()
                .build();
            rebuild_item_section(RARE_SAVE, &[item], &tree, false).unwrap()
        };
        let initial = author(None);
        let manufactured = author(exact(195, 1));
        let staged = forge_edit(&initial, forge_slot(0, 1, Some(195), false));
        let session = EditorSession::from_bytes(&staged, "forge-maximum-damage.d2s").unwrap();
        assert!(session.project().items[0].affix_slots[1].missing_options);
        let edited = forge_edit(&staged, forge_slot(0, 1, Some(195), true));
        assert_eq!(damage(&items(&edited, &tree)[0]), expected, "{code}");
        assert!(edited == manufactured);
        let session = EditorSession::from_bytes(&edited, "forge-maximum-damage.d2s").unwrap();
        assert!(!session.project().items[0].affix_slots[1].missing_options);
        assert!(forge_edit(&edited, forge_slot(0, 1, Some(195), true)) == edited);
        assert!(
            forge_edit(&edited, forge_slot(0, 1, None, true)) == initial,
            "{code}"
        );
    }
}

#[invariant_test]
fn forge_clear_and_reattach_matches_the_full_native_rare_ring_save() {
    let tree = HuffmanTree::new();
    let mut carrier = items(RARE_SAVE, &tree);
    carrier[38] = authored_rare_ring(None);
    let baseline = rebuild_item_section(RARE_SAVE, &carrier, &tree, false).unwrap();
    assert!(forge_edit(RARE_SAVE, forge_slot(38, 3, None, true)) == baseline);
    assert!(forge_edit(&baseline, forge_slot(38, 3, Some(195), true)) == RARE_SAVE);
}

#[invariant_test]
fn forge_retains_a_second_flat_damage_contribution_when_editing_its_peer() {
    let tree = HuffmanTree::new();
    let make = |second: Option<AffixChoice>| {
        let item = base("gix", 0x0080_0010, 312_123, 50, 1)
            .placement(0, 0, 0, 0, 0)
            .generated_base_physical(None, None)
            .unwrap()
            .generated_rare_affixes([166, 122], [None, exact(36, 2), None, second, None, None])
            .unwrap()
            .build();
        rebuild_item_section(RARE_SAVE, &[item], &tree, false).unwrap()
    };
    let before = make(None);
    let expected = make(exact(195, 1));
    let edited = forge_edit(&before, forge_slot(0, 3, Some(195), true));
    assert_eq!(damage(&items(&edited, &tree)[0]), [(24, 3)]);
    assert!(edited == expected);
    assert!(forge_edit(&edited, forge_slot(0, 3, None, true)) == before);
}

#[invariant_test]
fn forge_rejects_removing_a_flat_damage_group_with_divergent_values() {
    let tree = HuffmanTree::new();
    let authored = authored_rare_ring(exact(195, 1));
    let mut properties = authored.properties.clone();
    let edited_field = properties
        .iter_mut()
        .find(|property| property.stat_id == 22)
        .unwrap();
    edited_field.value += 1;
    edited_field.raw_value += 1;
    let divergent = ItemBuilder::with_item(authored)
        .properties(properties)
        .build();
    let mut carrier = items(RARE_SAVE, &tree);
    carrier[38] = divergent;
    let bytes = rebuild_item_section(RARE_SAVE, &carrier, &tree, false).unwrap();
    assert_eq!(
        damage(&items(&bytes, &tree)[38]),
        [(22, 2), (24, 1), (160, 1)]
    );
    let mut session = EditorSession::from_bytes(&bytes, "divergent-damage.d2s").unwrap();
    let result = session.apply_intent(forge_slot(38, 3, None, true));
    assert!(!result.ok);
    assert_eq!(
        result.rejection.unwrap().raw_code,
        "affix_flat_damage_unresolved"
    );
    assert!(session.to_save_bytes().unwrap() == bytes);
}

#[invariant_test]
fn natural_katar_keeps_one_damage_channel_and_reverses_suffix_edit() {
    let tree = HuffmanTree::new();
    let index = 32;
    let authored = base("ktr", 0x0080_2010, 2_334_329_335, 11, 0)
        .placement(1, 5, 5, 0, 0)
        .generated_base_physical(None, Some(45))
        .unwrap()
        .generated_magic_affixes(None, exact(195, 1))
        .unwrap()
        .build();
    assert_eq!(damage(&authored), [(22, 1)]);
    let restored = native_inverse(KATAR_SAVE, index, authored, 192, &tree);
    let mut inventory = items(&restored, &tree);
    let original_region = inventory[index].range;
    let edit = |item, affix, value| {
        ItemBuilder::with_item(item)
            .generated_magic_affixes(None, exact(affix, value))
            .unwrap()
            .build()
    };
    inventory[index] = edit(inventory[index].clone(), 196, 2);
    let changed = rebuild_item_section(&restored, &inventory, &tree, false).unwrap();
    let relative_bits: Vec<_> = (0..(restored.len() * 8) as u64)
        .filter(|&i| !(96..128).contains(&i) && bit(&restored, i) != bit(&changed, i))
        .collect();
    assert_eq!(changed.len(), restored.len());
    assert_eq!(relative_bits.len(), 5);
    assert!(
        relative_bits
            .iter()
            .all(|i| (original_region.start..original_region.end).contains(i))
    );
    let mut inventory = items(&changed, &tree);
    assert_eq!(inventory[index].magic_suffix, Some(196));
    assert_eq!(damage(&inventory[index]), [(22, 2)]);
    inventory[index] = edit(inventory[index].clone(), 195, 1);
    assert_eq!(
        rebuild_item_section(&changed, &inventory, &tree, false).unwrap(),
        KATAR_SAVE
    );
    proof("katar-of-quality.d2s", &changed);
}

#[settled_contract_test]
fn flat_damage_selects_distinct_host_channel_profiles() {
    let tree = HuffmanTree::new();
    let empty = rebuild_item_section(RARE_SAVE, &[], &tree, false).unwrap();
    for (code, expected) in [
        ("hax", &[(22, 1)][..]),
        ("gix", &[(24, 1)][..]),
        ("2hs", &[(22, 1), (24, 1)][..]),
        ("tkf", &[(22, 1), (160, 1)][..]),
        ("rin", &[(22, 1), (24, 1), (160, 1)][..]),
    ] {
        let host = base(code, 0x0080_0010, 312_123, 50, 1).placement(0, 0, 0, 0, 0);
        let host = if code == "rin" {
            host
        } else {
            host.generated_base_physical(None, None)
                .expect("durable weapon")
        };
        let built = host
            .generated_magic_affixes(None, exact(195, 1))
            .unwrap()
            .build();
        let saved = rebuild_item_section(&empty, &[built], &tree, false).unwrap();
        assert_eq!(damage(&items(&saved, &tree)[0]), expected, "{code}");
        assert_eq!(
            rebuild_item_section(&saved, &[], &tree, false).unwrap(),
            empty
        );
    }
    let wrong_host =
        base("rin", 0x0080_0010, 10, 50, 1).generated_magic_affixes(None, exact(196, 2));
    assert_eq!(wrong_host.err().unwrap().code, "ineligible_item_type");
    let wrong_value =
        base("hax", 0x0080_0010, 10, 50, 1).generated_magic_affixes(None, exact(195, 2));
    assert_eq!(wrong_value.err().unwrap().code, "roll_out_of_range");
}
