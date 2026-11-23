use d2r_core::data::generated::intrinsics::{AUTO_MAGIC_SOURCES, ITEM_INTRINSIC_SOURCES};
use d2r_core::domain::item::builder::{AffixChoice, AffixRoll, StaffmodChoice};
use d2r_core::domain::item::editor::ItemEditor;
use d2r_core::domain::item::entity::D2rV3AuxiliaryData;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{Item, ItemBuilder, ItemHeader, ItemQuality};
use d2r_core::domain::stats::ItemProperty;
use d2r_core::item::HuffmanTree;
use d2r_core::save::{Save, rebuild_item_section, recalculate_checksum};
use d2r_macros::{invariant_test, settled_contract_test};

const SOURCE: &[u8] = include_bytes!(
    "fixtures/savegames/gameplay/normal/act1/TESTDRUID_Quest1_DenOfEvil_Done_PreAkara.d2s"
);
const TARGET: usize = 19;

fn base(code: &str) -> ItemBuilder {
    ItemBuilder::new()
        .header(ItemHeader {
            flags: 8_388_624,
            is_identified: true,
            ..Default::default()
        })
        .code(code)
        .version(101)
        .identity(3_714_594_056, 1)
        .quality(ItemQuality::Normal)
        .placement(0, 0, 1, 2, 0)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(1),
            ..Default::default()
        })
}

fn explicit_superior_orb() -> ItemBuilder {
    // These are the independently specified Superior fields. AutoMagic and the
    // staffmod are supplied by their source-driven generation APIs separately.
    base("ob1 ")
        .quality(ItemQuality::High)
        .quality_subtype(Some(6))
        .properties(vec![
            ItemProperty::new(22, "maxdamage".into(), 0, 1, 1, Default::default()),
            ItemProperty::new(
                75,
                "item_maxdurability_percent".into(),
                0,
                31,
                11,
                Default::default(),
            ),
            ItemProperty::new(511, "terminator".into(), 0, 0, 0, Default::default()),
        ])
        .properties_complete(true)
}

fn make_orb(life: i32) -> Item {
    let mut item = explicit_superior_orb()
        .generated_automagic(9, &AffixRoll::Values(vec![(1, life)]))
        .unwrap()
        .generated_staffmods(&[StaffmodChoice {
            skill_id: 43,
            bonus: 2,
        }])
        .unwrap()
        .build();
    ItemEditor::new(&mut item).set_durability(22, 20);
    item
}

fn bits(bytes: &[u8], item: &Item) -> Vec<bool> {
    (item.range.start..item.range.end)
        .map(|pos| bytes[pos as usize / 8] & (1 << (pos % 8)) != 0)
        .collect()
}

fn profile(item: &Item) -> Vec<(u32, u32, i32)> {
    item.properties
        .iter()
        .map(|p| (p.stat_id, p.param, p.value))
        .collect()
}

#[invariant_test]
fn natural_superior_orb_auto_magic_and_staffmod_round_trip() {
    let huffman = HuffmanTree::new();
    let original = PlayerItemStream::read(SOURCE, &huffman).unwrap();
    assert_eq!(original.dialect, ItemStreamDialect::D2rV3);
    let source = &original.items[TARGET];
    assert_eq!((source.range.start, source.range.end), (9672, 9912));
    assert_eq!(source.id, Some(3_714_594_056));
    assert_eq!(source.code.trim(), "ob1");
    let expected = [
        (7, 0, 4),
        (22, 0, 1),
        (75, 0, 11),
        (107, 43, 2),
        (511, 0, 0),
    ];
    let authored = make_orb(4);
    assert!(
        authored.bits.is_empty() && authored.segments.is_empty() && authored.gap_bits.is_empty()
    );
    assert_eq!((authored.range.start, authored.range.end), (0, 0));
    assert!(authored.has_class_specific_data);
    assert_eq!(authored.class_specific_bits, Some(10));
    assert_eq!(profile(&authored), expected);
    let original_bits = bits(SOURCE, source);
    assert_eq!(authored.to_bits_d2r_v3(&huffman).unwrap(), original_bits);
    let changed = make_orb(5).to_bits_d2r_v3(&huffman).unwrap();
    assert_eq!(changed.len(), original_bits.len());
    assert_eq!(
        original_bits
            .iter()
            .zip(&changed)
            .enumerate()
            .filter_map(|(i, (a, b))| (a != b).then_some(i))
            .collect::<Vec<_>>(),
        [163]
    );

    let mut items = original.items.clone();
    items.remove(TARGET);
    let removed = rebuild_item_section(SOURCE, &items, &huffman, false).unwrap();
    let mut vacant = PlayerItemStream::read(&removed, &huffman).unwrap();
    assert_eq!(vacant.dialect, ItemStreamDialect::D2rV3);
    assert_eq!(vacant.items.len(), original.items.len() - 1);
    for (old, new) in items.iter().zip(&vacant.items) {
        assert_eq!(bits(SOURCE, old), bits(&removed, new));
    }
    vacant.items.insert(TARGET, authored);
    let inserted = rebuild_item_section(&removed, &vacant.items, &huffman, false).unwrap();
    let mut reparse = PlayerItemStream::read(&inserted, &huffman).unwrap();
    assert_eq!(reparse.dialect, ItemStreamDialect::D2rV3);
    let item = &reparse.items[TARGET];
    assert_eq!(item.range, source.range);
    assert_eq!(item.class_specific_bits, Some(10));
    assert_eq!(profile(item), expected);
    assert_eq!(bits(&inserted, item), original_bits);
    assert_eq!(inserted, SOURCE);
    assert_eq!(
        Save::from_bytes(&inserted).unwrap().header.checksum,
        recalculate_checksum(&inserted).unwrap()
    );
    reparse.items.remove(TARGET);
    assert_eq!(
        rebuild_item_section(&inserted, &reparse.items, &huffman, false).unwrap(),
        removed
    );
    if let Some(directory) = std::env::var_os("ORTHO_AUTOMAGIC_PROOF_DIR") {
        use std::io::Write;
        let path = std::path::PathBuf::from(directory).join("manufactured-automagic-orb.d2s");
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .unwrap()
            .write_all(&inserted)
            .unwrap();
    }
}

