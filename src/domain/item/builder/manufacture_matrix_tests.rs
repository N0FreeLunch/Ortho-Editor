use super::{ItemBuilder, AffixChoice, AffixRoll};
use crate::domain::item::{
    Item, ItemBitRange, ItemHeader, ItemQuality, RecordedBit,
    editor::ItemEditor,
    entity::D2rV3AuxiliaryData,
    stream::{ItemStreamDialect, PlayerItemStream},
    subdomains::affix::RareAffixSegment,
};
use crate::domain::stats::ItemProperty;
use crate::item::HuffmanTree;
use crate::save::{self, Save};
use d2r_macros::{invariant_test, settled_contract_test};
use serde_json::{Value, json};

struct Case {
    name: &'static str,
    fixture: &'static str,
    index: usize,
    range: (u64, u64),
    build: fn() -> Item,
}

const BLOOD_RAVEN: &str = "gameplay/normal/act1/TESTASSASSIN_Act1_BloodRavenKilled_PreKashya.d2s";
const ROGUE: &str = "gameplay/normal/act1/TESTASSASSIN_Act1_Rogue_Stats_Verify.d2s";
const AMAZON: &str = "beta/amazon_v105_slice2_equipment.d2s";
const CASES: [Case; 6] = [
    Case {
        name: "rare_cap",
        fixture: BLOOD_RAVEN,
        index: 10,
        range: (8296, 8592),
        build: recipe_rare_cap,
    },
    Case {
        name: "normal_cap",
        fixture: BLOOD_RAVEN,
        index: 11,
        range: (8592, 8760),
        build: recipe_normal_cap,
    },
    Case {
        name: "magic_ring",
        fixture: BLOOD_RAVEN,
        index: 14,
        range: (8992, 9168),
        build: recipe_magic_ring,
    },
    Case {
        name: "superior_claw",
        fixture: BLOOD_RAVEN,
        index: 31,
        range: (11488, 11760),
        build: recipe_superior_claw,
    },
    Case {
        name: "jewel_cap",
        fixture: ROGUE,
        index: 6,
        range: (8072, 8664),
        build: recipe_jewel_cap,
    },
    Case {
        name: "runeword_armor",
        fixture: AMAZON,
        index: 13,
        range: (9240, 9800),
        build: recipe_runeword_armor,
    },
];

fn property(id: u32, param: u32, value: i32) -> ItemProperty {
    let cost = crate::domain::stats::stat_cost(id).expect("recipe stat must have current data");
    ItemProperty::new(
        id,
        cost.name.to_string(),
        param,
        value.checked_add(cost.save_add).unwrap(),
        value,
        Default::default(),
    )
}

fn term() -> ItemProperty {
    let width = crate::data::generated::layout_policy::LEGACY_PROPERTY_STREAM_POLICY.stat_id_bits;
    ItemProperty::new(
        (1u32 << width) - 1,
        "terminator".to_string(),
        0,
        0,
        0,
        Default::default(),
    )
}

fn source(fixture: &str) -> Vec<u8> {
    let _ = dotenvy::dotenv();
    let root = std::env::var_os("D2R_CORE_PATH")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    std::fs::read(root.join("tests/fixtures/savegames").join(fixture)).unwrap()
}

fn bits(bytes: &[u8], range: ItemBitRange) -> Vec<bool> {
    assert!(range.start < range.end && range.end <= bytes.len() as u64 * 8);
    (range.start..range.end)
        .map(|p| bytes[p as usize / 8] & (1 << (p % 8)) != 0)
        .collect()
}

fn assert_integrity(bytes: &[u8]) {
    let saved = Save::from_bytes(bytes).unwrap();
    assert_eq!(saved.header.file_size as usize, bytes.len());
    assert_eq!(
        saved.header.checksum,
        save::recalculate_checksum(bytes).unwrap()
    );
}

fn emit(name: &str, content: &[u8]) {
    if let Some(directory) = std::env::var_os("ORTHO_MANUFACTURE_MATRIX_PROOF_DIR") {
        use std::io::Write;
        let directory = std::path::PathBuf::from(directory);
        assert!(directory.is_absolute() && directory.is_dir());
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(directory.join(name))
            .unwrap()
            .write_all(content)
            .unwrap();
    }
}

