use super::ItemBuilder;
use crate::domain::inventory::{InventoryGrid, get_item_size};
use crate::domain::item::{
    Item, ItemEditorExt, ItemHeader, ItemQuality, RecordedBit,
    entity::D2rV3AuxiliaryData,
    stream::{ItemContainer, ItemStreamDialect, PlayerItemStream},
};
use crate::domain::stats::{ItemProperty, ItemStats};
use crate::item::HuffmanTree;
use crate::save::{self, Save};
use d2r_macros::{invariant_test, settled_contract_test};
use serde_json::json;
use std::sync::OnceLock;

struct Fixture {
    bytes: Vec<u8>,
    items: Vec<Item>,
}
fn fixture(key: usize) -> &'static Fixture {
    static UNIQUE: OnceLock<Fixture> = OnceLock::new();
    static SET: OnceLock<Fixture> = OnceLock::new();
    static CARRIER: OnceLock<Fixture> = OnceLock::new();
    let (cell, path, count) = match key {
        0 => (
            &UNIQUE,
            "gameplay/items/NEC_ITEM_Unique_Coldkill_9ha.d2s",
            1,
        ),
        1 => (&SET, "gameplay/items/NEC_ITEM_Set_ArcticMitts_tgl.d2s", 1),
        2 => (
            &CARRIER,
            "gameplay/normal/act1/TESTASSASSIN_Act1_FreshStart.d2s",
            8,
        ),
        _ => panic!("Undeclared fixture"),
    };
    cell.get_or_init(|| {
        let _ = dotenvy::dotenv();
        let root = std::env::var_os("D2R_CORE_PATH")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| env!("CARGO_MANIFEST_DIR").into());
        let bytes = std::fs::read(root.join("tests/fixtures/savegames").join(path)).unwrap();
        let stream = PlayerItemStream::read(&bytes, &HuffmanTree::new()).unwrap();
        assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
        assert_eq!(stream.items.len(), count);
        Fixture {
            bytes,
            items: stream.items,
        }
    })
}

