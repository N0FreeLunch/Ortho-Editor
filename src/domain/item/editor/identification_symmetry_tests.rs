use super::ItemEditor;
use crate::domain::item::{
    Item, ItemBitRange,
    builder::ItemBuilder,
    entity::D2rV3AuxiliaryData,
    stream::{ItemStreamDialect, PlayerItemStream},
};
use crate::domain::stats::{ItemProperty, ItemStats, StatMaturityTier};
use crate::item::HuffmanTree;
use crate::save::{self, Save};
use d2r_macros::{invariant_test, settled_contract_test};
use serde_json::json;

const BLOOD_RAVEN: &str = "gameplay/normal/act1/TESTASSASSIN_Act1_BloodRavenKilled_PreKashya.d2s";
const AMAZON: &str = "beta/amazon_v105_slice2_equipment.d2s";

fn source(fixture: &str) -> Vec<u8> {
    let _ = dotenvy::dotenv();
    let root = std::env::var_os("D2R_CORE_PATH")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    std::fs::read(root.join("tests/fixtures/savegames").join(fixture)).unwrap()
}

fn bits(bytes: &[u8], range: ItemBitRange) -> Vec<bool> {
    (range.start..range.end)
        .map(|p| bytes[p as usize / 8] & (1 << (p % 8)) != 0)
        .collect()
}

fn emit(name: &str, bytes: &[u8]) {
    if let Some(directory) = std::env::var_os("ORTHO_IDENTIFICATION_PROOF_DIR") {
        use std::io::Write;
        let directory = std::path::PathBuf::from(directory);
        assert!(directory.is_absolute() && directory.is_dir());
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(directory.join(name))
            .unwrap()
            .write_all(bytes)
            .unwrap();
    }
}

fn public_stats(item: &Item) -> ItemStats {
    ItemStats {
        properties: item.properties.clone(),
        set_attributes: item.set_attributes.clone(),
        runeword_attributes: item.runeword_attributes.clone(),
    }
}

fn assert_hidden(item: &Item, expected: &ItemStats) {
    assert!(!item.header.is_identified);
    assert!(!item.is_identified);
    assert_eq!(item.header.flags & (1 << 4), 0);
    assert!(item.properties.is_empty());
    assert!(item.set_attributes.iter().all(Vec::is_empty));
    assert!(item.runeword_attributes.is_empty());
    assert!(item.stats.properties.is_empty());
    assert!(item.stats.set_attributes.iter().all(Vec::is_empty));
    assert!(item.stats.runeword_attributes.is_empty());
    assert_eq!(
        item.body
            .d2r_v3_auxiliary
            .as_ref()
            .unwrap()
            .concealed_stats
            .as_deref(),
        Some(expected)
    );
}

fn assert_public(item: &Item, expected: &ItemStats) {
    assert!(item.header.is_identified && item.is_identified);
    assert_ne!(item.header.flags & (1 << 4), 0);
    assert_eq!(&public_stats(item), expected);
    assert_eq!(item.stats.properties, expected.properties);
    assert!(
        item.stats.set_attributes.is_empty()
            || item.stats.set_attributes == expected.set_attributes
    );
    assert!(
        item.stats.runeword_attributes.is_empty()
            || item.stats.runeword_attributes == expected.runeword_attributes
    );
    assert!(
        item.body
            .d2r_v3_auxiliary
            .as_ref()
            .unwrap()
            .concealed_stats
            .is_none()
    );
}

fn integrity(bytes: &[u8]) {
    let save = Save::from_bytes(bytes).unwrap();
    assert_eq!(save.header.file_size as usize, bytes.len());
    assert_eq!(
        save.header.checksum,
        save::recalculate_checksum(bytes).unwrap()
    );
}