fn assert_source_free(item: &Item) {
    assert!(item.bits.is_empty() && item.modules.is_empty() && item.segments.is_empty());
    assert!(item.gap_bits.is_empty() && item.body.alpha_code_bits.is_empty());
    assert!(item.body.alpha_header_gap_bits.is_empty() && item.body.alpha_body_gap_bits.is_empty());
    assert!(item.body.alpha_alignment_padding.is_empty());
    assert!(
        item.body
            .d2r_v3_auxiliary
            .as_ref()
            .unwrap()
            .alignment_padding
            .is_none()
    );
    assert_eq!(
        (
            item.range.start,
            item.range.end,
            item.expected_start_bit,
            item.total_bits
        ),
        (0, 0, 0, 0)
    );
    let empty = Item::empty_for_tests();
    assert_eq!(
        format!("{:?}", item.parser_consumption),
        format!("{:?}", empty.parser_consumption)
    );
    assert_eq!(
        format!("{:?}", item.section_parse_input),
        format!("{:?}", empty.section_parse_input)
    );
    assert!(!item.is_opaque() && !item.is_semi_opaque());
    for p in item.properties.iter().chain(&item.runeword_attributes) {
        assert!(!p.is_opaque && p.opaque_bits.is_none());
        assert_eq!((p.range.start, p.range.end), (0, 0));
    }
    for child in &item.socketed_items {
        assert_source_free(child);
    }
}

fn semantic(item: &Item) -> Value {
    let props = |values: &[ItemProperty]| {
        values
            .iter()
            .map(|p| json!([p.stat_id, p.param, p.value, p.raw_value]))
            .collect::<Vec<_>>()
    };
    json!({"code":item.code.trim(),"flags":item.header.flags,"version":item.header.version,
        "id":item.id,"level":item.level,"quality":format!("{:?}",item.quality),
        "placement":[item.header.mode,item.header.location,item.header.x,item.header.y,item.header.page],
        "defense":item.defense,"durability":item.current_durability,"maximum":item.max_durability,
        "quantity":item.quantity,"capacity":item.sockets,"filled":item.num_socketed_items,
        "compact":item.is_compact,"identified":item.is_identified,"socketed":item.is_socketed,
        "graphics":item.multi_graphics_bits,"has_graphics":item.has_multiple_graphics,
        "subtype":item.low_high_graphic_bits,"prefix":item.magic_prefix,"suffix":item.magic_suffix,
        "rare_names":[item.rare_name_1,item.rare_name_2],"rare_affixes":item.rare_affixes,
        "runeword_id":item.runeword_id,"runeword_level":item.runeword_level,
        "properties":props(&item.properties),"rw_properties":props(&item.runeword_attributes),
        "complete":item.properties_complete,"children":item.socketed_items.iter().map(semantic).collect::<Vec<_>>()})
}

fn mismatch(expected: &[bool], actual: &[bool]) -> Value {
    assert_eq!(
        expected.len(),
        actual.len(),
        "negative control must retain full length"
    );
    let positions = expected
        .iter()
        .zip(actual)
        .enumerate()
        .filter_map(|(i, (a, b))| (a != b).then_some(i))
        .collect::<Vec<_>>();
    assert!(!positions.is_empty(), "negative control must be rejected");
    json!({"bits":actual.len(),"mismatches":positions.len(),"first":positions[0]})
}

