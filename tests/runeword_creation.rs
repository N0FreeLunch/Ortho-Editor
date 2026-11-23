use d2r_core::domain::item::builder::{AffixRoll, BaseDefenseRoll};
use d2r_core::domain::item::entity::D2rV3AuxiliaryData;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{Item, ItemBuilder, ItemHeader, ItemQuality};
use d2r_core::item::HuffmanTree;
use d2r_core::save::{Save, rebuild_item_section, recalculate_checksum};
use d2r_macros::{invariant_test, settled_contract_test};

struct NaturalRuneword {
    name: &'static str,
    source: &'static [u8],
    code: &'static str,
    recipe: u32,
    saved_id: u16,
    seed: u32,
    level: u8,
    ethereal: bool,
    defense_roll: Option<BaseDefenseRoll>,
    defense: Option<u32>,
    wear: (u16, u32),
    rolls: &'static [i32],
    properties: &'static [(u32, u32, i32)],
    runes: [&'static str; 3],
    end: u64,
}

const CURE: NaturalRuneword = NaturalRuneword {
    name: "cure",
    source: include_bytes!("fixtures/savegames/gameplay/items/NEC_ITEM_Runeword_Cure_xrn.d2s"),
    code: "xrn ",
    recipe: 176,
    saved_id: 27367,
    seed: 3_168_602_427,
    level: 58,
    ethereal: true,
    defense_roll: Some(BaseDefenseRoll::Exact(108)),
    defense: Some(162),
    wear: (26, 26),
    rolls: &[5, 77, 15, 50, 1],
    properties: &[
        (16, 0, 77),
        (45, 0, 15),
        (76, 0, 5),
        (110, 0, 50),
        (151, 109, 1),
    ],
    runes: ["r13", "r16", "r07"],
    end: 7800,
};

const HUSTLE: NaturalRuneword = NaturalRuneword {
    name: "weapon-hustle",
    source: include_bytes!("fixtures/savegames/gameplay/items/NEC_ITEM_Runeword_Hustle_72h.d2s"),
    code: "72h ",
    recipe: 170,
    saved_id: 27361,
    seed: 2_504_809_440,
    level: 77,
    ethereal: false,
    defense_roll: None,
    defense: None,
    wear: (28, 44),
    rolls: &[5, 10, 188, 1],
    properties: &[
        (17, 0, 188),
        (18, 0, 188),
        (93, 0, 10),
        (151, 122, 1),
        (198, 16513, 5),
    ],
    runes: ["r13", "r18", "r02"],
    end: 7800,
};

const TREACHERY: NaturalRuneword = NaturalRuneword {
    name: "treachery",
    source: include_bytes!("fixtures/savegames/gameplay/items/NEC_ITEM_Runeword_Treachery_uea.d2s"),
    code: "uea ",
    recipe: 146,
    saved_id: 20653,
    seed: 1_554_640_830,
    level: 76,
    ethereal: false,
    defense_roll: Some(BaseDefenseRoll::Exact(380)),
    defense: Some(380),
    wear: (12, 24),
    rolls: &[25, 5, 2, 45],
    properties: &[(83, 6, 2), (93, 0, 45), (198, 17807, 25), (201, 17103, 5)],
    runes: ["r13", "r10", "r20"],
    end: 7808,
};

fn base(case: &NaturalRuneword) -> ItemBuilder {
    ItemBuilder::new()
        .header(ItemHeader {
            flags: 8_388_624,
            is_identified: true,
            ..Default::default()
        })
        .code(case.code)
        .version(101)
        .placement(0, 0, 0, 0, 4)
        .quality(ItemQuality::Normal)
        .identity(case.seed, case.level)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(5),
            ..Default::default()
        })
}

