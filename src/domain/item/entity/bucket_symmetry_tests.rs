use crate::data::generated::layout_policy::D2rV3ItemHeaderLayout as W;
use crate::domain::inventory::{InventoryGrid, get_item_size};
use crate::domain::item::{
    Item, ItemBitRange, entity::D2rV3AuxiliaryData, stream::PlayerItemStream,
};
use crate::domain::vo::{CubePlacement, InventoryCoordinate, InventoryPlacement, ItemSize};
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

fn raw_storage(item: &Item) -> Option<u8> {
    item.body.d2r_v3_auxiliary.as_ref().unwrap().stored_in
}

fn integrity(bytes: &[u8]) {
    let parsed = Save::from_bytes(bytes).unwrap();
    assert_eq!(parsed.header.file_size as usize, bytes.len());
    assert_eq!(
        parsed.header.checksum,
        save::recalculate_checksum(bytes).unwrap()
    );
}

fn emit(name: &str, bytes: &[u8]) {
    if let Some(directory) = std::env::var_os("ORTHO_BUCKET_PROOF_DIR") {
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

fn bucket(item: &Item) -> (u8, u8, u8) {
    let h = (item.header.page, item.header.location, item.header.mode);
    assert_eq!(h, (item.body.page, item.body.location, item.body.mode));
    h
}

fn coordinate(item: &mut Item, x: u8, y: u8) {
    let (w, h) = get_item_size(&item.code);
    item.set_placement(
        InventoryPlacement::new(
            InventoryCoordinate::new(x, y).unwrap(),
            ItemSize::new(w, h).unwrap(),
        )
        .unwrap(),
    );
}

fn verify(name: &str, fixture: &str, index: usize, range: (u64, u64), page: u8, children: usize) {
    let bytes = source(fixture);
    let h = HuffmanTree::new();
    let original = PlayerItemStream::read(&bytes, &h).unwrap();
    let old = &original.items[index];
    assert_eq!((old.range.start, old.range.end), range);
    assert_eq!(old.socketed_items.len(), children);
    let old_bucket = bucket(old);
    let old_raw = raw_storage(old);
    assert!(old_raw.is_some());
    let original_bits = bits(&bytes, old.range);
    let mut same = old.clone();
    same.set_owner_bucket(old_bucket.0, old_bucket.1, old_bucket.2);
    assert_eq!(raw_storage(&same), old_raw);
    assert_eq!(same.to_bits_d2r_v3(&h).unwrap(), original_bits);

    let mut grid = if page == 0 {
        InventoryGrid::new_inventory()
    } else {
        InventoryGrid::new_stash()
    };
    for (i, item) in original.items.iter().enumerate() {
        if i != index && item.header.mode == 0 && item.header.page == page {
            let (w, height) = get_item_size(&item.code);
            assert!(
                grid.occupy(item.header.x, item.header.y, w, height),
                "original destination overlap {i}"
            );
        }
    }
    let (w, height) = get_item_size(&old.code);
    let (x, y) = grid
        .find_free_slot(w, height)
        .expect("a free destination rectangle is required");
    assert!(grid.occupy(x, y, w, height));
    let mut items = original.items.clone();
    coordinate(&mut items[index], x, y);
    items[index].set_owner_bucket(page, 0, 0);
    assert_eq!(bucket(&items[index]), (page, 0, 0));
    assert_eq!(
        raw_storage(&items[index]),
        Some(page + 1),
        "requested bucket must own coherent raw storage"
    );
    let moved_bits = items[index].to_bits_d2r_v3(&h).unwrap();
    assert_eq!(moved_bits.len(), original_bits.len());
    let placement_start = (W::FLAGS + W::VERSION_EXTENSION + W::VERSION_LOW) as usize;
    let placement_end = placement_start + (W::MODE + 3 * W::POSITION + W::STORED_IN) as usize;
    assert_eq!((placement_start, placement_end), (35, 53));
    assert_eq!(
        &moved_bits[..placement_start],
        &original_bits[..placement_start]
    );
    assert_eq!(
        &moved_bits[placement_end..],
        &original_bits[placement_end..]
    );
    let differences: Vec<_> = original_bits
        .iter()
        .zip(&moved_bits)
        .enumerate()
        .filter_map(|(i, (a, b))| (a != b).then_some(i))
        .collect();
    assert!(
        !differences.is_empty()
            && differences
                .iter()
                .all(|i| (placement_start..placement_end).contains(i))
    );
    let forward = save::rebuild_item_section(&bytes, &items, &h, false).unwrap();
    integrity(&forward);
    let parsed = PlayerItemStream::read(&forward, &h).unwrap();
    assert_eq!(parsed.items.len(), original.items.len());
    assert_eq!(bucket(&parsed.items[index]), (page, 0, 0));
    assert_eq!(raw_storage(&parsed.items[index]), Some(page + 1));
    assert_eq!(
        (parsed.items[index].header.x, parsed.items[index].header.y),
        (x, y)
    );
    assert_eq!(bits(&forward, parsed.items[index].range), moved_bits);
    for (i, (a, b)) in original.items.iter().zip(&parsed.items).enumerate() {
        if i != index {
            assert_eq!(
                bits(&bytes, a.range),
                bits(&forward, b.range),
                "collateral {i}"
            );
        }
    }
    assert_eq!(parsed.items[index].socketed_items.len(), children);
    for (a, b) in old
        .socketed_items
        .iter()
        .zip(&parsed.items[index].socketed_items)
    {
        assert_eq!(bits(&bytes, a.range), bits(&forward, b.range));
    }
    let a = save::map_core_sections(&bytes).unwrap();
    let b = save::map_core_sections(&forward).unwrap();
    assert_eq!(&bytes[a.jm_positions[1]..], &forward[b.jm_positions[1]..]);
    let mut repeated = parsed.items[index].clone();
    repeated.set_owner_bucket(page, 0, 0);
    assert_eq!(repeated.to_bits_d2r_v3(&h).unwrap(), moved_bits);

    let mut restored = parsed.items.clone();
    coordinate(&mut restored[index], old.header.x, old.header.y);
    restored[index].set_owner_bucket(old_bucket.0, old_bucket.1, old_bucket.2);
    assert_eq!(bucket(&restored[index]), old_bucket);
    assert_eq!(raw_storage(&restored[index]), old_raw);
    let inverse = save::rebuild_item_section(&forward, &restored, &h, false).unwrap();
    integrity(&inverse);
    assert_eq!(inverse, bytes);
    let reparsed = PlayerItemStream::read(&inverse, &h).unwrap();
    assert_eq!(bucket(&reparsed.items[index]), old_bucket);
    assert_eq!(raw_storage(&reparsed.items[index]), old_raw);
    restored[index].set_owner_bucket(old_bucket.0, old_bucket.1, old_bucket.2);
    assert_eq!(restored[index].to_bits_d2r_v3(&h).unwrap(), original_bits);
    emit(&format!("{name}-forward.d2s"), &forward);
    emit(&format!("{name}-inverse.d2s"), &inverse);
    emit(&format!("{name}-proof.json"),&serde_json::to_vec_pretty(&json!({
        "name":name,"index":index,"fixture":fixture,"target_bits":original_bits.len(),
        "children":children,"root_count":original.items.len(),"collateral_exact":original.items.len()-1,
        "before_bucket":old_bucket,"before_raw":old_raw,"after_bucket":[page,0,0],"after_raw":page+1,
        "placement_range":[placement_start,placement_end],"differences":differences,
        "payload_exact":true,"same_repeat_exact":true,"inverse_full_save_exact":true,"game_confirmation":"unobserved"
    })).unwrap());
}

#[invariant_test]
fn compact_scroll_inventory_stash_roundtrip() {
    verify("scroll", BLOOD_RAVEN, 12, (8760, 8832), 4, 0);
}

#[invariant_test]
fn compact_potion_belt_stash_roundtrip() {
    verify("potion", BLOOD_RAVEN, 4, (7800, 7880), 4, 0);
}

#[invariant_test]
fn filled_claw_equipment_stash_roundtrip() {
    verify("claw", BLOOD_RAVEN, 31, (11488, 11760), 4, 1);
}

#[invariant_test]
fn runeword_stash_inventory_roundtrip() {
    verify("runeword", AMAZON, 13, (9240, 9800), 0, 3);
}

#[settled_contract_test]
fn same_bucket_preserves_captured_none_and_zero_page_aliases() {
    for raw in [None, Some(0), Some(1)] {
        let mut item = Item::default();
        item.body.d2r_v3_auxiliary = Some(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: raw,
            ..Default::default()
        });
        item.set_owner_bucket(0, 0, 0);
        assert_eq!(raw_storage(&item), raw);
    }
}

#[settled_contract_test]
fn invalid_pages_and_ground_modes_do_not_wrap_or_bypass_writers() {
    let bytes = source(BLOOD_RAVEN);
    let h = HuffmanTree::new();
    let parsed = PlayerItemStream::read(&bytes, &h).unwrap();
    for (page, mode, expected) in [(255, 0, None), (7, 0, Some(8)), (0, 3, None), (0, 5, None)] {
        let mut item = parsed.items[12].clone();
        item.set_owner_bucket(page, 0, mode);
        assert_eq!(bucket(&item), (page, 0, mode));
        assert_eq!(raw_storage(&item), expected);
        assert!(item.to_bits_d2r_v3(&h).is_err());
    }
}

#[settled_contract_test]
fn legacy_aliases_and_typed_cube_route_keep_their_contracts() {
    let mut legacy = Item::empty_for_tests();
    legacy.header.save_is_alpha = true;
    legacy.set_owner_bucket(3, 0, 4);
    assert_eq!(bucket(&legacy), (3, 0, 4));
    assert!(legacy.body.d2r_v3_auxiliary.is_none());
    let bytes = source(BLOOD_RAVEN);
    let h = HuffmanTree::new();
    let parsed = PlayerItemStream::read(&bytes, &h).unwrap();
    let mut item = parsed.items[12].clone();
    item.set_cube_placement(CubePlacement::new(0, 0, ItemSize::new(1, 1).unwrap()).unwrap());
    assert_eq!(bucket(&item), (3, 0, 0));
    assert_eq!(
        (item.header.x, item.header.y, item.body.x, item.body.y),
        (0, 0, 0, 0)
    );
    assert_eq!(raw_storage(&item), Some(4));
    assert!(item.to_bits_d2r_v3(&h).is_ok());
}