fn verify_case(index: usize) {
    let case = &CASES[index];
    let bytes = source(case.fixture);
    assert_integrity(&bytes);
    let huffman = HuffmanTree::new();
    let original = PlayerItemStream::read(&bytes, &huffman).unwrap();
    assert_eq!(original.dialect, ItemStreamDialect::D2rV3);
    let target = &original.items[case.index];
    assert_eq!((target.range.start, target.range.end), case.range);
    let expected = bits(&bytes, target.range);
    let manufactured = (case.build)();
    assert_source_free(&manufactured);
    assert_eq!(
        semantic(&manufactured),
        semantic(target),
        "{} recipe semantics",
        case.name
    );
    let generated = manufactured.to_bits_d2r_v3(&huffman).unwrap();
    assert_eq!(generated, expected, "{} complete raw oracle", case.name);
    let mut wrong = (case.build)();
    wrong.set_id(Some(wrong.id.unwrap() ^ 1));
    let negative = mismatch(&expected, &wrong.to_bits_d2r_v3(&huffman).unwrap());
    let child_negative = if case.name == "jewel_cap" {
        let mut wrong = (case.build)();
        let child = &mut wrong.socketed_items[0];
        child.set_id(Some(child.id.unwrap() ^ 1));
        Some(mismatch(
            &expected,
            &wrong.to_bits_d2r_v3(&huffman).unwrap(),
        ))
    } else {
        None
    };
    let count = original.items.len();
    let mut remaining = original.items.clone();
    remaining.remove(case.index);
    let removed = save::rebuild_item_section(&bytes, &remaining, &huffman, false).unwrap();
    assert_integrity(&removed);
    let intermediate = PlayerItemStream::read(&removed, &huffman).unwrap();
    assert_eq!(intermediate.dialect, ItemStreamDialect::D2rV3);
    assert_eq!(intermediate.items.len(), count - 1);
    let mut reinserted = intermediate.items;
    reinserted.insert(case.index, manufactured);
    let output = save::rebuild_item_section(&removed, &reinserted, &huffman, false).unwrap();
    assert_integrity(&output);
    let parsed = PlayerItemStream::read(&output, &huffman).unwrap();
    assert_eq!(parsed.dialect, ItemStreamDialect::D2rV3);
    assert_eq!(parsed.items.len(), count);
    assert_eq!(bits(&output, parsed.items[case.index].range), expected);
    assert_eq!(semantic(&parsed.items[case.index]), semantic(target));
    for (before, after) in original.items.iter().zip(&parsed.items) {
        assert_eq!(bits(&bytes, before.range), bits(&output, after.range));
    }
    assert_eq!(output, bytes, "{} complete save insertion", case.name);
    let report = json!({"case":case.name,"fixture":case.fixture,"mode":"independent-manufacture",
        "source_range":[case.range.0,case.range.1],"exact_bits":expected.len(),"children":target.socketed_items.len(),
        "source_cache_bits_used":0,"source_padding_used":false,"semantic_equal":true,"target_before_insertion_exact":true,
        "target_after_insertion_exact":true,"full_save_exact":true,"collateral_exact":count-1,
        "roots_before":count,"roots_removed":count-1,"roots_after":count,
        "negative_root_id":negative,"negative_child_id":child_negative,"game_confirmation":"unobserved"});
    emit(&format!("{}-removed.d2s", case.name), &removed);
    emit(&format!("{}-manufactured.d2s", case.name), &output);
    emit(
        &format!("{}-proof.json", case.name),
        &serde_json::to_vec_pretty(&report).unwrap(),
    );
}

#[invariant_test]
fn manufacture_case_1_rare_cap() {
    verify_case(0);
}
#[invariant_test]
fn manufacture_case_2_normal_cap() {
    verify_case(1);
}
#[invariant_test]
fn manufacture_case_3_magic_ring() {
    verify_case(2);
}
#[invariant_test]
fn manufacture_case_4_superior_claw() {
    verify_case(3);
}
#[invariant_test]
fn manufacture_case_5_jewel_cap() {
    verify_case(4);
}
#[invariant_test]
fn manufacture_case_6_runeword_armor() {
    verify_case(5);
}

#[invariant_test]
fn manufacture_grouped_compositions_restore_all_three_carriers() {
    let huffman = HuffmanTree::new();
    for (group, fixture) in [BLOOD_RAVEN, ROGUE, AMAZON].into_iter().enumerate() {
        let bytes = source(fixture);
        assert_integrity(&bytes);
        let stream = PlayerItemStream::read(&bytes, &huffman).unwrap();
        let selected = CASES
            .iter()
            .filter(|c| c.fixture == fixture)
            .collect::<Vec<_>>();
        let mut remaining = stream.items.clone();
        for case in selected.iter().rev() {
            remaining.remove(case.index);
        }
        let removed = save::rebuild_item_section(&bytes, &remaining, &huffman, false).unwrap();
        let parsed = PlayerItemStream::read(&removed, &huffman).unwrap();
        assert_eq!(parsed.items.len(), stream.items.len() - selected.len());
        let mut items = parsed.items;
        for case in &selected {
            let item = (case.build)();
            assert_source_free(&item);
            items.insert(case.index, item);
        }
        let output = save::rebuild_item_section(&removed, &items, &huffman, false).unwrap();
        assert_eq!(output, bytes);
        assert_integrity(&removed);
        assert_integrity(&output);
        let report = json!({"fixture":fixture,"cases":selected.iter().map(|c|c.name).collect::<Vec<_>>(),
            "roots_before":stream.items.len(),"roots_removed":stream.items.len()-selected.len(),
            "full_save_exact":true,"game_confirmation":"unobserved"});
        emit(&format!("group-{group}-removed.d2s"), &removed);
        emit(&format!("group-{group}-manufactured.d2s"), &output);
        emit(
            &format!("group-{group}-proof.json"),
            &serde_json::to_vec_pretty(&report).unwrap(),
        );
    }
}

