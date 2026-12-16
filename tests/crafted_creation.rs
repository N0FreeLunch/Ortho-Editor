use d2r_core::domain::header::axiom::{CHECKSUM_OFFSET, FILE_SIZE_OFFSET};
use d2r_core::domain::inventory::{InventoryGrid, get_item_size};
use d2r_core::domain::item::builder::{AffixChoice, AffixRoll, BaseDefenseRoll};
use d2r_core::domain::item::editor::ItemEditor;
use d2r_core::domain::item::entity::D2rV3AuxiliaryData;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::subdomains::affix::RareAffixSegment;
use d2r_core::domain::item::{Item, ItemBuilder, ItemHeader, ItemQuality};
use d2r_core::domain::stats::ItemProperty;
use d2r_core::item::HuffmanTree;
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy, manufacture_v3_item,
};
use d2r_core::save::{Save, map_core_sections, rebuild_item_section, recalculate_checksum};
use d2r_macros::{invariant_test, settled_contract_test};

const CARRIER: &[u8] =
    include_bytes!("fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_FreshStart.d2s");
const NAMES: [u8; 2] = [168, 61];
const ID: u32 = 0x6a08_17c9;

fn base(code: &str) -> ItemBuilder {
    ItemBuilder::new()
        .header(ItemHeader {
            flags: 8_388_624,
            is_identified: true,
            ..Default::default()
        })
        .code(format!("{code} "))
        .version(101)
        .identity(ID, 20)
        .placement(0, 0, 0, 0, 4)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(5),
            ..Default::default()
        })
}

fn suffix(id: u16) -> [Option<AffixChoice>; 6] {
    [
        None,
        Some(AffixChoice::new(id, AffixRoll::Maximum)),
        None,
        None,
        None,
        None,
    ]
}

fn explicit_ring(strength: i32) -> Item {
    // Source rows 80, 214 and 378 plus the V3 stat widths and biases.
    // This fixture shares the wire writer with the generated item.
    base("rin")
        .quality(ItemQuality::Crafted)
        .rare_affixes(RareAffixSegment {
            names: NAMES.map(Some),
            affixes: [Some(214), Some(378), None, None, None, None],
        })
        .properties(vec![
            ItemProperty::new(
                0,
                "strength".into(),
                0,
                32 + strength,
                strength,
                Default::default(),
            ),
            ItemProperty::new(7, "maxhp".into(), 0, 52, 20, Default::default()),
            ItemProperty::new(11, "maxstamina".into(), 0, 43, 11, Default::default()),
            ItemProperty::new(60, "lifedrainmindam".into(), 0, 3, 3, Default::default()),
            ItemProperty::new(511, "terminator".into(), 0, 0, 0, Default::default()),
        ])
        .properties_complete(true)
        .build()
}

fn bits_at(bytes: &[u8], item: &Item) -> Vec<bool> {
    (item.range.start..item.range.end)
        .map(|pos| bytes[pos as usize / 8] & (1 << (pos % 8)) != 0)
        .collect()
}

fn profile(item: &Item) -> Vec<(u32, u32, i32, i32)> {
    item.properties
        .iter()
        .map(|p| (p.stat_id, p.param, p.raw_value, p.value))
        .collect()
}

fn sturdy_and_self_repair() -> [Option<AffixChoice>; 6] {
    let mut choices = suffix(402);
    choices[0] = Some(AffixChoice::new(143, AffixRoll::Values(vec![(1, 17)])));
    choices
}

