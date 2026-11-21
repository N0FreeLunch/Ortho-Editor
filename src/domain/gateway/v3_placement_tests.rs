use super::ItemGateway;
use crate::domain::inventory::{InventoryGrid, get_item_size};
use crate::domain::item::{
    Item, ItemBitRange,
    stream::{ItemContainer, ItemStreamDialect, PlayerItemStream},
};
use crate::domain::vo::{InventoryCoordinate, InventoryPlacement, ItemSize};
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
    static BLOOD: OnceLock<Fixture> = OnceLock::new();
    static BETA: OnceLock<Fixture> = OnceLock::new();
    static DRUID: OnceLock<Fixture> = OnceLock::new();
    let (cell, path, roots) = match key {
        0 => (
            &BLOOD,
            "gameplay/normal/act1/TESTASSASSIN_Act1_BloodRavenKilled_PreKashya.d2s",
            33,
        ),
        1 => (&BETA, "beta/amazon_v105_slice2_equipment.d2s", 16),
        2 => (
            &DRUID,
            "gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s",
            43,
        ),
        _ => panic!("undeclared fixture"),
    };
    cell.get_or_init(|| {
        let _ = dotenvy::dotenv();
        let root = std::env::var_os("D2R_CORE_PATH")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| env!("CARGO_MANIFEST_DIR").into());
        let bytes = std::fs::read(root.join("tests/fixtures/savegames").join(path)).unwrap();
        let stream = PlayerItemStream::read(&bytes, &HuffmanTree::new()).unwrap();
        assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
        assert_eq!(stream.items.len(), roots);
        Fixture {
            bytes,
            items: stream.items,
        }
    })
}

fn grid(container: ItemContainer) -> InventoryGrid {
    match container {
        ItemContainer::Inventory => InventoryGrid::new_inventory(),
        ItemContainer::Stash => InventoryGrid::new_stash(),
        ItemContainer::Cube => InventoryGrid::new_cube(),
        _ => panic!("not a grid"),
    }
}

fn occupancy(items: &[Item], container: ItemContainer) -> InventoryGrid {
    let mut result = grid(container);
    for item in items {
        let placement = ItemStreamDialect::D2rV3.placement(item);
        if placement.container == container {
            let (w, h) = get_item_size(&item.code);
            assert!(result.bitboard_collision_u128(placement.x, placement.y, w, h) == Some(false));
            assert!(result.occupy(placement.x, placement.y, w, h));
        }
    }
    result
}

fn geometry(items: &[Item]) {
    for c in [
        ItemContainer::Inventory,
        ItemContainer::Stash,
        ItemContainer::Cube,
    ] {
        let _ = occupancy(items, c);
    }
    let cube = items
        .iter()
        .any(|i| ItemStreamDialect::D2rV3.placement(i).container == ItemContainer::Cube);
    if cube {
        assert_eq!(items.iter().filter(|i| i.is_cube_container()).count(), 1);
    }
}

fn bits(bytes: &[u8], range: ItemBitRange) -> Vec<bool> {
    (range.start..range.end)
        .map(|p| bytes[p as usize / 8] & (1 << (p % 8)) != 0)
        .collect()
}

fn integrity(bytes: &[u8]) {
    let p = Save::from_bytes(bytes).unwrap();
    assert_eq!(p.header.file_size as usize, bytes.len());
    assert_eq!(
        p.header.checksum,
        save::recalculate_checksum(bytes).unwrap()
    );
}

fn emit(name: &str, data: &[u8]) {
    if let Some(directory) = std::env::var_os("ORTHO_GRID_PROOF_DIR") {
        use std::io::Write;
        let directory = std::path::PathBuf::from(directory);
        assert!(directory.is_absolute() && directory.is_dir());
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(directory.join(name))
            .unwrap()
            .write_all(data)
            .unwrap();
    }
}

fn controls(name: &str, labels: &[&str]) {
    emit(
        &format!("{name}-controls.json"),
        &serde_json::to_vec_pretty(&json!({"name":name,"count":labels.len(),"labels":labels}))
            .unwrap(),
    );
}

