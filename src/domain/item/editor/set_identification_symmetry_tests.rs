use crate::domain::inventory::{InventoryGrid, get_item_size};
use crate::domain::item::{
    Item, ItemBitRange, ItemEditorExt, ItemQuality,
    entity::D2rV3AuxiliaryData,
    stream::{ItemContainer, ItemStreamDialect, PlayerItemStream},
};
use crate::domain::stats::{ItemProperty, ItemStats, StatMaturityTier};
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
    static SET: OnceLock<Fixture> = OnceLock::new();
    static FRESH: OnceLock<Fixture> = OnceLock::new();
    let (cell, path, count) = match key {
        0 => (&SET, "gameplay/items/NEC_ITEM_Set_ArcticMitts_tgl.d2s", 1),
        1 => (
            &FRESH,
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
        let parsed = PlayerItemStream::read(&bytes, &HuffmanTree::new()).unwrap();
        assert_eq!(parsed.dialect, ItemStreamDialect::D2rV3);
        assert_eq!(parsed.items.len(), count);
        Fixture {
            bytes,
            items: parsed.items,
        }
    })
}
fn prepared() -> &'static Fixture {
    static PREPARED: OnceLock<Fixture> = OnceLock::new();
    PREPARED.get_or_init(|| {
        let source = fixture(0);
        let fresh = fixture(1);
        let mut grid = InventoryGrid::new_stash();
        for i in &fresh.items {
            let p = ItemStreamDialect::D2rV3.placement(i);
            assert_ne!(p.container, ItemContainer::Unknown);
            if p.container == ItemContainer::Stash {
                let (w, h) = get_item_size(i.code());
                assert_eq!(grid.bitboard_collision_u128(p.x, p.y, w, h), Some(false));
                assert!(grid.occupy(p.x, p.y, w, h));
            }
        }
        let target = &source.items[0];
        let (w, h) = get_item_size(target.code());
        assert_eq!(
            grid.bitboard_collision_u128(target.x, target.y, w, h),
            Some(false)
        );
        let mut items = fresh.items.clone();
        items.push(target.clone());
        let bytes =
            save::rebuild_item_section(&fresh.bytes, &items, &HuffmanTree::new(), false).unwrap();
        let stream = PlayerItemStream::read(&bytes, &HuffmanTree::new()).unwrap();
        assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
        assert_eq!(stream.items.len(), 9);
        assert_eq!(bits(&bytes, &stream.items[8]), bits(&source.bytes, target));
        Fixture {
            bytes,
            items: stream.items,
        }
    })
}
fn bits(bytes: &[u8], item: &Item) -> Vec<bool> {
    (item.range.start..item.range.end)
        .map(|p| bytes[p as usize / 8] & (1 << (p % 8)) != 0)
        .collect()
}
fn public(item: &Item) -> ItemStats {
    ItemStats {
        properties: item.properties.clone(),
        set_attributes: item.set_attributes.clone(),
        runeword_attributes: item.runeword_attributes.clone(),
    }
}
fn hidden(item: &Item) -> &ItemStats {
    item.body
        .d2r_v3_auxiliary
        .as_ref()
        .unwrap()
        .concealed_stats
        .as_deref()
        .unwrap()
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
fn stats_equal(a: &ItemStats, b: &ItemStats) {
    properties_equal(&a.properties, &b.properties);
    assert_eq!(a.set_attributes.len(), b.set_attributes.len());
    for (a, b) in a.set_attributes.iter().zip(&b.set_attributes) {
        properties_equal(a, b);
    }
    properties_equal(&a.runeword_attributes, &b.runeword_attributes);
}
fn assert_hidden(item: &Item, expected: &ItemStats, count: usize, exact_metadata: bool) {
    assert!(!item.header.is_identified);
    assert_eq!(item.header.flags & (1 << 4), 0);
    assert_eq!(item.set_list_count as usize, count);
    assert_eq!(item.set_attributes.len(), count);
    assert!(item.properties.is_empty() && item.runeword_attributes.is_empty());
    assert!(item.set_attributes.iter().all(Vec::is_empty));
    assert!(
        item.stats.properties.is_empty()
            && item.stats.runeword_attributes.is_empty()
            && item.stats.set_attributes.iter().all(Vec::is_empty)
    );
    if exact_metadata {
        assert_eq!(hidden(item), expected);
    } else {
        stats_equal(hidden(item), expected);
    }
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
    if let Some(dir) = std::env::var_os("ORTHO_SET_IDENT_PROOF_DIR") {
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
fn control(name: &str, count: usize) {
    emit(
        &format!("{name}-controls.json"),
        &serde_json::to_vec_pretty(
            &json!({"name":name,"count":count,"additional_game_witnesses":0}),
        )
        .unwrap(),
    );
}
fn exercise(name: &str, input: &Fixture, index: usize, is_carrier: bool) {
    let h = HuffmanTree::new();
    let original = &input.items[index];
    assert_eq!(original.quality, Some(ItemQuality::Set));
    assert!(original.header.is_identified);
    assert_eq!(original.set_list_count, 2);
    assert_eq!(original.set_attributes.len(), 2);
    assert_eq!(original.range.end - original.range.start, 264);
    let expected = public(original);
    let flags = original
        .body
        .d2r_v3_auxiliary
        .as_ref()
        .unwrap()
        .set_property_flags
        .unwrap();
    assert_eq!(flags.iter().filter(|&&x| x).count(), 2);
    let before = bits(&input.bytes, original);
    let mut same = original.clone();
    for _ in 0..2 {
        same.edit().set_identified(true).commit();
        assert_eq!(same.to_bits_d2r_v3(&h).unwrap(), before);
    }
    let mut items = input.items.clone();
    items[index].edit().set_identified(false);
    assert_hidden(&items[index], &expected, 2, true);
    let uncommitted = items[index].to_bits_d2r_v3(&h).unwrap();
    items[index].edit().commit();
    assert_hidden(&items[index], &expected, 2, true);
    assert_eq!(items[index].to_bits_d2r_v3(&h).unwrap(), uncommitted);
    assert_eq!(
        items[index]
            .body
            .d2r_v3_auxiliary
            .as_ref()
            .unwrap()
            .set_property_flags,
        Some(flags)
    );
    let concealed = save::rebuild_item_section(&input.bytes, &items, &h, false).unwrap();
    integrity(&concealed);
    let parsed = PlayerItemStream::read(&concealed, &h).unwrap();
    assert_eq!(parsed.dialect, ItemStreamDialect::D2rV3);
    assert_eq!(parsed.items.len(), input.items.len());
    let target = &parsed.items[index];
    assert_hidden(target, &expected, 2, false);
    assert_eq!(
        target
            .body
            .d2r_v3_auxiliary
            .as_ref()
            .unwrap()
            .set_property_flags,
        Some(flags)
    );
    let mut body = target.body.clone();
    body.d2r_v3_auxiliary.as_mut().unwrap().concealed_stats = None;
    assert_eq!(body, original.body);
    let after = bits(&concealed, target);
    assert_eq!(after.len(), before.len());
    let changed: Vec<_> = before
        .iter()
        .zip(&after)
        .enumerate()
        .filter_map(|(i, (a, b))| (a != b).then_some(i))
        .collect();
    assert_eq!(changed, vec![4]);
    for (n, (a, b)) in input.items.iter().zip(&parsed.items).enumerate() {
        if n != index {
            assert_eq!(bits(&input.bytes, a), bits(&concealed, b));
        }
    }
    let old_end = input.items.last().unwrap().range.end as usize / 8;
    let new_end = parsed.items.last().unwrap().range.end as usize / 8;
    assert_eq!(&input.bytes[old_end..], &concealed[new_end..]);
    let mut repeated = target.clone();
    let held = hidden(target).clone();
    for _ in 0..2 {
        repeated.edit().set_identified(false).commit();
        assert_eq!(hidden(&repeated), &held);
        assert_eq!(repeated.to_bits_d2r_v3(&h).unwrap(), after);
    }
    let mut restored = parsed.items.clone();
    restored[index].edit().set_identified(true).commit();
    assert!(
        restored[index]
            .body
            .d2r_v3_auxiliary
            .as_ref()
            .unwrap()
            .concealed_stats
            .is_none()
    );
    stats_equal(&public(&restored[index]), &expected);
    let revealed = save::rebuild_item_section(&concealed, &restored, &h, false).unwrap();
    integrity(&revealed);
    assert_eq!(revealed, input.bytes);
    let reveal_parsed = PlayerItemStream::read(&revealed, &h).unwrap();
    assert_eq!(reveal_parsed.items.len(), input.items.len());
    stats_equal(&public(&reveal_parsed.items[index]), &expected);
    let mut repeat_reveal = reveal_parsed.items[index].clone();
    for _ in 0..2 {
        repeat_reveal.edit().set_identified(true).commit();
        assert_eq!(repeat_reveal.to_bits_d2r_v3(&h).unwrap(), before);
    }
    if is_carrier {
        let unprepared =
            save::rebuild_item_section(&revealed, &reveal_parsed.items[..8], &h, false).unwrap();
        integrity(&unprepared);
        assert_eq!(unprepared, fixture(1).bytes);
        emit("carrier-prepared.d2s", &input.bytes);
        emit("carrier-unprepared.d2s", &unprepared);
    }
    emit(&format!("{name}-hidden.d2s"), &concealed);
    emit(&format!("{name}-revealed.d2s"), &revealed);
    emit(&format!("{name}-proof.json"),&serde_json::to_vec_pretty(&json!({"name":name,"target_bits":264,"public_empty_slots":2,"concealed_groups":2,"flags_and_count_preserved":true,"payload_metadata_preserved":true,"public_payload_empty":true,"differences":changed,"collateral_exact":input.items.len()-1,"roots":input.items.len(),"same_input_commit_repeat_exact":true,"inverse_full_save_exact":true,"preparation_inverse_exact":is_carrier,"manufacturing_witnesses_added":0,"actual_socket_children":0,"game_confirmation":"unobserved"})).unwrap());
}

#[invariant_test]
fn reference_set_hide_reveal_preserves_slots_and_entire_save() {
    let source = fixture(0);
    assert_eq!(
        (source.items[0].range.start, source.items[0].range.end),
        (7256, 7520)
    );
    exercise("reference", source, 0, false);
}
#[invariant_test]
fn prepared_carrier_set_hide_reveal_preserves_eight_collateral_items() {
    exercise("carrier", prepared(), 8, true);
}

fn synthetic() -> Item {
    let mut item = Item::default();
    item.header.quality = Some(ItemQuality::Set);
    item.header.is_identified = true;
    item.header.flags |= 1 << 4;
    item.body.d2r_v3_auxiliary = Some(D2rV3AuxiliaryData {
        save_version: 105,
        set_property_flags: Some([true, false, true, false, false]),
        ..Default::default()
    });
    item.set_list_count = 2;
    let mut property = ItemProperty::new(
        83,
        "synthetic owner metadata".into(),
        7,
        2,
        2,
        ItemBitRange { start: 9, end: 26 },
    );
    property.maturity = StatMaturityTier::Inferred;
    property.is_opaque = true;
    property.opaque_bits = Some(vec![true, false, true]);
    item.properties = vec![property.clone()];
    item.set_attributes = vec![vec![property.clone()], vec![property]];
    item.stats = public(&item);
    item
}
#[settled_contract_test]
fn synthetic_set_slots_metadata_and_repeated_owners_are_preserved() {
    let mut item = synthetic();
    let expected = public(&item);
    let flags = item
        .body
        .d2r_v3_auxiliary
        .as_ref()
        .unwrap()
        .set_property_flags;
    for _ in 0..2 {
        item.edit().set_identified(false).commit();
        assert_hidden(&item, &expected, 2, true);
        assert_eq!(
            item.body
                .d2r_v3_auxiliary
                .as_ref()
                .unwrap()
                .set_property_flags,
            flags
        );
    }
    for _ in 0..2 {
        item.edit().set_identified(true).commit();
        assert_eq!(public(&item), expected);
        assert_eq!(item.stats, expected);
        assert!(
            item.body
                .d2r_v3_auxiliary
                .as_ref()
                .unwrap()
                .concealed_stats
                .is_none()
        );
    }
    control("synthetic-transfer", 4);
}
#[settled_contract_test]
fn zero_list_and_existing_legacy_compact_admission_are_preserved() {
    let mut zero = synthetic();
    zero.set_list_count = 0;
    zero.set_attributes.clear();
    zero.stats = public(&zero);
    zero.body
        .d2r_v3_auxiliary
        .as_mut()
        .unwrap()
        .set_property_flags = Some([false; 5]);
    let expected = public(&zero);
    zero.edit().set_identified(false).commit();
    assert_hidden(&zero, &expected, 0, true);
    zero.edit().set_identified(true).commit();
    assert_eq!(public(&zero), expected);
    for kind in 0..3 {
        let mut item = synthetic();
        if kind == 0 {
            item.body.d2r_v3_auxiliary = None;
        } else if kind == 1 {
            item.header.is_compact = true;
        } else {
            item.body.d2r_v3_auxiliary.as_mut().unwrap().save_version = 99;
        }
        let expected = public(&item);
        item.edit().set_identified(false).commit();
        assert_eq!(public(&item), expected);
        assert_eq!(item.stats, expected);
        assert!(
            item.body
                .d2r_v3_auxiliary
                .as_ref()
                .is_none_or(|a| a.concealed_stats.is_none())
        );
    }
    control("admission", 4);
}
#[settled_contract_test]
fn invalid_declared_counts_are_not_silently_repaired() {
    for declared in [0, 1, 3, 255] {
        let mut item = fixture(0).items[0].clone();
        item.set_list_count = declared;
        let expected = public(&item);
        item.edit().set_identified(false).commit();
        assert_eq!(item.set_list_count, declared);
        assert_eq!(hidden(&item), &expected);
        assert!(item.to_bits_d2r_v3(&HuffmanTree::new()).is_err());
    }
    control("invalid-count", 4);
}
#[settled_contract_test]
fn existing_conflicting_concealed_owner_is_not_overwritten() {
    let mut item = fixture(0).items[0].clone();
    let mut conflicting = public(&item);
    conflicting.set_attributes[0][0].value += 1;
    item.body.d2r_v3_auxiliary.as_mut().unwrap().concealed_stats =
        Some(Box::new(conflicting.clone()));
    let expected = public(&item);
    item.edit().set_identified(false).commit();
    assert_eq!(hidden(&item), &conflicting);
    assert_eq!(public(&item), expected);
    assert!(item.to_bits_d2r_v3(&HuffmanTree::new()).is_err());
    control("owner-conflict", 1);
}