fn verify(name: &str, fixture: &str, index: usize, range: (u64, u64), children: usize) {
    let source_bytes = source(fixture);
    let h = HuffmanTree::new();
    let source_stream = PlayerItemStream::read(&source_bytes, &h).unwrap();
    let source_item = &source_stream.items[index];
    assert_eq!((source_item.range.start, source_item.range.end), range);
    let bytes = if source_item.header.mode == 1 {
        use crate::domain::inventory::{InventoryGrid, get_item_size};
        let mut grid = InventoryGrid::new_stash();
        for (i, item) in source_stream.items.iter().enumerate() {
            if i != index && item.header.mode == 0 && item.header.page == 4 {
                let (w, h) = get_item_size(&item.code);
                assert!(grid.occupy(item.header.x, item.header.y, w, h));
            }
        }
        let (w, height) = get_item_size(&source_item.code);
        let (x, y) = grid
            .find_free_slot(w, height)
            .expect("a free stash rectangle is required");
        assert!(grid.occupy(x, y, w, height));
        let mut auxiliary = source_item.body.d2r_v3_auxiliary.clone().unwrap();
        auxiliary.stored_in = Some(5);
        let mut items = source_stream.items.clone();
        items[index] = ItemBuilder::with_item(source_item.clone())
            .placement(0, 0, x, y, 4)
            .d2r_v3_auxiliary(auxiliary)
            .build();
        save::rebuild_item_section(&source_bytes, &items, &h, false).unwrap()
    } else {
        source_bytes.clone()
    };
    integrity(&bytes);
    let original = PlayerItemStream::read(&bytes, &h).unwrap();
    assert_eq!(original.dialect, ItemStreamDialect::D2rV3);
    let item = &original.items[index];
    assert_eq!(
        item.header.mode, 0,
        "unidentified test carrier must be stored"
    );
    assert_eq!(item.socketed_items.len(), children);
    let expected = public_stats(item);
    assert_public(item, &expected);
    let original_bits = bits(&bytes, item.range);
    let mut unchanged = item.clone();
    ItemEditor::new(&mut unchanged).set_identified(true);
    assert_public(&unchanged, &expected);
    assert_eq!(unchanged.to_bits_d2r_v3(&h).unwrap(), original_bits);

    let mut items = original.items.clone();
    ItemEditor::new(&mut items[index]).set_identified(false);
    assert_hidden(&items[index], &expected);
    let hidden_bits = items[index].to_bits_d2r_v3(&h).unwrap();
    assert_eq!(hidden_bits.len(), original_bits.len());
    let differences: Vec<_> = original_bits
        .iter()
        .zip(&hidden_bits)
        .enumerate()
        .filter_map(|(i, (a, b))| (a != b).then_some(i))
        .collect();
    assert_eq!(
        differences,
        vec![4],
        "only the wire identification bit may change"
    );
    ItemEditor::new(&mut items[index]).commit();
    assert_hidden(&items[index], &expected);
    assert_eq!(items[index].to_bits_d2r_v3(&h).unwrap(), hidden_bits);
    let forward = save::rebuild_item_section(&bytes, &items, &h, false).unwrap();
    integrity(&forward);
    let parsed = PlayerItemStream::read(&forward, &h).unwrap();
    assert_eq!(parsed.items.len(), original.items.len());
    assert_hidden(&parsed.items[index], &expected);
    assert_eq!(bits(&forward, parsed.items[index].range), hidden_bits);
    for (i, (a, b)) in original.items.iter().zip(&parsed.items).enumerate() {
        if i != index {
            assert_eq!(
                bits(&bytes, a.range),
                bits(&forward, b.range),
                "collateral {i}"
            );
        }
    }
    for (a, b) in item
        .socketed_items
        .iter()
        .zip(&parsed.items[index].socketed_items)
    {
        assert_eq!(bits(&bytes, a.range), bits(&forward, b.range));
    }
    assert_eq!(parsed.items[index].socketed_items.len(), children);
    let a = save::map_core_sections(&bytes).unwrap();
    let b = save::map_core_sections(&forward).unwrap();
    assert_eq!(&bytes[a.jm_positions[1]..], &forward[b.jm_positions[1]..]);
    let mut repeated = parsed.items[index].clone();
    ItemEditor::new(&mut repeated)
        .set_identified(false)
        .commit();
    assert_hidden(&repeated, &expected);
    assert_eq!(repeated.to_bits_d2r_v3(&h).unwrap(), hidden_bits);

    let mut restored = parsed.items.clone();
    ItemEditor::new(&mut restored[index]).set_identified(true);
    assert_public(&restored[index], &expected);
    assert_eq!(restored[index].stats, expected);
    assert_eq!(restored[index].to_bits_d2r_v3(&h).unwrap(), original_bits);
    ItemEditor::new(&mut restored[index]).commit();
    assert_public(&restored[index], &expected);
    let inverse = save::rebuild_item_section(&forward, &restored, &h, false).unwrap();
    integrity(&inverse);
    assert_eq!(inverse, bytes);
    let inverse_parsed = PlayerItemStream::read(&inverse, &h).unwrap();
    assert_public(&inverse_parsed.items[index], &expected);
    ItemEditor::new(&mut restored[index])
        .set_identified(true)
        .commit();
    assert_eq!(restored[index].to_bits_d2r_v3(&h).unwrap(), original_bits);
    let old = &source_item.header;
    restored[index] = ItemBuilder::with_item(restored[index].clone())
        .placement(old.mode, old.location, old.x, old.y, old.page)
        .d2r_v3_auxiliary(source_item.body.d2r_v3_auxiliary.clone().unwrap())
        .build();
    let source_inverse = save::rebuild_item_section(&inverse, &restored, &h, false).unwrap();
    assert_eq!(
        source_inverse, source_bytes,
        "preparatory API placement must also reverse exactly"
    );
    emit(&format!("{name}-carrier.d2s"), &bytes);
    emit(&format!("{name}-forward.d2s"), &forward);
    emit(&format!("{name}-inverse.d2s"), &inverse);
    emit(&format!("{name}-proof.json"),&serde_json::to_vec_pretty(&json!({
        "name":name,"fixture":fixture,"index":index,"target_bits":original_bits.len(),
        "differences":differences,"children":children,"root_count":original.items.len(),
        "collateral_exact":original.items.len()-1,"ownership_roundtrip":true,
        "inverse_full_save_exact":true,"source_inverse_full_save_exact":true,"same_state_repeat_commit_exact":true,
        "game_confirmation":"unobserved"
    })).unwrap());
}