#[settled_contract_test]
fn automagic_source_recipes_match_the_existing_intrinsic_channels() {
    let mut checked = 0;
    let mut no_host = Vec::new();
    for source in AUTO_MAGIC_SOURCES {
        let Some(host) = ITEM_INTRINSIC_SOURCES
            .iter()
            .find(|host| host.auto_group == Some(source.affix.group))
        else {
            no_host.push(source.source_row_id);
            continue;
        };
        for (roll, maximum) in [(AffixRoll::Minimum, false), (AffixRoll::Maximum, true)] {
            let item = base(host.code)
                .generated_automagic(source.source_row_id, &roll)
                .unwrap_or_else(|reason| {
                    panic!("{} row {}: {reason}", host.code, source.source_row_id)
                })
                .build();
            let mut expected: Vec<_> = source
                .affix
                .stats
                .iter()
                .map(|stat| {
                    (
                        stat.stat_id,
                        stat.param,
                        if maximum { stat.max } else { stat.min },
                    )
                })
                .collect();
            expected.sort_unstable();
            expected.push((511, 0, 0));
            assert_eq!(profile(&item), expected, "row {}", source.source_row_id);
            assert!(item.has_class_specific_data);
            assert_eq!(item.class_specific_bits, Some(source.saved_id));
        }
        checked += 1;
    }
    assert_eq!(checked, 41);
    assert_eq!(no_host, [3, 4, 5]);
}

#[settled_contract_test]
fn automagic_refuses_invalid_source_host_range_and_primary_ownership() {
    let error = |host: ItemBuilder, source, roll: &AffixRoll| {
        host.generated_automagic(source, roll).unwrap_err().code
    };
    assert_eq!(
        error(base("cap"), 9, &AffixRoll::Minimum),
        "ineligible_automagic_base"
    );
    assert_eq!(
        error(base("ob1"), 22, &AffixRoll::Minimum),
        "ineligible_automagic_recipe"
    );
    assert_eq!(
        error(base("ob1"), 99, &AffixRoll::Minimum),
        "unknown_automagic_recipe"
    );
    assert_eq!(
        error(base("ob1"), 9, &AffixRoll::Values(vec![(1, 6)])),
        "roll_out_of_range"
    );
    let existing = base("ob1")
        .generated_automagic(9, &AffixRoll::Minimum)
        .unwrap();
    assert_eq!(
        error(existing.clone(), 9, &AffixRoll::Minimum),
        "automagic_identity_already_present"
    );
    assert_eq!(
        existing
            .generated_magic_affixes(Some(AffixChoice::new(1, AffixRoll::Minimum)), None)
            .unwrap_err()
            .code,
        "automatic_affix_order"
    );
    assert_eq!(
        error(
            explicit_superior_orb().properties_complete(false),
            9,
            &AffixRoll::Minimum
        ),
        "invalid_automagic_primary_list"
    );
    let overlap = base("ob1")
        .properties(vec![
            ItemProperty::new(7, "maxhp".into(), 0, 34, 2, Default::default()),
            ItemProperty::new(511, "terminator".into(), 0, 0, 0, Default::default()),
        ])
        .properties_complete(true);
    assert_eq!(
        error(overlap, 9, &AffixRoll::Minimum),
        "overlapping_automagic_primary"
    );
}
