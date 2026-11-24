use d2r_core::data::item_specs::get_base_item_spec;
use d2r_core::domain::item::builder::{AffixChoice, AffixRoll, BaseDefenseRoll};
use d2r_core::domain::item::entity::D2rV3AuxiliaryData;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{Item, ItemBuilder, ItemHeader, ItemQuality};
use d2r_core::item::HuffmanTree;
use d2r_core::save::rebuild_item_section;
use d2r_macros::{invariant_test, settled_contract_test};

const SCIMITAR: &[u8] = include_bytes!(
    "fixtures/savegames/gameplay/normal/act1/TESTDRUID_Quest2_BloodRaven_Done_PreKashya.d2s"
);
const RING: &[u8] =
    include_bytes!("fixtures/savegames/gameplay/normal/act1/TESTDRUID_PostWarriv_Act1.d2s");
const ARMOR: &[u8] =
    include_bytes!("fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_Rogue_BowOnly.d2s");

fn base(code: &str, identity: u32, level: u8, stored_in: u8) -> ItemBuilder {
    ItemBuilder::new()
        .header(ItemHeader {
            flags: 0x0080_0010,
            is_identified: true,
            ..Default::default()
        })
        .code(format!("{code: <4}"))
        .version(101)
        .identity(identity, level)
        .quality(ItemQuality::Normal)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(stored_in),
            ..Default::default()
        })
}

fn choice(id: u16, rolls: &[(u32, i32)]) -> Option<AffixChoice> {
    Some(AffixChoice::new(id, AffixRoll::Values(rolls.to_vec())))
}

fn one(id: u16, value: i32) -> Option<AffixChoice> {
    choice(id, &[(1, value)])
}

fn scimitar_affixes(speed: Option<AffixChoice>) -> [Option<AffixChoice>; 6] {
    [one(240, 49), speed, None, one(196, 2), None, None]
}

fn bits(bytes: &[u8], item: &Item) -> Vec<bool> {
    (item.range.start..item.range.end)
        .map(|i| bytes[i as usize / 8] & (1 << (i % 8)) != 0)
        .collect()
}

fn items(bytes: &[u8], tree: &HuffmanTree) -> Vec<Item> {
    let stream = PlayerItemStream::read(bytes, tree).unwrap();
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    stream.items
}

fn options(item: &Item) -> Vec<(u32, u32, i32)> {
    item.properties
        .iter()
        .filter(|p| p.stat_id != 511)
        .map(|p| (p.stat_id, p.param, p.value))
        .collect()
}

fn manufacture(
    source: &[u8],
    index: usize,
    authored: Item,
    bounds: (u64, u64),
    tree: &HuffmanTree,
) -> Vec<u8> {
    let mut inventory = items(source, tree);
    let witness = inventory.remove(index);
    assert_eq!((witness.range.start, witness.range.end), bounds);
    assert!(authored.bits.is_empty() && authored.segments.is_empty());
    assert_eq!(
        authored.to_bits_d2r_v3(tree).unwrap(),
        bits(source, &witness)
    );
    let vacant = rebuild_item_section(source, &inventory, tree, false).unwrap();
    assert_eq!(items(&vacant, tree).len(), inventory.len());
    inventory.insert(index, authored);
    let restored = rebuild_item_section(&vacant, &inventory, tree, false).unwrap();
    assert_eq!(restored, source);
    restored
}

fn proof(name: &str, bytes: &[u8]) {
    if let Some(directory) = std::env::var_os("ORTHO_SPEED_PROOF_DIR") {
        use std::io::Write;
        let path = std::path::PathBuf::from(directory).join(name);
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .unwrap()
            .write_all(bytes)
            .unwrap();
    }
}