#[settled_contract_test]
fn builder_metadata_inputs_invalidate_replay_and_synchronize_aliases() {
    let cached = || {
        let mut item = Item::empty_for_tests();
        item.bits.push(RecordedBit {
            bit: true,
            offset: 0,
        });
        item
    };
    let graphic = ItemBuilder::with_item(cached()).graphics(Some(4)).build();
    assert!(graphic.bits.is_empty() && graphic.has_multiple_graphics);
    assert_eq!(graphic.multi_graphics_bits, Some(4));
    let graphic = ItemBuilder::with_item(graphic).graphics(None).build();
    assert!(!graphic.has_multiple_graphics && graphic.multi_graphics_bits.is_none());
    let subtype = ItemBuilder::with_item(cached())
        .quality_subtype(Some(6))
        .build();
    assert!(subtype.bits.is_empty());
    assert_eq!(subtype.low_high_graphic_bits, Some(6));
    let rare = ItemBuilder::with_item(cached())
        .rare_affixes(RareAffixSegment {
            names: [Some(168), Some(61)],
            affixes: [Some(144), Some(740), None, None, None, None],
        })
        .build();
    assert!(rare.bits.is_empty());
    assert_eq!((rare.rare_name_1, rare.rare_name_2), (Some(168), Some(61)));
    assert_eq!(rare.rare_affixes[1], Some(740));
    let runeword = ItemBuilder::with_item(cached())
        .d2r_v3_runeword_data(20509, None, vec![term()])
        .build();
    assert!(runeword.bits.is_empty() && runeword.header.is_runeword);
    assert_ne!(
        runeword.header.flags
            & crate::data::generated::layout_policy::D2rV3ItemHeaderFlags::RUNEWORD,
        0
    );
    assert_eq!(runeword.runeword_id, Some(20509));
    assert_eq!(
        runeword.runeword_attributes,
        runeword.stats.runeword_attributes
    );
}

fn recipe_rare_cap() -> Item {
    let mut item = ItemBuilder::new()
        .header(ItemHeader {
            flags: 8388624,
            version: 101,
            is_compact: false,
            is_identified: true,
            is_socketed: false,
            ..Default::default()
        })
        .code("cap ")
        .placement(1, 1, 1, 0, 0)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(0),
            advanced_stash_quantity: None,
            ..Default::default()
        })
        .quality(ItemQuality::Rare)
        .generated_rare_affixes(
            [168, 61],
            [
                Some(AffixChoice::new(144, AffixRoll::Values(vec![(1, 27)]))),
                Some(AffixChoice::new(740, AffixRoll::Minimum)),
                Some(AffixChoice::new(304, AffixRoll::Minimum)),
                Some(AffixChoice::new(402, AffixRoll::Minimum)),
                None,
                None,
            ],
        )
        .expect("source-defined rare affixes")
        .build();
    item.set_id(Some(3988250242));
    item.set_level(Some(4));
    ItemEditor::new(&mut item).set_identified(true);
    ItemEditor::new(&mut item).set_defense(6);
    ItemEditor::new(&mut item).set_durability(12, 12);
    item
}

fn recipe_normal_cap() -> Item {
    let mut item = ItemBuilder::new()
        .header(ItemHeader {
            flags: 8398864,
            version: 101,
            is_compact: false,
            is_identified: true,
            is_socketed: true,
            ..Default::default()
        })
        .code("cap ")
        .placement(0, 0, 0, 0, 4)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(5),
            advanced_stash_quantity: None,
            ..Default::default()
        })
        .quality(ItemQuality::Normal)
        .properties(vec![term()])
        .properties_complete(true)
        .build();
    item.set_id(Some(751292568));
    item.set_level(Some(6));
    ItemEditor::new(&mut item).set_identified(true);
    ItemEditor::new(&mut item).set_defense(5);
    ItemEditor::new(&mut item).set_durability(11, 12);
    ItemEditor::new(&mut item).set_sockets(2);
    item
}

