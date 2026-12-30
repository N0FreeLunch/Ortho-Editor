use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::HuffmanTree;
use d2r_core::engine::checksum::recalculate_checksum;
use d2r_core::projection::{
    ContainerKind, EditorSession, ItemQualityKind, SessionEnvelope, ShopSpawnTarget, UiIntent,
};
use d2r_core::save::map_core_sections;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const AMAZON_SCROLLS: &str = "tests/fixtures/savegames/original/amazon_10_scrolls.d2s";
const ROGUE_MERC: &str =
    "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_Rogue_CapBowArmor.d2s";

fn fixture_bytes(rel: &str) -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(rel))
        .unwrap_or_else(|e| panic!("read fixture {rel}: {e}"))
}

fn apply(session: &mut EditorSession, intent: UiIntent) -> SessionEnvelope {
    let envelope = session.apply_intent(intent);
    assert!(envelope.ok, "{:?}", envelope.rejection);
    envelope
}

fn read_items(bytes: &[u8]) -> Vec<d2r_core::domain::item::Item> {
    let stream =
        PlayerItemStream::read(bytes, &HuffmanTree::new()).expect("parse saved player list");
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    assert!(stream.diagnostics.is_empty(), "{:?}", stream.diagnostics);
    stream.items
}

fn collect_saved_ids(item: &d2r_core::domain::item::Item, ids: &mut Vec<u32>) {
    if let Some(id) = item.header.id {
        ids.push(id);
    }
    for child in &item.socketed_items {
        collect_saved_ids(child, ids);
    }
}

fn section_slices(bytes: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let map = map_core_sections(bytes).expect("map core sections");
    let woo = map.woo_pos.expect("Woo! section");
    let ws = map.ws_pos.expect("WS section");
    let w4 = map.w4_pos.expect("w4 section");
    (bytes[woo..ws].to_vec(), bytes[ws..w4].to_vec())
}

fn maybe_export_proof(filename: &str, bytes: &[u8]) {
    let Ok(dir) = std::env::var("D2R_CYCLE107_PROOF_DIR") else {
        return;
    };
    let path = PathBuf::from(dir).join(filename);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create proof dir");
    }
    std::fs::write(&path, bytes).expect("write proof save");
}

