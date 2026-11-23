use d2r_core::domain::item::builder::{AffixChoice, AffixRoll, StaffmodChoice};
use d2r_core::domain::item::editor::ItemEditor;
use d2r_core::domain::item::entity::D2rV3AuxiliaryData;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{Item, ItemBuilder, ItemHeader, ItemQuality};
use d2r_core::item::HuffmanTree;
use d2r_core::save::{Save, rebuild_item_section, recalculate_checksum};
use d2r_macros::{invariant_test, settled_contract_test};

const SOURCE: &[u8] =
    include_bytes!("fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest4_NihlathakKilled.d2s");
const TARGET: usize = 27;
const SKILLS: [StaffmodChoice; 2] = [
    StaffmodChoice {
        skill_id: 245,
        bonus: 2,
    },
    StaffmodChoice {
        skill_id: 231,
        bonus: 2,
    },
];

fn base(code: &str) -> ItemBuilder {
    ItemBuilder::new()
        .header(ItemHeader {
            flags: 8_388_624,
            is_identified: true,
            ..Default::default()
        })
        .code(code)
        .version(101)
        .quality(ItemQuality::Normal)
        .identity(208_559_513, 31)
        .placement(1, 1, 1, 0, 0)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(0),
            ..Default::default()
        })
}

fn rare_pelt(choices: &[StaffmodChoice]) -> Item {
    let affixes = [
        (410, 19),
        (403, 5),
        (353, 25),
        (323, 16),
        (146, 48),
        (368, 25),
    ]
    .map(|(id, value)| Some(AffixChoice::new(id, AffixRoll::Values(vec![(1, value)]))));
    let mut item = base("dr1 ")
        .generated_rare_affixes([157, 65], affixes)
        .unwrap()
        .generated_staffmods(choices)
        .unwrap()
        .build();
    ItemEditor::new(&mut item)
        .set_defense(12)
        .set_durability(20, 20);
    item
}

fn bits_at(bytes: &[u8], item: &Item) -> Vec<bool> {
    (item.range.start..item.range.end)
        .map(|bit| bytes[bit as usize / 8] & (1 << (bit % 8)) != 0)
        .collect()
}

fn profile(item: &Item) -> Vec<(u32, u32, i32)> {
    item.properties
        .iter()
        .map(|p| (p.stat_id, p.param, p.value))
        .collect()
}

#[invariant_test]
fn authored_staffmods_and_rare_affixes_match_natural_pelt_and_restore_save() {
    let huffman = HuffmanTree::new();
    let source = PlayerItemStream::read(SOURCE, &huffman).unwrap();
    assert_eq!(source.dialect, ItemStreamDialect::D2rV3);
    let target = &source.items[TARGET];
    assert_eq!((target.range.start, target.range.end), (12408, 12808));
    assert_eq!(target.id, Some(208_559_513));
    assert_eq!(target.code.trim(), "dr1");

    let authored = rare_pelt(&SKILLS);
    assert!(
        authored.bits.is_empty() && authored.gap_bits.is_empty() && authored.segments.is_empty()
    );
    assert_eq!((authored.range.start, authored.range.end), (0, 0));
    let expected = bits_at(SOURCE, target);
    assert_eq!(authored.to_bits_d2r_v3(&huffman).unwrap(), expected);
    let stats = [
        (7, 0, 16),
        (16, 0, 48),
        (43, 0, 25),
        (45, 0, 19),
        (107, 231, 2),
        (107, 245, 2),
        (110, 0, 25),
        (252, 0, 5),
        (511, 0, 0),
    ];
    assert_eq!(profile(&authored), stats);

    let mut changed = SKILLS;
    changed[1].bonus = 3;
    let negative = rare_pelt(&changed).to_bits_d2r_v3(&huffman).unwrap();
    assert_eq!(negative.len(), expected.len());
    assert_eq!(
        expected
            .iter()
            .zip(negative)
            .enumerate()
            .filter_map(|(i, (old, new))| (*old != new).then_some(i))
            .collect::<Vec<_>>(),
        [329]
    );

    let mut edited_items = source.items.clone();
    edited_items.remove(TARGET);
    let removed = rebuild_item_section(SOURCE, &edited_items, &huffman, false).unwrap();
    let mut vacant = PlayerItemStream::read(&removed, &huffman).unwrap();
    assert_eq!(vacant.dialect, ItemStreamDialect::D2rV3);
    assert_eq!(vacant.items.len() + 1, source.items.len());
    for (original, retained) in edited_items.iter().zip(&vacant.items) {
        assert_eq!(bits_at(SOURCE, original), bits_at(&removed, retained));
    }
    vacant.items.insert(TARGET, authored);
    let inserted = rebuild_item_section(&removed, &vacant.items, &huffman, false).unwrap();
    let mut reparsed = PlayerItemStream::read(&inserted, &huffman).unwrap();
    assert_eq!(reparsed.dialect, ItemStreamDialect::D2rV3);
    let item = &reparsed.items[TARGET];
    assert_eq!(item.range, target.range);
    assert_eq!(item.rare_affixes, target.rare_affixes);
    assert_eq!(profile(item), stats);
    assert_eq!(bits_at(&inserted, item), expected);
    assert_eq!(inserted, SOURCE);
    let save = Save::from_bytes(&inserted).unwrap();
    assert_eq!(
        save.header.checksum,
        recalculate_checksum(&inserted).unwrap()
    );
    reparsed.items.remove(TARGET);
    assert_eq!(
        rebuild_item_section(&inserted, &reparsed.items, &huffman, false).unwrap(),
        removed
    );

    if let Some(dir) = std::env::var_os("ORTHO_STAFFMOD_PROOF_DIR") {
        use std::io::Write;
        let path = std::path::PathBuf::from(dir).join("manufactured-rare-pelt.d2s");
        std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)
            .unwrap()
            .write_all(&inserted)
            .unwrap();
    }
}

#[settled_contract_test]
fn staffmods_validate_class_range_and_primary_ownership() {
    let selected = [StaffmodChoice {
        skill_id: 231,
        bonus: 1,
    }];
    let builder = base("dr1 ");
    let authored = builder.clone().generated_staffmods(&selected).unwrap();
    assert_eq!(
        profile(&authored.clone().build()),
        [(107, 231, 1), (511, 0, 0)]
    );
    for (host, choices, expected) in [
        (base("cap"), selected.to_vec(), "ineligible_staffmod_base"),
        (builder.clone(), vec![], "staffmod_count"),
        (builder.clone(), vec![selected[0]; 4], "staffmod_count"),
        (
            builder.clone(),
            vec![selected[0]; 2],
            "duplicate_staffmod_skill",
        ),
        (
            builder.clone(),
            vec![StaffmodChoice {
                skill_id: 36,
                bonus: 1,
            }],
            "ineligible_staffmod_skill",
        ),
        (
            builder.clone(),
            vec![StaffmodChoice {
                skill_id: 231,
                bonus: 4,
            }],
            "staffmod_bonus",
        ),
        (
            authored.clone(),
            SKILLS.to_vec(),
            "staffmod_stat_already_present",
        ),
        (
            authored.properties_complete(false),
            SKILLS.to_vec(),
            "invalid_staffmod_primary_list",
        ),
        (
            builder.quality(ItemQuality::Unique),
            selected.to_vec(),
            "unsupported_staffmod_quality",
        ),
    ] {
        assert_eq!(
            host.generated_staffmods(&choices).unwrap_err().code,
            expected
        );
    }
}