fn property(id: u32, param: u32, value: i32) -> ItemProperty {
    let cost = crate::data::stat_costs::STAT_COSTS
        .iter()
        .find(|c| c.id == id)
        .unwrap();
    ItemProperty::new(
        id,
        cost.name.into(),
        param,
        value.checked_add(cost.save_add).unwrap(),
        value,
        Default::default(),
    )
}
fn term() -> ItemProperty {
    let width = crate::data::generated::layout_policy::LEGACY_PROPERTY_STREAM_POLICY.stat_id_bits;
    ItemProperty::new(
        (1 << width) - 1,
        "terminator".into(),
        0,
        0,
        0,
        Default::default(),
    )
}
fn base(code: &str, quality: ItemQuality) -> ItemBuilder {
    ItemBuilder::new()
        .header(ItemHeader {
            flags: 8388624,
            version: 101,
            is_identified: true,
            ..Default::default()
        })
        .code(code)
        .placement(0, 0, 0, 0, 4)
        .quality(quality)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(5),
            ..Default::default()
        })
}
fn bonus_lists() -> Vec<Vec<ItemProperty>> {
    vec![
        vec![property(19, 0, 50), term()],
        vec![property(2, 0, 10), term()],
    ]
}
fn recipe_unique() -> Item {
    let mut item = base("9ha ", ItemQuality::Unique)
        .unique_or_set_id(Some(129))
        .properties(vec![
            property(17, 0, 161),
            property(18, 0, 161),
            property(43, 0, 15),
            property(44, 0, 15),
            property(54, 0, 40),
            property(55, 0, 40),
            property(56, 0, 50),
            property(93, 0, 30),
            property(198, 2890, 10),
            property(201, 2821, 10),
            term(),
        ])
        .properties_complete(true)
        .build();
    item.set_id(Some(3505484520));
    item.set_level(Some(52));
    item.edit().set_durability(26, 28).commit();
    item
}
fn recipe_set() -> Item {
    let mut item = base("tgl ", ItemQuality::Set)
        .unique_or_set_id(Some(57))
        .properties(vec![property(7, 0, 20), property(93, 0, 10), term()])
        .properties_complete(true)
        .d2r_v3_set_data([true, true, false, false, false], bonus_lists())
        .unwrap()
        .build();
    item.set_id(Some(456936841));
    item.set_level(Some(40));
    item.edit().set_defense(10).set_durability(13, 18).commit();
    item
}
fn span(bytes: &[u8], item: &Item) -> Vec<bool> {
    (item.range.start..item.range.end)
        .map(|p| bytes[p as usize / 8] & (1 << (p % 8)) != 0)
        .collect()
}
fn properties_equal(a: &[ItemProperty], b: &[ItemProperty]) {
    assert_eq!(a.len(), b.len());
    for (a, b) in a.iter().zip(b) {
        assert_eq!(
            (a.stat_id, a.param, a.raw_value, a.value, a.is_opaque),
            (b.stat_id, b.param, b.raw_value, b.value, b.is_opaque)
        );
        assert_eq!(a.opaque_bits, b.opaque_bits);
        assert_eq!(a.maturity, b.maturity);
    }
}
fn semantic_equal(actual: &Item, expected: &Item) {
    assert_eq!(actual.header, expected.header);
    assert_eq!(actual.body, expected.body);
    assert_eq!(actual.unique_id, expected.unique_id);
    assert_eq!(actual.sockets, expected.sockets);
    assert_eq!(actual.set_list_count, expected.set_list_count);
    assert_eq!(actual.set_attributes.len(), expected.set_attributes.len());
    properties_equal(&actual.properties, &expected.properties);
    properties_equal(&actual.stats.properties, &expected.stats.properties);
    for (a, b) in actual.set_attributes.iter().zip(&expected.set_attributes) {
        properties_equal(a, b);
    }
    assert_eq!(
        actual.stats.set_attributes.len(),
        expected.stats.set_attributes.len()
    );
    assert!(actual.properties_complete && expected.properties_complete);
    assert!(actual.socketed_items.is_empty() && expected.socketed_items.is_empty());
    assert!(!actual.is_opaque() && !actual.is_semi_opaque());
}
fn integrity(bytes: &[u8]) {
    let s = Save::from_bytes(bytes).unwrap();
    assert_eq!(s.header.file_size as usize, bytes.len());
    assert_eq!(
        s.header.checksum,
        save::recalculate_checksum(bytes).unwrap()
    );
}
fn emit(name: &str, bytes: &[u8]) {
    if let Some(dir) = std::env::var_os("ORTHO_UNIQUE_SET_PROOF_DIR") {
        use std::io::Write;
        let dir = std::path::PathBuf::from(dir);
        assert!(dir.is_absolute() && dir.is_dir());
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dir.join(name))
            .unwrap()
            .write_all(bytes)
            .unwrap();
    }
}
fn controls(name: &str, count: usize) {
    emit(
        &format!("{name}-controls.json"),
        &serde_json::to_vec_pretty(&json!({"name":name,"count":count,"game_witnesses_added":0}))
            .unwrap(),
    );
}
fn exercise(name: &str, key: usize, recipe: fn() -> Item, expected_bits: usize, set_lists: usize) {
    let source = fixture(key);
    let carrier = fixture(2);
    let original = &source.items[0];
    let h = HuffmanTree::new();
    assert_eq!(original.range.start, 7256);
    assert_eq!(original.range.end, 7256 + expected_bits as u64);
    let generated = recipe();
    assert!(
        generated.bits.is_empty() && generated.segments.is_empty() && generated.gap_bits.is_empty()
    );
    assert_eq!(
        (
            generated.range.start,
            generated.range.end,
            generated.total_bits
        ),
        (0, 0, 0)
    );
    assert!(
        generated
            .body
            .d2r_v3_auxiliary
            .as_ref()
            .unwrap()
            .alignment_padding
            .is_none()
    );
    assert_eq!(generated.set_attributes.len(), set_lists);
    assert_eq!(generated.stats.set_attributes.len(), set_lists);
    let expected = span(&source.bytes, original);
    let encoded = generated.to_bits_d2r_v3(&h).unwrap();
    assert_eq!(encoded.len(), expected_bits);
    assert_eq!(encoded, expected);
    let own = save::rebuild_item_section(&source.bytes, &[generated.clone()], &h, false).unwrap();
    integrity(&own);
    assert_eq!(own, source.bytes);
    let own_parsed = PlayerItemStream::read(&own, &h).unwrap();
    semantic_equal(&own_parsed.items[0], original);

    let mut grid = InventoryGrid::new_stash();
    for item in &carrier.items {
        let position = ItemStreamDialect::D2rV3.placement(item);
        assert_ne!(position.container, ItemContainer::Unknown);
        if position.container == ItemContainer::Stash {
            let (w, h) = get_item_size(item.code());
            assert_eq!(
                grid.bitboard_collision_u128(position.x, position.y, w, h),
                Some(false)
            );
            assert!(grid.occupy(position.x, position.y, w, h));
        }
    }
    let position = ItemStreamDialect::D2rV3.placement(&generated);
    assert_eq!(position.container, ItemContainer::Stash);
    let (width, height) = get_item_size(generated.code());
    assert_eq!(
        grid.bitboard_collision_u128(position.x, position.y, width, height),
        Some(false)
    );
    let mut inserted = carrier.items.clone();
    inserted.push(generated);
    let forward = save::rebuild_item_section(&carrier.bytes, &inserted, &h, false).unwrap();
    integrity(&forward);
    let parsed = PlayerItemStream::read(&forward, &h).unwrap();
    assert_eq!(parsed.dialect, ItemStreamDialect::D2rV3);
    assert_eq!(parsed.items.len(), 9);
    let target = &parsed.items[8];
    assert_eq!(span(&forward, target), expected);
    semantic_equal(target, original);
    for (a, b) in carrier.items.iter().zip(&parsed.items) {
        assert_eq!(span(&carrier.bytes, a), span(&forward, b));
    }
    let start = carrier.items[0].range.start as usize / 8;
    assert_eq!(&carrier.bytes[..8], &forward[..8]);
    assert_eq!(&carrier.bytes[16..start - 2], &forward[16..start - 2]);
    assert_eq!(
        u16::from_le_bytes(carrier.bytes[start - 2..start].try_into().unwrap()),
        8
    );
    assert_eq!(
        u16::from_le_bytes(forward[start - 2..start].try_into().unwrap()),
        9
    );
    let old_end = carrier.items.last().unwrap().range.end as usize / 8;
    let new_end = target.range.end as usize / 8;
    assert_eq!(&carrier.bytes[old_end..], &forward[new_end..]);
    let inverse = save::rebuild_item_section(&forward, &parsed.items[..8], &h, false).unwrap();
    integrity(&inverse);
    assert_eq!(inverse, carrier.bytes);
    let reparsed = PlayerItemStream::read(&inverse, &h).unwrap();
    assert_eq!(reparsed.items.len(), 8);
    emit(&format!("{name}-own.d2s"), &own);
    emit(&format!("{name}-inserted.d2s"), &forward);
    emit(&format!("{name}-inverse.d2s"), &inverse);
    emit(&format!("{name}-proof.json"),&serde_json::to_vec_pretty(&json!({"name":name,"target_bits":expected_bits,"target_exact_before_and_after_insertion":true,"source_recipe_arguments":0,"source_cache_bits_used":0,"canonical_padding_generated":true,"set_lists":set_lists,"children":0,"carrier_roots_before":8,"carrier_roots_after":9,"collateral_exact":8,"prefix_except_integrity_and_count_exact":true,"suffix_exact":true,"own_save_exact":true,"inverse_carrier_exact":true,"semantic_exact":true,"game_confirmation":"unobserved"})).unwrap());
}