#[invariant_test]
fn ring_identification_roundtrip_keeps_properties_and_boundaries() {
    verify("ring", BLOOD_RAVEN, 14, (8992, 9168), 0);
}

#[invariant_test]
fn filled_claw_identification_roundtrip_keeps_child_and_boundaries() {
    verify("claw", BLOOD_RAVEN, 31, (11488, 11760), 1);
}

#[invariant_test]
fn runeword_identification_roundtrip_keeps_options_children_and_boundaries() {
    verify("runeword", AMAZON, 13, (9240, 9800), 3);
}

fn synthetic() -> Item {
    let mut item = Item::default();
    item.header.is_identified = true;
    item.header.flags |= 1 << 4;
    item.body.d2r_v3_auxiliary = Some(D2rV3AuxiliaryData {
        save_version: 105,
        ..Default::default()
    });
    let mut property = ItemProperty::new(
        83,
        "synthetic metadata".into(),
        7,
        2,
        2,
        ItemBitRange { start: 9, end: 26 },
    );
    property.maturity = StatMaturityTier::Inferred;
    property.is_opaque = true;
    property.opaque_bits = Some(vec![true, false, true]);
    item.properties = vec![property.clone()];
    item.set_attributes = vec![vec![property.clone()], vec![property.clone()]];
    item.runeword_attributes = vec![property];
    item.stats = public_stats(&item);
    item
}

#[settled_contract_test]
fn all_three_lists_and_metadata_transfer_once() {
    let mut item = synthetic();
    let expected = public_stats(&item);
    ItemEditor::new(&mut item).set_identified(false);
    assert_hidden(&item, &expected);
    ItemEditor::new(&mut item).set_identified(false);
    assert_hidden(&item, &expected);
    ItemEditor::new(&mut item).set_identified(true);
    assert_public(&item, &expected);
    ItemEditor::new(&mut item).set_identified(true);
    assert_public(&item, &expected);
}

#[settled_contract_test]
fn compact_and_legacy_setters_do_not_create_concealed_owners() {
    for kind in 0..3 {
        let mut item = synthetic();
        if kind == 0 {
            item.body.d2r_v3_auxiliary = None;
        }
        if kind == 1 {
            item.header.is_compact = true;
        }
        if kind == 2 {
            item.body.d2r_v3_auxiliary.as_mut().unwrap().save_version = 99;
        }
        let expected = public_stats(&item);
        ItemEditor::new(&mut item).set_identified(false);
        assert_eq!(public_stats(&item), expected);
        assert_eq!(item.stats, expected);
        assert!(!item.header.is_identified);
        assert!(
            item.body
                .d2r_v3_auxiliary
                .as_ref()
                .is_none_or(|a| a.concealed_stats.is_none())
        );
    }
}
