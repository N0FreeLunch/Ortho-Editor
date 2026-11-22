use crate::domain::inventory::{InventoryGrid, get_item_size};
use crate::domain::item::ItemBuilder;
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
fn bonus_lists(attack: i32, dex: i32) -> Vec<Vec<ItemProperty>> {
    vec![
        vec![property(19, 0, attack), term()],
        vec![property(2, 0, dex), term()],
    ]
}
fn unique_stage(speed: i32) -> Item {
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
            property(93, 0, speed),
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
fn set_stage(main: i32, attack: i32, dex: i32) -> Item {
    let mut item = base("tgl ", ItemQuality::Set)
        .unique_or_set_id(Some(57))
        .properties(vec![property(7, 0, main), property(93, 0, 10), term()])
        .properties_complete(true)
        .d2r_v3_set_data([true, true, false, false, false], bonus_lists(attack, dex))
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
    if let Some(dir) = std::env::var_os("ORTHO_IDENTIFIED_MANUFACTURE_PROOF_DIR") {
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
fn exercise(
    name: &str,
    key: usize,
    recipe: fn() -> Item,
    expected_bits: usize,
    set_lists: usize,
    stat_id: u32,
    target_value: i32,
) {
    let source = fixture(key);
    let carrier = fixture(2);
    let original = &source.items[0];
    let h = HuffmanTree::new();
    assert_eq!(original.range.start, 7256);
    assert_eq!(original.range.end, 7256 + expected_bits as u64);
    let mut generated = recipe();
    assert!(generated.header.is_identified && generated.is_identified);
    assert!(
        generated
            .body
            .d2r_v3_auxiliary
            .as_ref()
            .unwrap()
            .concealed_stats
            .is_none()
    );
    let staged = generated.to_bits_d2r_v3(&h).unwrap();
    assert_eq!(staged.len(), expected_bits);
    assert_ne!(staged, span(&source.bytes, original));
    generated.edit().set_stat(stat_id, target_value).commit();
    assert_eq!(
        generated
            .properties
            .iter()
            .chain(generated.set_attributes.iter().flatten())
            .find(|p| p.stat_id == stat_id)
            .unwrap()
            .value,
        target_value
    );
    for _ in 0..2 {
        generated.edit().set_stat(stat_id, target_value).commit();
        assert_eq!(
            generated.to_bits_d2r_v3(&h).unwrap(),
            span(&source.bytes, original)
        );
    }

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
    emit(&format!("{name}-proof.json"),&serde_json::to_vec_pretty(&json!({"name":name,"stat_id":stat_id,"target_value":target_value,"identified_throughout":true,"same_length_staging_control_rejected":true,"target_bits":expected_bits,"target_exact_before_and_after_insertion":true,"source_recipe_arguments":0,"source_cache_bits_used":0,"canonical_padding_generated":true,"set_lists":set_lists,"children":0,"carrier_roots_before":8,"carrier_roots_after":9,"collateral_exact":8,"prefix_except_integrity_and_count_exact":true,"suffix_exact":true,"own_save_exact":true,"inverse_carrier_exact":true,"semantic_exact":true,"game_confirmation":"unobserved"})).unwrap());
}

fn stage_unique() -> Item {
    unique_stage(29)
}
fn stage_set_main() -> Item {
    set_stage(19, 50, 10)
}
fn stage_set_attack() -> Item {
    set_stage(20, 49, 10)
}
fn stage_set_dexterity() -> Item {
    set_stage(20, 50, 9)
}
#[invariant_test]
fn identified_unique_main_recipe_matches_reference_after_edit() {
    exercise("unique-main", 0, stage_unique, 336, 0, 93, 30);
}
#[invariant_test]
fn identified_set_main_recipe_matches_reference_after_edit() {
    exercise("set-main", 1, stage_set_main, 264, 2, 7, 20);
}
#[invariant_test]
fn identified_set_attack_recipe_matches_reference_after_edit() {
    exercise("set-attack", 1, stage_set_attack, 264, 2, 19, 50);
}
#[invariant_test]
fn identified_set_dexterity_recipe_matches_reference_after_edit() {
    exercise("set-dexterity", 1, stage_set_dexterity, 264, 2, 2, 10);
}
#[settled_contract_test]
fn coherent_optional_and_conflicting_bonus_mirrors_keep_their_contracts() {
    use crate::domain::vo::ItemStatValue;
    for mode in 0..3 {
        let mut item = set_stage(20, 49, 10);
        item.set_attributes[0][0].param = 7;
        item.set_attributes[0][0].range.start = 100;
        item.set_attributes[0][0].range.end = 117;
        item.set_attributes[0][0].is_opaque = true;
        item.set_attributes[0][0].opaque_bits = Some(vec![true, false, true]);
        item.runeword_attributes = vec![item.set_attributes[0][0].clone()];
        item.stats.set_attributes = item.set_attributes.clone();
        item.stats.runeword_attributes = item.runeword_attributes.clone();
        if mode == 1 {
            item.stats.set_attributes.clear();
            item.stats.runeword_attributes.clear();
        }
        if mode == 2 {
            item.stats.set_attributes[0][0].value = 99;
            item.stats.runeword_attributes[0].value = 99;
        }
        let before = item.stats.clone();
        let mut expected = item.set_attributes[0][0].clone();
        expected.value = 50;
        expected.raw_value = 50;
        assert!(item.set_property_value(19, ItemStatValue::new(50).unwrap()));
        assert_eq!(item.set_attributes[0][0], expected);
        assert_eq!(item.runeword_attributes[0], expected);
        if mode == 0 {
            assert_eq!(item.stats.set_attributes, item.set_attributes);
            assert_eq!(item.stats.runeword_attributes, item.runeword_attributes);
        } else {
            assert_eq!(item.stats.set_attributes, before.set_attributes);
            assert_eq!(item.stats.runeword_attributes, before.runeword_attributes);
        }
    }
    let mut conflict = set_stage(20, 49, 10);
    conflict.stats.set_attributes[0][0].value = 99;
    let held = conflict.stats.set_attributes.clone();
    assert!(conflict.set_property_value(19, ItemStatValue::new(50).unwrap()));
    assert_eq!(conflict.stats.set_attributes, held);
    assert!(conflict.to_bits_d2r_v3(&HuffmanTree::new()).is_err());
    controls("bonus-alias", 4);
}
#[settled_contract_test]
fn unsupported_contexts_missing_ids_and_concealed_payload_are_unchanged() {
    use crate::domain::vo::ItemStatValue;
    for mode in 0..5 {
        let mut item = set_stage(20, 49, 10);
        match mode {
            0 => item.header.is_compact = true,
            1 => item.header.save_is_alpha = true,
            2 => item.body.d2r_v3_auxiliary.as_mut().unwrap().save_version = 99,
            3 => item.body.d2r_v3_auxiliary = None,
            4 => {
                item.body.d2r_v3_auxiliary.as_mut().unwrap().concealed_stats =
                    Some(Box::new(ItemStats::default()))
            }
            _ => unreachable!(),
        }
        let held = item.stats.set_attributes.clone();
        let auxiliary = item.body.d2r_v3_auxiliary.clone();
        let _ = item.set_property_value(19, ItemStatValue::new(50).unwrap());
        assert_eq!(item.stats.set_attributes, held);
        assert_eq!(item.body.d2r_v3_auxiliary, auxiliary);
    }
    let mut missing = set_stage(20, 50, 10);
    missing.bits = vec![RecordedBit {
        bit: true,
        offset: 7,
    }];
    let held = missing.clone();
    assert!(!missing.set_property_value(9999, ItemStatValue::new(1).unwrap()));
    assert_eq!(missing, held);
    let mut concealed = set_stage(20, 50, 10);
    concealed.edit().set_identified(false).commit();
    let held = concealed.clone();
    assert!(!concealed.set_property_value(19, ItemStatValue::new(50).unwrap()));
    assert_eq!(concealed, held);
    controls("context-and-missing", 7);
}