#[settled_contract_test]
fn crafted_defense_counts_fixed_and_selected_sources_independently() {
    for (code, recipe, choices, defense, bonus) in [
        ("hbt", 92, suffix(402), 16, Some(10)),
        ("hbt", 92, sturdy_and_self_repair(), 17, Some(27)),
        ("lbt", 83, sturdy_and_self_repair(), 4, Some(17)),
        ("lbt", 83, suffix(402), 2, None),
    ] {
        let huffman = HuffmanTree::new();
        let made = base(code)
            .quality(ItemQuality::Normal)
            .generated_base_physical(Some(BaseDefenseRoll::Minimum), None)
            .unwrap()
            .generated_crafted_template(recipe, &AffixRoll::Minimum, NAMES, choices)
            .unwrap()
            .build();
        let save = rebuild_item_section(CARRIER, &[made], &huffman, false).unwrap();
        let parsed = PlayerItemStream::read(&save, &huffman).unwrap();
        assert_eq!(parsed.dialect, ItemStreamDialect::D2rV3);
        let item = &parsed.items[0];
        assert_eq!(item.quality, Some(ItemQuality::Crafted));
        assert_eq!(item.defense, Some(defense), "{code} recipe {recipe}");
        assert_eq!(
            item.properties
                .iter()
                .find(|p| p.stat_id == 16)
                .map(|p| p.value),
            bonus
        );
    }

    let generated = base("hbt")
        .quality(ItemQuality::Normal)
        .generated_base_physical(None, None)
        .unwrap();
    let craft = |host: ItemBuilder, choices| {
        host.generated_crafted_template(92, &AffixRoll::Minimum, NAMES, choices)
            .unwrap()
    };
    let crafted = craft(generated.clone(), sturdy_and_self_repair());
    assert_eq!(
        craft(crafted.clone(), sturdy_and_self_repair())
            .build()
            .defense,
        Some(17)
    );
    assert_eq!(craft(crafted, suffix(402)).build().defense, Some(16));
    let explicit = ItemBuilder::with_item(generated.build());
    assert_eq!(
        craft(explicit, sturdy_and_self_repair()).build().defense,
        Some(15)
    );

    let ethereal = base("hbt")
        .quality(ItemQuality::Normal)
        .generated_ethereal_base_physical(None, None, None)
        .unwrap();
    assert_eq!(
        craft(ethereal.clone(), suffix(402)).build().defense,
        Some(23)
    );
    assert_eq!(
        craft(ethereal, sturdy_and_self_repair()).build().defense,
        Some(25)
    );
}

#[invariant_test]
fn forge_crafted_defense_matches_the_source_order_item_and_keeps_the_carrier() {
    let huffman = HuffmanTree::new();
    let spec = ManufactureItemSpec {
        code: "hbt".into(),
        kind: ManufactureKind::ManufactureCrafted {
            recipe_id: 92,
            prefix_ids: vec![143],
            suffix_ids: vec![402],
        },
        roll: ManufactureRollPolicy::RollMinimum,
        item_level: Some(20),
        quantity: None,
        ethereal: false,
        sockets: None,
        staffmods: Vec::new(),
        automagic_row_id: None,
        graphics: None,
    };
    let mut generated = manufacture_v3_item(&spec, ID).unwrap();
    generated.set_owner_bucket(4, 0, 0);
    assert!(generated.bits.is_empty() && generated.segments.is_empty());

    // Recipe 92 and prefix 143 both use function 2. The saved defense is 15 + 2.
    let mut expected = base("hbt")
        .quality(ItemQuality::Normal)
        .generated_base_physical(None, None)
        .unwrap()
        .quality(ItemQuality::Crafted)
        .rare_affixes(RareAffixSegment {
            names: NAMES.map(Some),
            affixes: [Some(143), Some(402), None, None, None, None],
        })
        .properties(
            [
                (16, "item_armor_percent", 20, 20),
                (34, "normal_damage_reduction", 1, 1),
                (35, "magic_damage_reduction", 1, 1),
                (39, "fireresist", 205, 5),
                (252, "item_replenish_durability", 3, 3),
                (511, "terminator", 0, 0),
            ]
            .into_iter()
            .map(|(id, name, raw, value)| {
                ItemProperty::new(id, name.into(), 0, raw, value, Default::default())
            })
            .collect(),
        )
        .properties_complete(true)
        .build();
    expected.set_defense(Some(17));
    let expected_bits = expected.to_bits_d2r_v3(&huffman).unwrap();
    let mut wrong = expected.clone();
    wrong.set_defense(Some(16));
    let wrong_bits = wrong.to_bits_d2r_v3(&huffman).unwrap();
    assert_eq!(wrong_bits.len(), expected_bits.len());
    assert_eq!(
        wrong_bits
            .iter()
            .zip(&expected_bits)
            .filter(|(a, b)| a != b)
            .count(),
        1
    );

    let before = PlayerItemStream::read(CARRIER, &huffman).unwrap().items;
    let mut items = before.clone();
    items.push(generated);
    let save = rebuild_item_section(CARRIER, &items, &huffman, false).unwrap();
    let mut after = PlayerItemStream::read(&save, &huffman).unwrap().items;
    assert_eq!(after.len(), before.len() + 1);
    let armor = after.pop().unwrap();
    assert_eq!(armor.id, Some(ID));
    assert_eq!(armor.quality, Some(ItemQuality::Crafted));
    assert_eq!(armor.rare_affixes, expected.rare_affixes);
    assert_eq!(armor.defense, expected.defense);
    assert_eq!(profile(&armor), profile(&expected));
    assert_eq!(bits_at(&save, &armor), expected_bits);
    for (old, current) in before.iter().zip(&after) {
        assert_eq!(bits_at(CARRIER, old), bits_at(&save, current));
    }
    assert_eq!(
        rebuild_item_section(&save, &after, &huffman, false).unwrap(),
        CARRIER
    );
}