fn recipe_magic_ring() -> Item {
    let mut item = ItemBuilder::new()
        .header(ItemHeader {
            flags: 8388624,
            version: 101,
            is_compact: false,
            is_identified: true,
            is_socketed: false,
            ..Default::default()
        })
        .code("rin ")
        .placement(1, 7, 7, 0, 0)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(0),
            advanced_stash_quantity: None,
            ..Default::default()
        })
        .quality(ItemQuality::Magic)
        .graphics(Some(0))
        .generated_magic_affixes(None, Some(AffixChoice::new(740, AffixRoll::Minimum)))
        .expect("source-defined energy suffix")
        .build();
    item.set_id(Some(454902033));
    item.set_level(Some(1));
    ItemEditor::new(&mut item).set_identified(true);
    item
}

fn recipe_superior_claw_child_0() -> Item {
    let mut item = ItemBuilder::new()
        .header(ItemHeader {
            flags: 10493968,
            version: 101,
            is_compact: true,
            is_identified: true,
            is_socketed: false,
            ..Default::default()
        })
        .code("gfb ")
        .placement(6, 0, 0, 0, 0)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(0),
            advanced_stash_quantity: Some(0),
            ..Default::default()
        })
        .properties(vec![])
        .properties_complete(false)
        .build();
    item.set_id(None);
    item.set_level(None);
    ItemEditor::new(&mut item).set_identified(true);
    item
}

fn recipe_superior_claw() -> Item {
    let mut item = ItemBuilder::new()
        .header(ItemHeader {
            flags: 8398864,
            version: 101,
            is_compact: false,
            is_identified: true,
            is_socketed: true,
            ..Default::default()
        })
        .code("ktr ")
        .placement(1, 4, 4, 0, 0)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(0),
            advanced_stash_quantity: None,
            ..Default::default()
        })
        .quality(ItemQuality::High)
        .quality_subtype(Some(6))
        .properties(vec![property(22, 0, 1), property(75, 0, 10), term()])
        .properties_complete(true)
        .build();
    item.set_id(Some(1221023928));
    item.set_level(Some(11));
    ItemEditor::new(&mut item).set_identified(true);
    ItemEditor::new(&mut item).set_durability(49, 48);
    ItemEditor::new(&mut item).set_sockets(1);
    ItemEditor::new(&mut item).add_socketed_item(recipe_superior_claw_child_0());
    item
}

fn recipe_jewel_cap_child_0() -> Item {
    let mut item = ItemBuilder::new()
        .header(ItemHeader {
            flags: 8388624,
            version: 101,
            is_compact: false,
            is_identified: true,
            is_socketed: false,
            ..Default::default()
        })
        .code("jew ")
        .placement(6, 0, 0, 0, 0)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(0),
            advanced_stash_quantity: None,
            ..Default::default()
        })
        .quality(ItemQuality::Magic)
        .graphics(Some(0))
        .generated_magic_affixes(
            Some(AffixChoice::new(415, AffixRoll::Values(vec![(1, 13)]))),
            Some(AffixChoice::new(232, AffixRoll::Values(vec![(1, 3)]))),
        )
        .expect("source-defined jewel prefix and suffix")
        .build();
    item.set_id(Some(1951013352));
    item.set_level(Some(5));
    ItemEditor::new(&mut item).set_identified(true);
    item
}

fn recipe_jewel_cap_child_1() -> Item {
    let mut item = ItemBuilder::new()
        .header(ItemHeader {
            flags: 8388624,
            version: 101,
            is_compact: false,
            is_identified: true,
            is_socketed: false,
            ..Default::default()
        })
        .code("jew ")
        .placement(6, 0, 1, 0, 0)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(0),
            advanced_stash_quantity: None,
            ..Default::default()
        })
        .quality(ItemQuality::Magic)
        .graphics(Some(4))
        .magic_affixes(Some(0), Some(239))
        .properties(vec![
            property(57, 0, 103),
            property(58, 0, 103),
            property(59, 0, 50),
            term(),
        ])
        .properties_complete(true)
        .build();
    item.set_id(Some(2419603280));
    item.set_level(Some(1));
    ItemEditor::new(&mut item).set_identified(true);
    item
}