fn manufacture(case: &NaturalRuneword, values: &[i32]) -> Item {
    let slots = AffixRoll::Values((1..).zip(values.iter().copied()).collect());
    let blank = base(case);
    let wear = Some(case.wear.0);
    let physical = if case.ethereal {
        blank.generated_ethereal_base_physical(case.defense_roll, wear, None)
    } else {
        blank.generated_base_physical(case.defense_roll, wear)
    };
    physical
        .unwrap()
        .generated_runeword(case.recipe, &slots)
        .unwrap()
        .build()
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

fn assert_item(case: &NaturalRuneword, item: &Item) {
    assert_eq!(item.code.trim(), case.code.trim());
    assert_eq!(item.runeword_id, Some(case.saved_id));
    assert_eq!(item.header.is_ethereal, case.ethereal);
    assert_eq!(item.defense, case.defense);
    assert_eq!(item.current_durability, Some(u32::from(case.wear.0)));
    assert_eq!(item.max_durability, Some(case.wear.1));
    assert_eq!(item.quality, Some(ItemQuality::Normal));
    assert!(item.header.is_runeword && item.header.is_socketed && item.properties_complete);
    assert_eq!((item.sockets, item.num_socketed_items), (Some(3), 3));
    assert_eq!(
        item.body.d2r_v3_auxiliary.as_ref().unwrap().filled_sockets,
        3
    );
    assert_eq!(
        item.properties
            .iter()
            .map(|p| p.stat_id)
            .collect::<Vec<_>>(),
        [511]
    );
    let actual: Vec<_> = item
        .runeword_attributes
        .iter()
        .map(|p| (p.stat_id, p.param, p.value))
        .collect();
    assert_eq!(actual, [case.properties, &[(511, 0, 0)]].concat());
    assert_eq!(
        item.socketed_items
            .iter()
            .map(|child| child.code.trim())
            .collect::<Vec<_>>(),
        case.runes
    );
}

fn verify_natural(case: &NaturalRuneword) {
    let tree = HuffmanTree::new();
    let original = read(case.source, &tree);
    let [reference] = original.items.as_slice() else {
        panic!("Expected exactly one original item");
    };
    assert_eq!(
        (reference.range.start, reference.range.end),
        (7256, case.end)
    );
    assert_item(case, reference);

    let authored = manufacture(case, case.rolls);
    assert_item(case, &authored);
    assert_eq!(
        authored.stats.runeword_attributes,
        authored.runeword_attributes
    );
    assert_eq!((authored.range.start, authored.range.end), (0, 0));
    assert!(
        authored.bits.is_empty() && authored.segments.is_empty() && authored.gap_bits.is_empty()
    );
    assert_eq!(
        authored.to_bits_d2r_v3(&tree).unwrap(),
        bits(case.source, reference)
    );
    for (rune, original) in authored
        .socketed_items
        .iter()
        .zip(&reference.socketed_items)
    {
        assert!(rune.bits.is_empty() && rune.segments.is_empty());
        assert_eq!(original.range.end - original.range.start, 88);
        assert_eq!(
            rune.to_bits_d2r_v3(&tree).unwrap(),
            bits(case.source, original)
        );
    }

    let vacant_save = rebuild_item_section(case.source, &[], &tree, false).unwrap();
    let player_list = reference.range.start as usize / 8 - 4;
    assert_eq!(&vacant_save[player_list..player_list + 4], b"JM\0\0");
    assert!(
        Item::read_counted_list_d2r_v3(&vacant_save, player_list, &tree, 105)
            .unwrap()
            .is_empty()
    );
    let output = rebuild_item_section(&vacant_save, &[authored], &tree, false).unwrap();
    assert_eq!(output, case.source);
    let reloaded = read(&output, &tree);
    assert_eq!(reloaded.items.len(), 1);
    assert_item(case, &reloaded.items[0]);
    assert_eq!(
        rebuild_item_section(&output, &[], &tree, false).unwrap(),
        vacant_save
    );
    assert_eq!(
        Save::from_bytes(&output).unwrap().header.checksum,
        recalculate_checksum(&output).unwrap()
    );

    if let Some(directory) = std::env::var_os("ORTHO_RUNEWORD_PROOF_DIR") {
        use std::io::Write;
        let path =
            std::path::PathBuf::from(directory).join(format!("manufactured-{}.d2s", case.name));
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .unwrap()
            .write_all(&output)
            .unwrap();
    }
}

#[invariant_test]
fn natural_ethereal_cure_restores_its_host_aura_and_runes() {
    verify_natural(&CURE);
}

#[invariant_test]
fn natural_weapon_hustle_restores_damage_speed_aura_and_trigger() {
    verify_natural(&HUSTLE);
}

#[invariant_test]
fn natural_treachery_restores_speed_class_bonus_and_two_triggers() {
    verify_natural(&TREACHERY);
}

#[settled_contract_test]
fn mapped_runewords_check_identity_and_do_not_guess_hustle_armor_id() {
    assert_eq!(
        base(&HUSTLE)
            .generated_runeword(169, &AffixRoll::Minimum)
            .unwrap_err()
            .code,
        "unmapped_runeword_saved_id"
    );
    assert_eq!(
        base(&HUSTLE)
            .generated_runeword_template(169, 27361, &AffixRoll::Minimum)
            .unwrap_err()
            .code,
        "runeword_saved_id_mismatch"
    );
    assert_eq!(
        base(&TREACHERY)
            .generated_runeword(170, &AffixRoll::Minimum)
            .unwrap_err()
            .code,
        "ineligible_runeword_host"
    );
    assert_eq!(
        base(&CURE)
            .generated_runeword_template(176, 20653, &AffixRoll::Minimum)
            .unwrap_err()
            .code,
        "runeword_saved_id_mismatch"
    );
    let wrong_aura = AffixRoll::Values(vec![(1, 5), (2, 77), (3, 15), (4, 50), (5, 2)]);
    assert_eq!(
        base(&CURE)
            .generated_runeword(176, &wrong_aura)
            .unwrap_err()
            .code,
        "roll_out_of_range"
    );
}

#[invariant_test]
fn allowed_cure_resistance_roll_changes_one_host_bit() {
    let tree = HuffmanTree::new();
    let original = read(CURE.source, &tree);
    let native = &original.items[0];
    let expected = bits(CURE.source, native);
    let edited = manufacture(&CURE, &[5, 77, 14, 50, 1])
        .to_bits_d2r_v3(&tree)
        .unwrap();
    assert_eq!(edited.len(), expected.len());
    let changed: Vec<_> = edited
        .iter()
        .zip(&expected)
        .enumerate()
        .filter_map(|(offset, (got, want))| (got != want).then_some(offset))
        .collect();
    let [offset] = changed.as_slice() else {
        panic!("Expected a single resistance bit, got {changed:?}");
    };
    assert!(native.range.start + (*offset as u64) < native.socketed_items[0].range.start);
}