#[invariant_test]
fn craft_insert_edit_and_restore_blood_ring_on_v3_carrier() {
    let huffman = HuffmanTree::new();
    let mut choices = suffix(378);
    choices[0] = Some(AffixChoice::new(214, AffixRoll::Minimum));
    let crafted = base("rin")
        .generated_crafted_template(
            80,
            &AffixRoll::Values(vec![(1, 3), (2, 20), (3, 5)]),
            NAMES,
            choices,
        )
        .unwrap()
        .build();
    assert!(crafted.bits.is_empty() && crafted.segments.is_empty() && crafted.gap_bits.is_empty());
    assert_eq!((crafted.range.start, crafted.range.end), (0, 0));
    let expected = explicit_ring(7);
    let expected_bits = expected.to_bits_d2r_v3(&huffman).unwrap();
    assert_eq!(profile(&crafted), profile(&expected));
    assert_eq!(crafted.to_bits_d2r_v3(&huffman).unwrap(), expected_bits);

    let before = PlayerItemStream::read(CARRIER, &huffman).unwrap();
    assert_eq!(before.dialect, ItemStreamDialect::D2rV3);
    let mut grid = InventoryGrid::new_stash();
    for item in &before.items {
        assert_ne!(item.id, Some(ID));
        if item.header.mode == 0 && item.header.page == 4 {
            let (w, h) = get_item_size(&item.code);
            assert!(grid.occupy(item.header.x, item.header.y, w, h));
        }
    }
    assert!(grid.occupy(0, 0, 1, 1));
    let mut items = before.items.clone();
    items.push(crafted);
    let inserted = rebuild_item_section(CARRIER, &items, &huffman, false).unwrap();
    let parsed = PlayerItemStream::read(&inserted, &huffman).unwrap();
    assert_eq!(parsed.dialect, ItemStreamDialect::D2rV3);
    assert_eq!(parsed.items.len(), before.items.len() + 1);
    let ring = parsed.items.last().unwrap();
    assert_eq!(ring.id, Some(ID));
    assert_eq!(ring.quality, Some(ItemQuality::Crafted));
    assert_eq!(ring.rare_affixes, expected.rare_affixes);
    assert_eq!(profile(ring), profile(&expected));
    assert_eq!(bits_at(&inserted, ring), expected_bits);
    for (old, new) in before.items.iter().zip(&parsed.items) {
        assert_eq!(bits_at(CARRIER, old), bits_at(&inserted, new));
    }
    let old_map = map_core_sections(CARRIER).unwrap();
    let new_map = map_core_sections(&inserted).unwrap();
    let jm = old_map.first_jm();
    assert_eq!(jm, new_map.first_jm());
    assert_eq!(
        u16::from_le_bytes(inserted[jm + 2..jm + 4].try_into().unwrap()) as usize,
        parsed.items.len()
    );
    for offset in 0..jm {
        if !(FILE_SIZE_OFFSET..FILE_SIZE_OFFSET + 4).contains(&offset)
            && !(CHECKSUM_OFFSET..CHECKSUM_OFFSET + 4).contains(&offset)
        {
            assert_eq!(CARRIER[offset], inserted[offset], "byte {offset}");
        }
    }
    assert_eq!(
        &CARRIER[old_map.jm_positions[1]..],
        &inserted[new_map.jm_positions[1]..]
    );
    assert_eq!(inserted.len() - CARRIER.len(), expected_bits.len() / 8);
    let save = Save::from_bytes(&inserted).unwrap();
    assert_eq!(save.header.file_size as usize, inserted.len());
    assert_eq!(
        save.header.checksum,
        recalculate_checksum(&inserted).unwrap()
    );

    let mut items = parsed.items;
    let range = items.last().unwrap().range;
    ItemEditor::new(items.last_mut().unwrap()).set_stat(0, 8);
    let edited = rebuild_item_section(&inserted, &items, &huffman, false).unwrap();
    let mut parsed_edit = PlayerItemStream::read(&edited, &huffman).unwrap().items;
    let ring = parsed_edit.last_mut().unwrap();
    assert_eq!(ring.range, range);
    let expected_edit = explicit_ring(8);
    assert_eq!(profile(ring), profile(&expected_edit));
    assert_eq!(
        bits_at(&edited, ring),
        expected_edit.to_bits_d2r_v3(&huffman).unwrap()
    );
    let mut changed_bits = 0;
    for (offset, (&old, &new)) in inserted.iter().zip(&edited).enumerate() {
        if (CHECKSUM_OFFSET..CHECKSUM_OFFSET + 4).contains(&offset) || old == new {
            continue;
        }
        assert!((range.start / 8..range.end / 8).contains(&(offset as u64)));
        changed_bits += (old ^ new).count_ones();
    }
    assert_eq!(changed_bits, (39_u8 ^ 40).count_ones());
    assert_eq!(edited.len(), inserted.len());
    ItemEditor::new(ring).set_stat(0, 7);
    assert_eq!(
        rebuild_item_section(&edited, &parsed_edit, &huffman, false).unwrap(),
        inserted
    );
    parsed_edit.pop();
    assert_eq!(
        rebuild_item_section(&inserted, &parsed_edit, &huffman, false).unwrap(),
        CARRIER
    );

    if let Some(dir) = std::env::var_os("ORTHO_CRAFTED_PROOF_DIR") {
        let path = std::path::PathBuf::from(dir).join("crafted-blood-ring.d2s");
        use std::io::Write;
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
fn crafted_base_selectors_and_non_scalar_recipe_effects() {
    let axe = base("9ha")
        .generated_crafted_template(81, &AffixRoll::Maximum, NAMES, suffix(383))
        .unwrap()
        .build();
    assert_eq!(
        axe.properties
            .iter()
            .filter(|p| matches!(p.stat_id, 17 | 18))
            .map(|p| (p.stat_id, p.value))
            .collect::<Vec<_>>(),
        [(17, 60), (18, 60)]
    );
    let gloves = base("uvg")
        .generated_crafted_template(75, &AffixRoll::Maximum, NAMES, suffix(383))
        .unwrap()
        .build();
    assert!(
        gloves
            .properties
            .iter()
            .any(|p| p.stat_id == 136 && p.value == 10)
    );
    let mut prefix = [None, None, None, None, None, None];
    prefix[0] = Some(AffixChoice::new(214, AffixRoll::Minimum));
    let amulet = base("amu")
        .generated_crafted_template(79, &AffixRoll::Maximum, NAMES, prefix)
        .unwrap()
        .build();
    assert!(
        amulet
            .properties
            .iter()
            .any(|p| p.stat_id == 96 && p.value == 10)
    );
    let helm = base("uhl")
        .generated_crafted_template(64, &AffixRoll::Minimum, NAMES, suffix(328))
        .unwrap()
        .build();
    assert!(
        helm.properties
            .iter()
            .any(|p| { p.stat_id == 201 && p.param == (44 << 6) | 4 && p.value == 5 })
    );
}

#[settled_contract_test]
fn crafted_rejects_invalid_recipe_choices() {
    let reject = |host: ItemBuilder, id, fixed: &AffixRoll, choices| {
        host.generated_crafted_template(id, fixed, NAMES, choices)
            .err()
            .unwrap()
            .code
    };
    assert_eq!(
        reject(base("rin"), 999, &AffixRoll::Minimum, suffix(378)),
        "unknown_crafted_recipe"
    );
    assert_eq!(
        reject(base("amu"), 80, &AffixRoll::Minimum, suffix(378)),
        "ineligible_crafted_base"
    );
    assert_eq!(
        reject(base("tgl"), 75, &AffixRoll::Minimum, suffix(383)),
        "ineligible_crafted_base"
    );
    assert_eq!(
        reject(base("rin"), 80, &AffixRoll::Minimum, Default::default()),
        "crafted_affix_count"
    );
    assert_eq!(
        reject(
            base("rin"),
            80,
            &AffixRoll::Minimum,
            std::array::from_fn(|_| Some(AffixChoice::new(378, AffixRoll::Minimum)))
        ),
        "crafted_affix_count"
    );
    assert_eq!(
        reject(
            base("rin").is_compact(true),
            80,
            &AffixRoll::Minimum,
            suffix(378)
        ),
        "unsupported_item_context"
    );
    let mut hidden = base("rin").build();
    ItemEditor::new(&mut hidden).set_identified(false);
    assert_eq!(
        reject(
            ItemBuilder::with_item(hidden),
            80,
            &AffixRoll::Minimum,
            suffix(378)
        ),
        "unsupported_item_context"
    );
    assert_eq!(
        reject(
            base("rin"),
            80,
            &AffixRoll::Values(vec![(1, 3), (2, 20), (3, 6)]),
            suffix(378)
        ),
        "roll_out_of_range"
    );
    let mut duplicated = suffix(378);
    duplicated[3] = Some(AffixChoice::new(379, AffixRoll::Minimum));
    assert_eq!(
        reject(base("rin"), 80, &AffixRoll::Minimum, duplicated),
        "duplicate_affix_group"
    );
}