fn reject(item: &Item, items: &[Item], x: u8, y: u8, bucket: (u8, u8, u8)) {
    let mut candidate = item.clone();
    let before = candidate.clone();
    assert!(
        save::try_apply_save_side_coordinated_relocation(
            &mut candidate,
            x,
            y,
            items,
            bucket.0,
            bucket.1,
            bucket.2
        )
        .is_err()
    );
    assert_eq!(
        candidate, before,
        "rejected request must not mutate any model/cache field"
    );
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

fn roundtrip(
    name: &str,
    key: usize,
    index: usize,
    range: (u64, u64),
    page: u8,
    position: Option<(u8, u8)>,
) {
    let input = fixture(key);
    let h = HuffmanTree::new();
    let old = &input.items[index];
    assert_eq!((old.range.start, old.range.end), range);
    geometry(&input.items);
    let container = match page {
        0 => ItemContainer::Inventory,
        3 => ItemContainer::Cube,
        4 => ItemContainer::Stash,
        _ => panic!(),
    };
    let (w, height) = get_item_size(&old.code);
    let occupied = occupancy(&input.items, container);
    let (x, y) = position.unwrap_or_else(|| occupied.find_free_slot(w, height).unwrap());
    assert_eq!(
        occupied.bitboard_collision_u128(x, y, w, height),
        Some(false)
    );
    let mut items = input.items.clone();
    save::try_apply_save_side_coordinated_relocation(
        &mut items[index],
        x,
        y,
        &input.items,
        page,
        0,
        0,
    )
    .unwrap();
    let forward = save::rebuild_item_section(&input.bytes, &items, &h, false).unwrap();
    integrity(&forward);
    let parsed = PlayerItemStream::read(&forward, &h).unwrap();
    geometry(&parsed.items);
    assert_eq!(parsed.items.len(), input.items.len());
    let target = &parsed.items[index];
    assert_eq!(
        (
            target.header.page,
            target.header.mode,
            target.header.location,
            target.header.x,
            target.header.y
        ),
        (page, 0, 0, x, y)
    );
    assert_eq!(
        target.body.d2r_v3_auxiliary.as_ref().unwrap().stored_in,
        Some(page + 1)
    );
    let a = bits(&input.bytes, old.range);
    let b = bits(&forward, target.range);
    assert_eq!(a.len(), b.len());
    assert_eq!(&a[..35], &b[..35]);
    assert_eq!(&a[53..], &b[53..]);
    let differences: Vec<_> = a
        .iter()
        .zip(&b)
        .enumerate()
        .filter_map(|(i, (a, b))| (a != b).then_some(i))
        .collect();
    assert!(!differences.is_empty() && differences.iter().all(|i| (35..53).contains(i)));
    for (i, (a, b)) in input.items.iter().zip(&parsed.items).enumerate() {
        if i != index {
            assert_eq!(
                bits(&input.bytes, a.range),
                bits(&forward, b.range),
                "collateral {i}"
            );
        }
    }
    assert_eq!(old.socketed_items.len(), target.socketed_items.len());
    for (a, b) in old.socketed_items.iter().zip(&target.socketed_items) {
        assert_eq!(bits(&input.bytes, a.range), bits(&forward, b.range));
    }
    let a = save::map_core_sections(&input.bytes).unwrap();
    let bmap = save::map_core_sections(&forward).unwrap();
    assert_eq!(
        &input.bytes[a.jm_positions[1]..],
        &forward[bmap.jm_positions[1]..]
    );
    let mut same = target.clone();
    for _ in 0..2 {
        save::try_apply_save_side_coordinated_relocation(
            &mut same,
            x,
            y,
            &parsed.items,
            page,
            0,
            0,
        )
        .unwrap();
        assert_eq!(same.to_bits_d2r_v3(&h).unwrap(), b);
    }
    let mut restored = parsed.items.clone();
    save::try_apply_save_side_coordinated_relocation(
        &mut restored[index],
        old.x,
        old.y,
        &parsed.items,
        old.page,
        old.location,
        old.mode,
    )
    .unwrap();
    let inverse = save::rebuild_item_section(&forward, &restored, &h, false).unwrap();
    integrity(&inverse);
    assert_eq!(inverse, input.bytes);
    let inverse_parsed = PlayerItemStream::read(&inverse, &h).unwrap();
    geometry(&inverse_parsed.items);
    emit(&format!("{name}-forward.d2s"), &forward);
    emit(&format!("{name}-inverse.d2s"), &inverse);
    emit(&format!("{name}-proof.json"),&serde_json::to_vec_pretty(&json!({"name":name,"fixture_key":key,"index":index,"target_bits":b.len(),"children":old.socketed_items.len(),"roots":input.items.len(),"collateral_exact":input.items.len()-1,"differences":differences,"geometry_verified":true,"payload_exact":true,"inverse_full_save_exact":true,"cache_only_noop_repeat_exact":true,"game_confirmation":"unobserved"})).unwrap());
}

#[invariant_test]
fn inventory_stash_api_roundtrip_preserves_item_and_save() {
    roundtrip("stash", 0, 12, (8760, 8832), 4, Some((8, 3)));
}
#[invariant_test]
fn stash_inventory_api_roundtrip_preserves_runeword_and_children() {
    roundtrip("inventory", 1, 13, (9240, 9800), 0, None);
}
#[invariant_test]
fn inventory_cube_api_roundtrip_preserves_box_and_payload() {
    roundtrip("cube", 2, 8, (9024, 9104), 3, Some((0, 0)));
}

#[settled_contract_test]
fn inventory_import_checks_bounds_and_keeps_existing_occupants() {
    let input = fixture(0);
    let candidate = &input.items[4];
    assert!(ItemGateway::verify_placement(candidate, 9, 9).is_err());
    assert!(
        ItemGateway::verify_placement_with_current_items(candidate, 9, 9, &input.items).is_err()
    );
    assert!(
        ItemGateway::verify_placement_with_current_items(candidate, 8, 3, &input.items).is_err()
    );
    assert!(
        ItemGateway::verify_placement_with_current_items(candidate, 4, 0, &input.items).is_ok()
    );
    let same = &input.items[12];
    assert!(
        ItemGateway::verify_placement_with_current_items(same, same.x, same.y, &input.items)
            .is_err()
    );
    controls(
        "inventory-import",
        &[
            "boundary9,9",
            "context9,9",
            "occupied8,3",
            "free4,0",
            "matching-import-still-occupied",
        ],
    );
}

#[settled_contract_test]
fn target_grids_reject_bad_requests_without_mutation() {
    let input = fixture(0);
    let item = &input.items[12];
    reject(item, &input.items, 9, 9, (0, 0, 0));
    reject(item, &input.items, 8, 3, (0, 0, 0));
    let mut valid = item.clone();
    save::try_apply_save_side_coordinated_relocation(&mut valid, 9, 9, &input.items, 4, 0, 0)
        .unwrap();
    let mut stash = input.items.clone();
    coordinate(&mut stash[3], 8, 3);
    stash[3].set_owner_bucket(4, 0, 0);
    reject(item, &stash, 8, 3, (4, 0, 0));
    reject(item, &input.items, 9, 10, (4, 0, 0));
    for bucket in [
        (2, 0, 0),
        (0, 4, 1),
        (0, 0, 2),
        (0, 0, 3),
        (0, 0, 6),
        (4, 1, 0),
    ] {
        reject(item, &input.items, 0, 0, bucket);
    }
    reject(item, &input.items, 255, 0, (0, 0, 0));
    let druid = fixture(2);
    reject(&druid.items[8], &druid.items, 3, 0, (3, 0, 0));
    reject(&druid.items[8], &druid.items, 0, 4, (3, 0, 0));
    controls(
        "target-grid",
        &[
            "inventory-boundary",
            "inventory-collision",
            "stash9,9-valid",
            "stash-collision",
            "stash-boundary",
            "unsupported-page",
            "equipment-target",
            "belt-target",
            "ground-target",
            "socket-target",
            "stored-slot-target",
            "coordinate255",
            "cube-width",
            "cube-height",
        ],
    );
}

#[settled_contract_test]
fn relocation_identity_noop_and_partial_overlap_are_safe() {
    let druid = fixture(2);
    let box_item = &druid.items[35];
    assert!(box_item.is_cube_container());
    let snapshot = vec![box_item.clone()];
    let mut same = box_item.clone();
    for _ in 0..2 {
        save::try_apply_save_side_coordinated_relocation(
            &mut same, box_item.x, box_item.y, &snapshot, 0, 0, 0,
        )
        .unwrap();
    }
    assert_eq!(
        same.to_bits_d2r_v3(&HuffmanTree::new()).unwrap(),
        bits(&druid.bytes, box_item.range)
    );
    let mut shifted = box_item.clone();
    save::try_apply_save_side_coordinated_relocation(
        &mut shifted,
        box_item.x + 1,
        box_item.y,
        &snapshot,
        0,
        0,
        0,
    )
    .unwrap();
    reject(&shifted, &snapshot, shifted.x, shifted.y, (0, 0, 0));
    let fresh = vec![shifted.clone()];
    let (x, y) = (shifted.x, shifted.y);
    save::try_apply_save_side_coordinated_relocation(&mut shifted, x, y, &fresh, 0, 0, 0).unwrap();
    reject(box_item, &[], 0, 0, (0, 0, 0));
    reject(
        box_item,
        &[box_item.clone(), box_item.clone()],
        0,
        0,
        (0, 0, 0),
    );
    let mut stale = box_item.clone();
    stale.header.level = Some(stale.level.unwrap() + 1);
    reject(&stale, &snapshot, 0, 0, (0, 0, 0));
    controls(
        "source",
        &[
            "noop",
            "root-cache-ignored",
            "partial-self-overlap",
            "stale-position",
            "fresh-repeat",
            "missing",
            "ambiguous",
            "stale-model",
        ],
    );
}

#[settled_contract_test]
fn cube_dependencies_and_invalid_snapshots_reject() {
    let druid = fixture(2);
    let item = &druid.items[8];
    let mut missing = druid.items.clone();
    missing.remove(35);
    reject(item, &missing, 0, 0, (3, 0, 0));
    let mut duplicate = druid.items.clone();
    duplicate.push(druid.items[35].clone());
    reject(item, &duplicate, 0, 0, (3, 0, 0));
    reject(&druid.items[35], &druid.items, 0, 0, (3, 0, 0));
    let input = fixture(0);
    let candidate = &input.items[12];
    let mut unknown = input.items.clone();
    unknown[3].set_owner_bucket(0, 0, 7);
    reject(candidate, &unknown, 4, 0, (0, 0, 0));
    let mut outside = input.items.clone();
    coordinate(&mut outside[3], 9, 9);
    reject(candidate, &outside, 4, 0, (0, 0, 0));
    let mut unmapped = input.items.clone();
    unmapped[3].code = "zzzz".into();
    unmapped[3].body.code = "zzzz".into();
    reject(candidate, &unmapped, 4, 0, (0, 0, 0));
    controls(
        "cube-context",
        &[
            "missing-box",
            "multiple-boxes",
            "box-self-containment",
            "unknown-placement",
            "invalid-occupancy",
            "unknown-footprint",
        ],
    );
}

#[settled_contract_test]
fn import_projects_only_target_inventory() {
    let input = fixture(0);
    let mut other = input.items[3].clone();
    coordinate(&mut other, 4, 0);
    other.set_owner_bucket(4, 0, 0);
    let snapshot = vec![other];
    let candidate = &input.items[12];
    assert!(ItemGateway::verify_placement_with_current_items(candidate, 4, 0, &snapshot).is_ok());
    let incoming = crate::domain::item::builder::ItemBuilder::new()
        .code("hp1")
        .build();
    assert!(ItemGateway::verify_placement_with_current_items(&incoming, 9, 9, &snapshot).is_err());
    controls(
        "import-routing",
        &[
            "stash-not-in-inventory",
            "snapshot-dialect-context-for-untyped-import",
        ],
    );
}