#[test]
fn shop_reroll_buy_and_spawn_whole_save_v3_symmetry() {
    let orig_bytes = fixture_bytes(AMAZON_SCROLLS);
    let orig_sections = section_slices(&orig_bytes);
    let mut session = EditorSession::from_bytes(&orig_bytes, "amazon_10_scrolls.d2s")
        .expect("load amazon_10_scrolls");
    let baseline = session.project();
    let baseline_items = baseline.items.clone();
    let baseline_rev = baseline.revision;

    // 1. RerollShop produces bounded iLvl offers across Magic, Rare, Crafted, Unique without dirtying save.
    let reroll_env = apply(
        &mut session,
        UiIntent::RerollShop {
            ilvl_min: 40,
            ilvl_max: 60,
            quality: None,
        },
    );
    let reroll_view = reroll_env.session.expect("view after RerollShop");
    assert!(!reroll_view.dirty, "RerollShop must not mark save dirty");
    assert_eq!(reroll_view.shop_ilvl_min, 40);
    assert_eq!(reroll_view.shop_ilvl_max, 60);
    assert!(!reroll_view.shop_rolled_items.is_empty());
    assert!(
        reroll_view
            .shop_rolled_items
            .iter()
            .all(|o| (40..=60).contains(&o.item_level)),
        "all offers must fall within 40..=60"
    );
    for q in [
        ItemQualityKind::QualityMagic,
        ItemQualityKind::QualityRare,
        ItemQualityKind::QualityCrafted,
        ItemQualityKind::QualityUnique,
    ] {
        assert!(
            reroll_view.shop_rolled_items.iter().any(|o| o.quality == q),
            "expected rolled shop offers for {q:?}"
        );
    }

    // Unsupported Set reroll and invalid lookups reject atomically without changing state.
    let bad_reroll = session.apply_intent(UiIntent::RerollShop {
        ilvl_min: 40,
        ilvl_max: 60,
        quality: Some(ItemQualityKind::QualitySet),
    });
    assert!(!bad_reroll.ok);
    assert_eq!(
        bad_reroll.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("shop_reroll_quality_unsupported")
    );
    let bad_offer = session.apply_intent(UiIntent::BuyRolledShopItem {
        offer_id: "nonexistent-offer-id".to_string(),
        target_container: ShopSpawnTarget::SpawnInventory,
    });
    assert!(!bad_offer.ok);
    assert_eq!(
        bad_offer.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("shop_offer_not_found")
    );
    let bad_catalog = session.apply_intent(UiIntent::SpawnShopItem {
        catalog_id: "nonexistent:catalog_id".to_string(),
        target_container: ShopSpawnTarget::SpawnInventory,
    });
    assert!(!bad_catalog.ok);
    assert_eq!(
        bad_catalog.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("shop_item_not_found")
    );
    let after_rejects = session.project();
    assert!(!after_rejects.dirty);
    assert_eq!(after_rejects.items.len(), baseline_items.len());
    assert_eq!(after_rejects.revision, baseline_rev + 1);

    // Pick compact Rare and Unique offers so all 5 purchased/spawned items fit in 10x4 Inventory.
    let rare_offer = reroll_view
        .shop_rolled_items
        .iter()
        .filter(|o| o.quality == ItemQualityKind::QualityRare)
        .min_by_key(|o| o.width * o.height)
        .expect("rare offer")
        .clone();
    let unique_offer = reroll_view
        .shop_rolled_items
        .iter()
        .filter(|o| o.quality == ItemQualityKind::QualityUnique)
        .min_by_key(|o| o.width * o.height)
        .expect("unique offer")
        .clone();

    let v1 = apply(
        &mut session,
        UiIntent::BuyRolledShopItem {
            offer_id: rare_offer.offer_id.clone(),
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    )
    .session
    .unwrap();
    let rare_card_1 = v1.items.last().unwrap().clone();
    assert_eq!(rare_card_1.container, ContainerKind::Inventory);
    assert_eq!(rare_card_1.code.trim(), rare_offer.code.trim());
    assert_eq!(rare_card_1.quality, ItemQualityKind::QualityRare);
    assert_eq!(rare_card_1.item_level, rare_offer.item_level);

    // Buying the same rolled offer twice must place into distinct slots with distinct saved IDs.
    let v2 = apply(
        &mut session,
        UiIntent::BuyRolledShopItem {
            offer_id: rare_offer.offer_id.clone(),
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    )
    .session
    .unwrap();
    let rare_card_2 = v2.items.last().unwrap().clone();
    assert_eq!(rare_card_2.container, ContainerKind::Inventory);
    assert_ne!(
        (rare_card_1.x, rare_card_1.y),
        (rare_card_2.x, rare_card_2.y)
    );

    let v3 = apply(
        &mut session,
        UiIntent::BuyRolledShopItem {
            offer_id: unique_offer.offer_id.clone(),
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    )
    .session
    .unwrap();
    let uniq_rolled_card = v3.items.last().unwrap().clone();
    assert_eq!(uniq_rolled_card.container, ContainerKind::Inventory);
    assert_eq!(uniq_rolled_card.code.trim(), unique_offer.code.trim());
    assert_eq!(uniq_rolled_card.quality, ItemQualityKind::QualityUnique);
    assert_eq!(uniq_rolled_card.item_level, unique_offer.item_level);

    // 2. Spawn 1 catalog Rune and 1 compact catalog Unique into Inventory.
    let v4 = apply(
        &mut session,
        UiIntent::SpawnShopItem {
            catalog_id: "base:r33".to_string(),
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    )
    .session
    .unwrap();
    let rune_card = v4.items.last().unwrap().clone();
    assert_eq!(rune_card.container, ContainerKind::Inventory);
    assert_eq!(rune_card.code.trim(), "r33");

    let catalog_unique = baseline
        .shop_catalog
        .iter()
        .filter(|c| c.quality == ItemQualityKind::QualityUnique)
        .min_by_key(|c| c.width * c.height)
        .expect("compact unique in catalog")
        .clone();
    let v5 = apply(
        &mut session,
        UiIntent::SpawnShopItem {
            catalog_id: catalog_unique.catalog_id.clone(),
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    )
    .session
    .unwrap();
    let cat_uniq_card = v5.items.last().unwrap().clone();
    assert_eq!(cat_uniq_card.container, ContainerKind::Inventory);
    assert_eq!(cat_uniq_card.code.trim(), catalog_unique.code.trim());
    assert_eq!(cat_uniq_card.quality, ItemQualityKind::QualityUnique);

    let exported = session.to_save_bytes().expect("export shop edits .d2s");
    assert_eq!(
        u32::from_le_bytes(exported[12..16].try_into().unwrap()),
        recalculate_checksum(&exported).unwrap()
    );
    assert_eq!(section_slices(&exported), orig_sections);
    maybe_export_proof("01_shop_rolled_and_spawned.d2s", &exported);

    // Whole-save reload & stream ID uniqueness verification.
    let parsed_items = read_items(&exported);
    let mut saved_ids = Vec::new();
    for item in &parsed_items {
        collect_saved_ids(item, &mut saved_ids);
    }
    let unique_ids: BTreeSet<u32> = saved_ids.iter().copied().collect();
    assert_eq!(
        saved_ids.len(),
        unique_ids.len(),
        "all extended items must have unique saved IDs: {saved_ids:?}"
    );

    let reloaded = EditorSession::from_bytes(&exported, "01_shop_rolled_and_spawned.d2s")
        .expect("reload exported save");
    let reloaded_view = reloaded.project();
    assert_eq!(reloaded_view.items.len(), baseline_items.len() + 5);

    // Pre-existing items remain intact at their original coordinates and codes.
    for orig_card in &baseline_items {
        let found = reloaded_view.items.iter().any(|c| {
            c.code == orig_card.code
                && c.container == orig_card.container
                && c.x == orig_card.x
                && c.y == orig_card.y
                && c.quality == orig_card.quality
                && c.properties == orig_card.properties
        });
        assert!(
            found,
            "pre-existing item missing after reload: {}",
            orig_card.code
        );
    }

    // All 5 newly added items match slot, quality, iLvl, identified flag, and properties.
    for expected in [
        &rare_card_1,
        &rare_card_2,
        &uniq_rolled_card,
        &rune_card,
        &cat_uniq_card,
    ] {
        let reloaded_card = reloaded_view
            .items
            .iter()
            .find(|c| c.container == expected.container && c.x == expected.x && c.y == expected.y)
            .unwrap_or_else(|| {
                panic!(
                    "expected spawned item {} at ({}, {}) after reload",
                    expected.code, expected.x, expected.y
                )
            });
        assert_eq!(reloaded_card.code, expected.code);
        assert_eq!(reloaded_card.quality, expected.quality);
        assert_eq!(reloaded_card.item_level, expected.item_level);
        assert_eq!(reloaded_card.is_identified, expected.is_identified);
        assert_eq!(reloaded_card.properties, expected.properties);
    }
}

#[test]
fn shop_temp_inventory_export_guard_quick_move_and_clear_symmetry() {
    let orig_bytes = fixture_bytes(AMAZON_SCROLLS);
    let orig_sections = section_slices(&orig_bytes);
    let mut session = EditorSession::from_bytes(&orig_bytes, "amazon_10_scrolls.d2s")
        .expect("load amazon_10_scrolls");
    let baseline = session.project();
    let orig_r33_count = baseline
        .items
        .iter()
        .filter(|c| c.code.trim() == "r33")
        .count();

    let compact_unique = baseline
        .shop_catalog
        .iter()
        .filter(|c| c.quality == ItemQualityKind::QualityUnique)
        .min_by_key(|c| c.width * c.height)
        .expect("compact unique in catalog")
        .clone();

    let v1 = apply(
        &mut session,
        UiIntent::SpawnShopItem {
            catalog_id: compact_unique.catalog_id.clone(),
            target_container: ShopSpawnTarget::SpawnTempInventory,
        },
    )
    .session
    .unwrap();
    let uniq_idx = v1.items.last().unwrap().index;
    assert!(!v1.export_supported);
    assert!(session.to_save_bytes().is_err());

    let v2 = apply(
        &mut session,
        UiIntent::SpawnShopItem {
            catalog_id: "base:r33".to_string(),
            target_container: ShopSpawnTarget::SpawnTempInventory,
        },
    )
    .session
    .unwrap();
    assert_eq!(v2.container_counts.temp_inventory, 2);
    assert!(session.to_save_bytes().is_err());

    // QuickMoveItem the unique into Stash; 1 rune still remains in TempInventory so export stays guarded.
    let moved = apply(
        &mut session,
        UiIntent::QuickMoveItem {
            item_index: uniq_idx,
            target_container: ContainerKind::Stash,
        },
    )
    .session
    .unwrap();
    let moved_uniq_card = moved
        .items
        .iter()
        .find(|c| {
            c.container == ContainerKind::Stash && c.code.trim() == compact_unique.code.trim()
        })
        .expect("quick-moved unique in Stash")
        .clone();
    assert_eq!(moved.container_counts.temp_inventory, 1);
    assert!(!moved.export_supported);
    assert!(session.to_save_bytes().is_err());

    // ClearTempInventory drops the leftover rune while keeping the quick-moved item in Stash.
    let cleared = apply(&mut session, UiIntent::ClearTempInventory)
        .session
        .unwrap();
    assert_eq!(cleared.container_counts.temp_inventory, 0);
    assert!(cleared.export_supported);

    let exported = session
        .to_save_bytes()
        .expect("export after ClearTempInventory");
    assert_eq!(section_slices(&exported), orig_sections);
    let _ = read_items(&exported);
    maybe_export_proof("02_temp_quick_move_and_clear.d2s", &exported);

    let reloaded = EditorSession::from_bytes(&exported, "02_temp_quick_move_and_clear.d2s")
        .expect("reload exported save");
    let reloaded_view = reloaded.project();
    assert_eq!(reloaded_view.items.len(), baseline.items.len() + 1);
    assert_eq!(
        reloaded_view
            .items
            .iter()
            .filter(|c| c.code.trim() == "r33")
            .count(),
        orig_r33_count,
        "cleared TempInventory rune must not be exported"
    );
    let reloaded_uniq = reloaded_view
        .items
        .iter()
        .find(|c| {
            c.container == ContainerKind::Stash
                && c.x == moved_uniq_card.x
                && c.y == moved_uniq_card.y
        })
        .expect("quick-moved unique preserved in Stash");
    assert_eq!(reloaded_uniq.code, moved_uniq_card.code);
    assert_eq!(reloaded_uniq.quality, moved_uniq_card.quality);
    assert_eq!(reloaded_uniq.properties, moved_uniq_card.properties);
}

#[test]
fn merc_act_switch_restore_discard_and_level_whole_save_symmetry() {
    let orig_bytes = fixture_bytes(ROGUE_MERC);
    let orig_sections = section_slices(&orig_bytes);
    let mut session = EditorSession::from_bytes(&orig_bytes, "TESTASSASSIN_Act1_Rogue.d2s")
        .expect("load rogue merc fixture");
    let initial = session.project();
    assert!(initial.merc.hired);
    assert_eq!(initial.merc.act_index, 1);
    assert_eq!(initial.merc_items.len(), 3);
    let orig_merc_codes: Vec<String> = initial.merc_items.iter().map(|c| c.code.clone()).collect();
    let orig_player_count = initial
        .items
        .iter()
        .filter(|c| {
            !matches!(
                c.container,
                ContainerKind::MercEquipment | ContainerKind::MercReplaced
            )
        })
        .count();

    // Invalid Act and Level bounds reject atomically.
    let bad_act = session.apply_intent(UiIntent::SelectMercAct { act_index: 4 });
    assert!(!bad_act.ok);
    assert_eq!(
        bad_act.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("invalid_merc_act")
    );
    let bad_lvl = session.apply_intent(UiIntent::SetMercLevel { level: 99 });
    assert!(!bad_lvl.ok);
    assert_eq!(
        bad_lvl.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("merc_level_out_of_range")
    );
    assert!(!session.project().dirty);

    // 1. Switch Act 1 -> Act 2: old Rogue and her 3 items stage into MercReplaced; export guarded.
    let act2_view = apply(&mut session, UiIntent::SelectMercAct { act_index: 2 })
        .session
        .unwrap();
    assert_eq!(act2_view.merc.act_index, 2);
    assert!(act2_view.merc_items.is_empty());
    assert_eq!(act2_view.merc_replaced_items.len(), 3);
    assert_eq!(
        act2_view.merc.dismissed.as_ref().map(|d| d.act_index),
        Some(1)
    );
    assert!(!act2_view.export_supported);
    assert!(session.to_save_bytes().is_err());

    // 2. RestoreReplacedMerc restores Act 1 Rogue + all 3 items and clears export guard.
    let restored_view = apply(&mut session, UiIntent::RestoreReplacedMerc)
        .session
        .unwrap();
    assert_eq!(restored_view.merc.act_index, 1);
    assert_eq!(restored_view.merc_items.len(), 3);
    assert!(restored_view.merc_replaced_items.is_empty());
    assert!(restored_view.export_supported);

    let restored_bytes = session
        .to_save_bytes()
        .expect("export after RestoreReplacedMerc");
    let reloaded_restored = EditorSession::from_bytes(&restored_bytes, "restored.d2s")
        .expect("reload restored merc save")
        .project();
    assert_eq!(reloaded_restored.merc.act_index, 1);
    assert_eq!(
        reloaded_restored
            .merc_items
            .iter()
            .map(|c| c.code.clone())
            .collect::<Vec<_>>(),
        orig_merc_codes
    );

    // 3. Switch Act 1 -> Act 5, discard replaced merc + items, set level 77, export & reload.
    apply(&mut session, UiIntent::SelectMercAct { act_index: 5 });
    let discarded = apply(
        &mut session,
        UiIntent::ClearReplacedMerc {
            reclaim_to_storage: false,
        },
    )
    .session
    .unwrap();
    assert!(discarded.merc_replaced_items.is_empty());
    assert!(discarded.merc.dismissed.is_none());
    assert!(discarded.export_supported);

    let leveled = apply(&mut session, UiIntent::SetMercLevel { level: 77 })
        .session
        .unwrap();
    assert_eq!(leveled.merc.stats.level, 77);

    let exported = session.to_save_bytes().expect("export Act 5 lvl 77 merc");
    assert_eq!(section_slices(&exported), orig_sections);
    let _ = read_items(&exported);
    maybe_export_proof("03_merc_act5_discard_lvl77.d2s", &exported);

    let reloaded_final = EditorSession::from_bytes(&exported, "03_merc_act5_discard_lvl77.d2s")
        .expect("reload Act 5 merc save")
        .project();
    assert!(reloaded_final.merc.hired);
    assert_eq!(reloaded_final.merc.act_index, 5);
    assert_eq!(reloaded_final.merc.stats.level, 77);
    assert!(reloaded_final.merc_items.is_empty());
    assert!(reloaded_final.merc_replaced_items.is_empty());
    assert_eq!(
        reloaded_final
            .items
            .iter()
            .filter(|c| !matches!(
                c.container,
                ContainerKind::MercEquipment | ContainerKind::MercReplaced
            ))
            .count(),
        orig_player_count
    );
}

#[test]
fn merc_unhired_level_guard_and_reclaim_storage_symmetry() {
    // Part A: Unhired mercenary must reject SetMercLevel atomically without ghost-merc writeback.
    let unhired_bytes = fixture_bytes(AMAZON_SCROLLS);
    let mut unhired_session = EditorSession::from_bytes(&unhired_bytes, "amazon_10_scrolls.d2s")
        .expect("load amazon_10_scrolls");
    assert!(!unhired_session.project().merc.hired);

    let lvl_rej = unhired_session.apply_intent(UiIntent::SetMercLevel { level: 50 });
    assert!(
        !lvl_rej.ok,
        "SetMercLevel on an unhired mercenary must be rejected"
    );
    assert_eq!(
        lvl_rej.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("merc_not_hired")
    );
    let after_rej = lvl_rej.session.unwrap();
    assert!(!after_rej.dirty);
    assert!(!after_rej.merc.hired);

    let exported_unhired = unhired_session
        .to_save_bytes()
        .expect("export unhired save");
    let reloaded_unhired = EditorSession::from_bytes(&exported_unhired, "unhired.d2s")
        .expect("reload unhired save")
        .project();
    assert!(!reloaded_unhired.merc.hired);

    // Part B1: ClearReplacedMerc { reclaim_to_storage: true } moves replaced items to permanent storage.
    let merc_bytes = fixture_bytes(ROGUE_MERC);
    let orig_sections = section_slices(&merc_bytes);
    let mut reclaim_session =
        EditorSession::from_bytes(&merc_bytes, "rogue_reclaim.d2s").expect("load rogue merc");
    let orig_merc_items: Vec<(String, ItemQualityKind)> = reclaim_session
        .project()
        .merc_items
        .iter()
        .map(|c| (c.code.clone(), c.quality))
        .collect();
    assert_eq!(orig_merc_items.len(), 3);

    apply(
        &mut reclaim_session,
        UiIntent::SelectMercAct { act_index: 2 },
    );
    let reclaimed_view = apply(
        &mut reclaim_session,
        UiIntent::ClearReplacedMerc {
            reclaim_to_storage: true,
        },
    )
    .session
    .unwrap();
    assert!(reclaimed_view.merc_replaced_items.is_empty());
    assert!(reclaimed_view.merc.dismissed.is_none());
    assert!(reclaimed_view.export_supported);

    let exported_reclaimed = reclaim_session
        .to_save_bytes()
        .expect("export reclaimed merc save");
    assert_eq!(section_slices(&exported_reclaimed), orig_sections);
    let _ = read_items(&exported_reclaimed);
    maybe_export_proof("04_merc_reclaim_to_storage.d2s", &exported_reclaimed);

    let reloaded_reclaimed =
        EditorSession::from_bytes(&exported_reclaimed, "04_merc_reclaim_to_storage.d2s")
            .expect("reload reclaimed save")
            .project();
    assert_eq!(reloaded_reclaimed.merc.act_index, 2);
    assert!(reloaded_reclaimed.merc_items.is_empty());
    for (code, quality) in &orig_merc_items {
        assert!(
            reloaded_reclaimed.items.iter().any(|c| {
                matches!(
                    c.container,
                    ContainerKind::Inventory | ContainerKind::Stash | ContainerKind::Cube
                ) && c.code == *code
                    && c.quality == *quality
            }),
            "reclaimed merc item {code} missing from permanent storage after reload"
        );
    }

    // Part B2: When Inventory, Stash, and TempInventory are full, ClearReplacedMerc(reclaim: true)
    // must reject atomically with `no_free_slot` without silently deleting MercReplaced items.
    let mut full_session =
        EditorSession::from_bytes(&merc_bytes, "rogue_full.d2s").expect("load rogue merc");
    while full_session
        .apply_intent(UiIntent::SpawnShopItem {
            catalog_id: "base:r33".to_string(),
            target_container: ShopSpawnTarget::SpawnInventory,
        })
        .ok
    {}
    loop {
        let spawned = full_session.apply_intent(UiIntent::SpawnShopItem {
            catalog_id: "base:r33".to_string(),
            target_container: ShopSpawnTarget::SpawnTempInventory,
        });
        if !spawned.ok {
            break;
        }
        let idx = spawned.session.unwrap().items.last().unwrap().index;
        if !full_session
            .apply_intent(UiIntent::QuickMoveItem {
                item_index: idx,
                target_container: ContainerKind::Stash,
            })
            .ok
        {
            break;
        }
    }
    while full_session
        .apply_intent(UiIntent::SpawnShopItem {
            catalog_id: "base:r33".to_string(),
            target_container: ShopSpawnTarget::SpawnTempInventory,
        })
        .ok
    {}

    apply(&mut full_session, UiIntent::SelectMercAct { act_index: 2 });
    let full_rej = full_session.apply_intent(UiIntent::ClearReplacedMerc {
        reclaim_to_storage: true,
    });
    assert!(
        !full_rej.ok,
        "ClearReplacedMerc(reclaim_to_storage: true) must reject when no storage slot is free instead of deleting items"
    );
    assert_eq!(
        full_rej.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("no_free_slot")
    );
    let after_full_rej = full_rej.session.unwrap();
    assert_eq!(
        after_full_rej.merc_replaced_items.len(),
        3,
        "all 3 staged MercReplaced items must remain intact after failed reclaim"
    );
    assert!(after_full_rej.merc.dismissed.is_some());
}

#[test]
fn rolled_shop_offers_populate_staffmods_and_automagic_with_v3_roundtrip() {
    use d2r_core::data::affix_creation_policy as policy;
    use d2r_core::data::intrinsics::ITEM_INTRINSIC_SOURCES;
    use d2r_core::data::skills::SKILLS;
    use d2r_core::projection::manufacture::roll_shop_offers_for_quality;

    let huffman = HuffmanTree::new();
    let mut staffmod_checked = 0usize;
    let mut automagic_checked = 0usize;

    for seed in 1u64..=40 {
        for quality in [ItemQualityKind::QualityMagic, ItemQualityKind::QualityRare] {
            let offers = roll_shop_offers_for_quality(seed * 97, 30, 85, quality);
            for (offer, item) in offers {
                let code = item.code.trim();
                let bits = item
                    .to_bits_d2r_v3(&huffman)
                    .unwrap_or_else(|e| panic!("v3 serialize failed for {code}: {e}"));
                assert!(!bits.is_empty(), "serialized bits must be non-empty for {code}");

                if let Some(intrinsic) = ITEM_INTRINSIC_SOURCES.iter().find(|s| s.code == code) {
                    if let Some(class) = intrinsic.staffmods_class {
                        let staffmods: Vec<_> = item
                            .properties
                            .iter()
                            .filter(|p| p.stat_id == policy::STAFFMOD_STAT_ID)
                            .collect();
                        assert!(
                            (1..=policy::STAFFMOD_MAX_SKILLS).contains(&staffmods.len()),
                            "expected 1..=3 staffmods on rolled {:?} {code} (offer {}), got {}",
                            quality,
                            offer.offer_id,
                            staffmods.len()
                        );
                        for p in &staffmods {
                            assert!(
                                (1..=i32::from(policy::STAFFMOD_MAX_BONUS)).contains(&p.value),
                                "invalid staffmod bonus {} on {code}",
                                p.value
                            );
                            assert!(
                                SKILLS.iter().any(|s| s.id == p.param && s.charclass == class),
                                "staffmod skill {} does not belong to class {class} on {code}",
                                p.param
                            );
                        }
                        staffmod_checked += 1;
                    }
                    if intrinsic.auto_group.is_some() && item.has_class_specific_data {
                        assert!(
                            item.class_specific_bits.is_some_and(|id| id > 0),
                            "automagic item {code} must carry non-zero class_specific_bits"
                        );
                        automagic_checked += 1;
                    }
                }
            }
        }
    }

    assert!(
        staffmod_checked > 0,
        "expected at least one staffmod-eligible item across rolled shop seeds"
    );
    assert!(
        automagic_checked > 0,
        "expected at least one automagic-eligible item across rolled shop seeds"
    );
}

#[test]
fn merc_act_switch_blocks_replaced_staging_collision_and_keeps_same_act_noop_history() {
    let orig_bytes = fixture_bytes(ROGUE_MERC);
    let mut session = EditorSession::from_bytes(&orig_bytes, "merc-collision-guard.d2s")
        .expect("load rogue merc fixture");
    assert_eq!(session.project().merc.act_index, 1);
    assert_eq!(session.project().merc_items.len(), 3);

    // 1. Same-Act SelectMercAct must be a no-op that preserves Redo stack and Undo depth.
    apply(&mut session, UiIntent::SelectMercAct { act_index: 2 });
    apply(&mut session, UiIntent::Undo);
    let before_noop = session.project();
    let before_bytes = session.to_save_bytes().expect("baseline before same-act");
    assert!(before_noop.can_redo);
    assert_eq!(before_noop.merc.act_index, 1);

    let noop = apply(&mut session, UiIntent::SelectMercAct { act_index: 1 })
        .session
        .unwrap();
    assert!(
        noop.can_redo,
        "same-act SelectMercAct must not wipe Redo stack"
    );
    assert_eq!(noop.can_undo, before_noop.can_undo);
    assert_eq!(
        session.to_save_bytes().expect("bytes after same-act"),
        before_bytes
    );

    // 2. Stage Act 1 Rogue's 3 items, then switch through an unequipped interim Act (2 -> 3).
    apply(&mut session, UiIntent::SelectMercAct { act_index: 2 });
    let act3_view = apply(&mut session, UiIntent::SelectMercAct { act_index: 3 })
        .session
        .unwrap();
    assert_eq!(act3_view.merc.act_index, 3);
    assert!(act3_view.merc_items.is_empty());
    assert_eq!(act3_view.merc_replaced_items.len(), 3);

    // 3. Equip a helm onto Act 3 merc, then verify switching away rejects collision atomically.
    let spawn = apply(
        &mut session,
        UiIntent::SpawnShopItem {
            catalog_id: "base:cap".to_string(),
            target_container: ShopSpawnTarget::SpawnAuto,
        },
    );
    let cap_idx = spawn.session.unwrap().items.last().unwrap().index;
    let equipped = apply(
        &mut session,
        UiIntent::MoveItem {
            item_index: cap_idx,
            target_container: ContainerKind::MercEquipment,
            x: 1,
            y: 0,
        },
    )
    .session
    .unwrap();
    assert_eq!(equipped.merc_items.len(), 1);
    assert_eq!(equipped.merc_replaced_items.len(), 3);

    let act_rej = session.apply_intent(UiIntent::SelectMercAct { act_index: 2 });
    assert!(!act_rej.ok);
    assert_eq!(
        act_rej.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("merc_replaced_staging_occupied")
    );
    let act2_subtype = d2r_core::data::merc_subtypes::merc_subtypes_for_act(2)
        .first()
        .expect("Act 2 subtype entry")
        .subtype_id;
    let sub_rej = session.apply_intent(UiIntent::SelectMercSubtype {
        act_index: 2,
        subtype_id: i32::from(act2_subtype),
    });
    assert!(!sub_rej.ok);
    assert_eq!(
        sub_rej.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("merc_replaced_staging_occupied")
    );
    let still_intact = session.project();
    assert_eq!(still_intact.merc.act_index, 3);
    assert_eq!(still_intact.merc_items.len(), 1);
    assert_eq!(still_intact.merc_replaced_items.len(), 3);

    // 4. Reclaim staged items, switch 3 -> 2, then RestoreReplacedMerc back to equipped Act 3.
    let cleared = apply(
        &mut session,
        UiIntent::ClearReplacedMerc {
            reclaim_to_storage: true,
        },
    )
    .session
    .unwrap();
    assert!(cleared.merc_replaced_items.is_empty());
    assert_eq!(cleared.merc_items.len(), 1);

    let switched = apply(&mut session, UiIntent::SelectMercAct { act_index: 2 })
        .session
        .unwrap();
    assert_eq!(switched.merc.act_index, 2);
    assert!(switched.merc_items.is_empty());
    assert_eq!(switched.merc_replaced_items.len(), 1);

    let restored = apply(&mut session, UiIntent::RestoreReplacedMerc)
        .session
        .unwrap();
    assert_eq!(restored.merc.act_index, 3);
    assert_eq!(restored.merc_items.len(), 1);
    assert!(restored.merc_replaced_items.is_empty());

    let exported = session
        .to_save_bytes()
        .expect("export restored Act 3 merc save");
    let reloaded = EditorSession::from_bytes(&exported, "reloaded-act3.d2s")
        .expect("reload restored Act 3 merc save")
        .project();
    assert_eq!(reloaded.merc.act_index, 3);
    assert_eq!(reloaded.merc_items.len(), 1);
    assert_eq!(reloaded.merc_items[0].code, "cap");

    if let Some(dir) = std::env::var_os("ORTHO_MERC_COLLISION_PROOF_DIR") {
        std::fs::create_dir_all(&dir).expect("create proof dir");
        std::fs::write(
            Path::new(&dir).join("01_merc_staging_collision_guard_symmetry.d2s"),
            &exported,
        )
        .expect("write witness save");
    }
}

#[test]
fn consecutive_rare_shop_rerolls_do_not_coalesce_and_randomize_names() {
    let bytes = fixture_bytes(AMAZON_SCROLLS);
    let mut session = EditorSession::from_bytes(&bytes, "amazon_10_scrolls.d2s")
        .expect("open amazon fixture");

    let mut distinct_names = BTreeSet::new();
    let mut prev_sigs: Option<BTreeSet<(String, i32, String, Vec<String>)>> = None;

    for round in 1..=4 {
        let env = apply(
            &mut session,
            UiIntent::RerollShop {
                ilvl_min: 70,
                ilvl_max: 90,
                quality: Some(ItemQualityKind::QualityRare),
            },
        );
        let view = env.session.expect("session view after rare reroll");
        let rares: Vec<_> = view
            .shop_rolled_items
            .iter()
            .filter(|o| o.quality == ItemQualityKind::QualityRare)
            .collect();
        assert_eq!(rares.len(), 10, "expected 10 rare offers on round {round}");

        let round_sigs: BTreeSet<(String, i32, String, Vec<String>)> = rares
            .iter()
            .map(|o| {
                distinct_names.insert(o.name_en.clone());
                (
                    o.code.clone(),
                    o.item_level,
                    o.summary.clone(),
                    o.properties.clone(),
                )
            })
            .collect();

        if let Some(prev) = &prev_sigs {
            let overlap = round_sigs.intersection(prev).count();
            assert!(
                overlap <= 1,
                "rare shop reroll round {round} coalesced with previous round: {overlap} identical offers"
            );
        }
        prev_sigs = Some(round_sigs);
    }

    assert!(
        distinct_names.len() >= 15,
        "expected diverse rare display names across 40 rerolled offers, got {} ({distinct_names:?})",
        distinct_names.len()
    );
}