#[invariant_test]
fn rare_scimitar_removes_and_restores_speed_through_the_source_builder() {
    let tree = HuffmanTree::new();
    let index = 7;
    let created = base("scm", 493_559_645, 10, 1)
        .placement(0, 0, 1, 0, 0)
        .generated_base_physical(None, Some(16))
        .unwrap()
        .generated_rare_affixes([157, 32], scimitar_affixes(one(166, 10)))
        .unwrap()
        .build();
    assert_eq!(options(&created), [(19, 0, 49), (22, 0, 2), (93, 0, 10)]);
    let original = manufacture(SCIMITAR, index, created, (8640, 8896), &tree);
    let before = items(&original, &tree);
    let mutate = |item, speed| {
        ItemBuilder::with_item(item)
            .generated_rare_affixes([157, 32], scimitar_affixes(speed))
            .unwrap()
            .build()
    };
    let mut changed = before.clone();
    changed[index] = mutate(changed[index].clone(), None);
    let edited = rebuild_item_section(&original, &changed, &tree, false).unwrap();
    let mut after = items(&edited, &tree);
    assert_eq!(after.len(), before.len());
    assert_eq!(after[index].rare_affixes[1], None);
    assert_eq!(options(&after[index]), [(19, 0, 49), (22, 0, 2)]);
    assert_eq!(after[index].range.end - after[index].range.start, 232);
    assert_eq!(edited.len() + 3, original.len());
    assert_eq!(
        after[index + 1].range.start + 24,
        before[index + 1].range.start
    );
    for (current, (old, new)) in before.iter().zip(&after).enumerate() {
        if current != index {
            assert_eq!(
                bits(&original, old),
                bits(&edited, new),
                "collateral item {current}"
            );
        }
    }
    let before_tail = before.last().unwrap().range.end as usize / 8;
    let after_tail = after.last().unwrap().range.end as usize / 8;
    assert_eq!(before_tail - after_tail, 3);
    assert_eq!(&original[before_tail..], &edited[after_tail..]);
    after[index] = mutate(after[index].clone(), one(166, 10));
    assert_eq!(
        rebuild_item_section(&edited, &after, &tree, false).unwrap(),
        SCIMITAR
    );
    proof("scimitar-speed-removed.d2s", &edited);
}

#[invariant_test]
fn cast_ring_and_recovery_armor_match_independent_native_items() {
    let tree = HuffmanTree::new();
    let ring = base("rin", 342_150_812, 8, 0)
        .placement(1, 7, 7, 0, 0)
        .graphics(Some(4))
        .generated_magic_affixes(None, one(174, 10))
        .unwrap()
        .build();
    assert_eq!(options(&ring), [(105, 0, 10)]);
    let full_ring = manufacture(RING, 12, ring, (9088, 9264), &tree);
    proof("cast-ring-manufactured.d2s", &full_ring);

    let armor = base("lea", 2_104_248_506, 10, 1)
        .placement(0, 0, 2, 0, 0)
        .generated_base_physical(Some(BaseDefenseRoll::Exact(16)), Some(20))
        .unwrap()
        .generated_rare_affixes(
            [189, 75],
            [
                one(409, 6),
                one(263, 17),
                one(350, 7),
                None,
                one(304, 5),
                None,
            ],
        )
        .unwrap()
        .build();
    assert_eq!(
        options(&armor),
        [(9, 0, 5), (43, 0, 7), (45, 0, 6), (99, 0, 17)]
    );
    let full_armor = manufacture(ARMOR, 29, armor, (10864, 11160), &tree);
    proof("recovery-armor-manufactured.d2s", &full_armor);
}

#[settled_contract_test]
fn controlled_movement_and_block_rate_keep_their_source_slots() {
    let tree = HuffmanTree::new();
    let empty = rebuild_item_section(SCIMITAR, &[], &tree, false).unwrap();
    for (code, suffix, expected) in [
        ("lbt", one(394, 10), &[(96, 0, 10)][..]),
        (
            "buc",
            choice(172, &[(1, 10), (2, 15)]),
            &[(20, 0, 10), (102, 0, 15)][..],
        ),
    ] {
        let defense = get_base_item_spec(code).unwrap().min_ac;
        let created = base(code, 783_122, 30, 1)
            .placement(0, 0, 0, 0, 0)
            .generated_base_physical(Some(BaseDefenseRoll::Exact(defense)), None)
            .unwrap()
            .generated_magic_affixes(None, suffix)
            .unwrap()
            .build();
        let saved = rebuild_item_section(&empty, &[created], &tree, false).unwrap();
        let reloaded = items(&saved, &tree);
        assert_eq!(reloaded.len(), 1);
        assert_eq!(options(&reloaded[0]), expected);
        assert_eq!(
            rebuild_item_section(&saved, &[], &tree, false).unwrap(),
            empty
        );
        proof(&format!("{code}-controlled-speed.d2s"), &saved);
    }
    let ineligible = base("rin", 1, 30, 1).generated_magic_affixes(None, one(394, 10));
    assert_eq!(ineligible.err().unwrap().code, "ineligible_item_type");
    let off_roll =
        base("buc", 1, 30, 1).generated_magic_affixes(None, choice(172, &[(1, 10), (2, 30)]));
    assert_eq!(off_roll.err().unwrap().code, "roll_out_of_range");
    let missing_slot = base("buc", 1, 30, 1).generated_magic_affixes(None, one(172, 10));
    assert_eq!(missing_slot.err().unwrap().code, "invalid_roll_slots");
}