#[invariant_test]
fn manufacture_unique_weapon_and_insert_into_progression_save() {
    exercise("unique", 0, recipe_unique, 336, 0);
}
#[invariant_test]
fn manufacture_set_armor_and_insert_two_bonus_lists() {
    exercise("set", 1, recipe_set, 264, 2);
}

#[settled_contract_test]
fn new_builder_inputs_obey_changed_and_noop_cache_contracts() {
    let mut unique = recipe_unique();
    unique.bits = vec![RecordedBit {
        offset: 77,
        bit: true,
    }];
    let same = ItemBuilder::with_item(unique.clone())
        .unique_or_set_id(Some(129))
        .build();
    assert_eq!(same.bits, unique.bits);
    let changed = ItemBuilder::with_item(unique)
        .unique_or_set_id(Some(130))
        .build();
    assert!(changed.bits.is_empty());
    assert_eq!(changed.unique_id, Some(130));
    let mut set = recipe_set();
    set.bits = vec![RecordedBit {
        offset: 77,
        bit: true,
    }];
    let flags = [true, true, false, false, false];
    let same = ItemBuilder::with_item(set.clone())
        .d2r_v3_set_data(flags, bonus_lists())
        .unwrap()
        .build();
    assert_eq!(same.bits, set.bits);
    let sparse = ItemBuilder::with_item(set.clone())
        .d2r_v3_set_data([true, false, true, false, false], bonus_lists())
        .unwrap()
        .build();
    assert!(sparse.bits.is_empty());
    let mut lists = bonus_lists();
    lists[0][0] = property(19, 0, 51);
    let changed = ItemBuilder::with_item(set)
        .d2r_v3_set_data(flags, lists)
        .unwrap()
        .build();
    assert!(changed.bits.is_empty());
    assert_eq!(changed.set_list_count, 2);
    assert_eq!(changed.set_attributes, changed.stats.set_attributes);
    assert_eq!(changed.set_attributes[0][0].value, 51);
    controls("cache", 5);
}