fn recipe_jewel_cap() -> Item {
    let mut item = ItemBuilder::new()
        .header(ItemHeader {
            flags: 8390672,
            version: 101,
            is_compact: false,
            is_identified: true,
            is_socketed: true,
            ..Default::default()
        })
        .code("cap ")
        .placement(1, 1, 1, 0, 0)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(0),
            advanced_stash_quantity: None,
            ..Default::default()
        })
        .quality(ItemQuality::Normal)
        .properties(vec![term()])
        .properties_complete(true)
        .build();
    item.set_id(Some(751292568));
    item.set_level(Some(6));
    ItemEditor::new(&mut item).set_identified(true);
    ItemEditor::new(&mut item).set_defense(5);
    ItemEditor::new(&mut item).set_durability(12, 12);
    ItemEditor::new(&mut item).set_sockets(2);
    ItemEditor::new(&mut item).add_socketed_item(recipe_jewel_cap_child_0());
    ItemEditor::new(&mut item).add_socketed_item(recipe_jewel_cap_child_1());
    item
}

fn recipe_runeword_armor_child_0() -> Item {
    let mut item = ItemBuilder::new()
        .header(ItemHeader {
            flags: 10485776,
            version: 101,
            is_compact: true,
            is_identified: true,
            is_socketed: false,
            ..Default::default()
        })
        .code("r15 ")
        .placement(6, 0, 0, 0, 0)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(0),
            advanced_stash_quantity: Some(0),
            ..Default::default()
        })
        .properties(vec![])
        .properties_complete(false)
        .build();
    item.set_id(None);
    item.set_level(None);
    ItemEditor::new(&mut item).set_identified(true);
    item
}

fn recipe_runeword_armor_child_1() -> Item {
    let mut item = ItemBuilder::new()
        .header(ItemHeader {
            flags: 10485776,
            version: 101,
            is_compact: true,
            is_identified: true,
            is_socketed: false,
            ..Default::default()
        })
        .code("r13 ")
        .placement(6, 0, 1, 0, 0)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(0),
            advanced_stash_quantity: Some(0),
            ..Default::default()
        })
        .properties(vec![])
        .properties_complete(false)
        .build();
    item.set_id(None);
    item.set_level(None);
    ItemEditor::new(&mut item).set_identified(true);
    item
}

fn recipe_runeword_armor_child_2() -> Item {
    let mut item = ItemBuilder::new()
        .header(ItemHeader {
            flags: 10485776,
            version: 101,
            is_compact: true,
            is_identified: true,
            is_socketed: false,
            ..Default::default()
        })
        .code("r08 ")
        .placement(6, 0, 2, 0, 0)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(0),
            advanced_stash_quantity: Some(0),
            ..Default::default()
        })
        .properties(vec![])
        .properties_complete(false)
        .build();
    item.set_id(None);
    item.set_level(None);
    ItemEditor::new(&mut item).set_identified(true);
    item
}

fn recipe_runeword_armor() -> Item {
    let mut item = ItemBuilder::new()
        .header(ItemHeader {
            flags: 75499536
                & !crate::data::generated::layout_policy::D2rV3ItemHeaderFlags::RUNEWORD,
            version: 101,
            is_compact: false,
            is_identified: true,
            is_socketed: true,
            ..Default::default()
        })
        .code("xrs ")
        .placement(0, 0, 2, 0, 4)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(5),
            advanced_stash_quantity: None,
            ..Default::default()
        })
        .quality(ItemQuality::Normal)
        .properties(vec![term()])
        .properties_complete(true)
        .d2r_v3_runeword_data(
            20509,
            None,
            vec![
                property(17, 0, 60),
                property(18, 0, 60),
                property(83, 7, 2),
                property(198, 25551, 10),
                property(201, 24778, 2),
                term(),
            ],
        )
        .build();
    item.set_id(Some(2770279653));
    item.set_level(Some(49));
    ItemEditor::new(&mut item).set_identified(true);
    ItemEditor::new(&mut item).set_defense(202);
    ItemEditor::new(&mut item).set_durability(50, 50);
    ItemEditor::new(&mut item).set_sockets(3);
    ItemEditor::new(&mut item).add_socketed_item(recipe_runeword_armor_child_0());
    ItemEditor::new(&mut item).add_socketed_item(recipe_runeword_armor_child_1());
    ItemEditor::new(&mut item).add_socketed_item(recipe_runeword_armor_child_2());
    item
}