#[settled_contract_test]
fn identified_set_data_rejects_six_invalid_contexts() {
    let missing = ItemBuilder::new().header(ItemHeader {
        is_identified: true,
        quality: Some(ItemQuality::Set),
        ..Default::default()
    });
    assert!(
        missing
            .d2r_v3_set_data([true, true, false, false, false], bonus_lists())
            .is_err()
    );
    assert!(
        base("tgl ", ItemQuality::Normal)
            .d2r_v3_set_data([true, true, false, false, false], bonus_lists())
            .is_err()
    );
    let hidden = base("tgl ", ItemQuality::Set).header(ItemHeader {
        quality: Some(ItemQuality::Set),
        is_identified: false,
        ..Default::default()
    });
    assert!(
        hidden
            .d2r_v3_set_data([true, true, false, false, false], bonus_lists())
            .is_err()
    );
    let alpha = base("tgl ", ItemQuality::Set).header(ItemHeader {
        quality: Some(ItemQuality::Set),
        is_identified: true,
        save_is_alpha: true,
        ..Default::default()
    });
    assert!(
        alpha
            .d2r_v3_set_data([true, true, false, false, false], bonus_lists())
            .is_err()
    );
    let concealed = base("tgl ", ItemQuality::Set).d2r_v3_auxiliary(D2rV3AuxiliaryData {
        save_version: 105,
        stored_in: Some(5),
        concealed_stats: Some(Box::new(ItemStats::default())),
        ..Default::default()
    });
    assert!(
        concealed
            .d2r_v3_set_data([true, true, false, false, false], bonus_lists())
            .is_err()
    );
    assert!(
        base("tgl ", ItemQuality::Set)
            .d2r_v3_set_data([true; 5], bonus_lists())
            .is_err()
    );
    controls("invalid-set", 6);
}

#[settled_contract_test]
fn four_same_length_negative_controls_fail_whole_target_oracle() {
    let h = HuffmanTree::new();
    let unique = fixture(0);
    let set = fixture(1);
    let expected_unique = span(&unique.bytes, &unique.items[0]);
    let expected_set = span(&set.bytes, &set.items[0]);
    let wrong_unique = ItemBuilder::with_item(recipe_unique())
        .unique_or_set_id(Some(130))
        .build()
        .to_bits_d2r_v3(&h)
        .unwrap();
    assert_eq!(wrong_unique.len(), expected_unique.len());
    assert_ne!(wrong_unique, expected_unique);
    let wrong_set = ItemBuilder::with_item(recipe_set())
        .unique_or_set_id(Some(58))
        .build()
        .to_bits_d2r_v3(&h)
        .unwrap();
    assert_eq!(wrong_set.len(), expected_set.len());
    assert_ne!(wrong_set, expected_set);
    let sparse = ItemBuilder::with_item(recipe_set())
        .d2r_v3_set_data([true, false, true, false, false], bonus_lists())
        .unwrap()
        .build()
        .to_bits_d2r_v3(&h)
        .unwrap();
    assert_eq!(sparse.len(), expected_set.len());
    assert_ne!(sparse, expected_set);
    let mut lists = bonus_lists();
    lists[0][0] = property(19, 0, 51);
    let wrong_value = ItemBuilder::with_item(recipe_set())
        .d2r_v3_set_data([true, true, false, false, false], lists)
        .unwrap()
        .build()
        .to_bits_d2r_v3(&h)
        .unwrap();
    assert_eq!(wrong_value.len(), expected_set.len());
    assert_ne!(wrong_value, expected_set);
    controls("same-length-negative", 4);
}

#[settled_contract_test]
fn missing_and_overflow_archetype_ids_reach_writer_guards() {
    let h = HuffmanTree::new();
    let width = crate::data::generated::layout_policy::D2rV3ExtendedPayloadWidths::UNIQUE_OR_SET_ID;
    assert!(width < 16);
    let overflow = 1u16 << width;
    for recipe in [recipe_unique as fn() -> Item, recipe_set as fn() -> Item] {
        for id in [None, Some(overflow)] {
            let mut cached = recipe();
            cached.bits = vec![RecordedBit {
                offset: 77,
                bit: true,
            }];
            let invalid = ItemBuilder::with_item(cached).unique_or_set_id(id).build();
            assert!(invalid.bits.is_empty());
            assert!(invalid.to_bits_d2r_v3(&h).is_err());
        }
    }
    controls("writer-id-guards", 4);
}
