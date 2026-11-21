use crate as d2r_core;
use d2r_core::domain::item::{
    Item, ItemBitRange,
    editor::ItemEditor,
    stream::{ItemStreamDialect, PlayerItemStream},
};
use d2r_core::item::HuffmanTree;
use d2r_core::save::{self, Save};
use d2r_macros::{invariant_test, settled_contract_test};
use serde_json::json;

fn source_bytes() -> Vec<u8> {
    let _ = dotenvy::dotenv();
    let root = std::env::var_os("D2R_CORE_PATH")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    std::fs::read(root.join("tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_BloodRavenKilled_PreKashya.d2s"))
        .expect("socket symmetry fixture must exist")
}

fn range_bits(bytes: &[u8], range: ItemBitRange) -> Vec<bool> {
    assert!(range.start < range.end && range.end <= bytes.len() as u64 * 8);
    (range.start..range.end)
        .map(|offset| bytes[offset as usize / 8] & (1 << (offset % 8)) != 0)
        .collect()
}

fn assert_save_integrity(bytes: &[u8]) {
    let parsed = Save::from_bytes(bytes).unwrap();
    assert_eq!(parsed.header.file_size as usize, bytes.len());
    assert_eq!(
        parsed.header.checksum,
        save::recalculate_checksum(bytes).unwrap()
    );
}

fn emit_proof(name: &str, bytes: &[u8]) {
    if let Some(directory) = std::env::var_os("ORTHO_SOCKET_PROOF_DIR") {
        use std::io::Write;
        let directory = std::path::PathBuf::from(directory);
        assert!(directory.is_absolute() && directory.is_dir());
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(directory.join(name))
            .unwrap();
        file.write_all(bytes).unwrap();
    }
}

#[invariant_test]
fn v3_socket_removal_and_inverse_preserve_item_and_save_boundaries() {
    let source = source_bytes();
    let huffman = HuffmanTree::new();
    let stream = PlayerItemStream::read(&source, &huffman).unwrap();
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    let original = &stream.items[31];
    assert_eq!(original.code.trim(), "ktr");
    assert_eq!((original.range.start, original.range.end), (11488, 11760));
    assert_eq!(original.socketed_items.len(), 1);
    let expected = range_bits(&source, original.range);
    assert_eq!(expected.len(), 272);
    assert_eq!(original.to_bits_d2r_v3(&huffman).unwrap(), expected);
    let original_properties = original.properties.clone();
    let mut items = stream.items.clone();
    let removed = ItemEditor::new(&mut items[31]).remove_socketed_items();
    assert_eq!(removed.len(), 1);
    assert_eq!(items[31].num_socketed_items, 0);
    assert_eq!(
        items[31]
            .body
            .d2r_v3_auxiliary
            .as_ref()
            .unwrap()
            .filled_sockets,
        0
    );
    assert_eq!(items[31].properties, original_properties);
    let empty_bits = items[31].to_bits_d2r_v3(&huffman).unwrap();
    assert_eq!(empty_bits.len(), 192);
    let empty_save = save::rebuild_item_section(&source, &items, &huffman, false).unwrap();
    let empty_stream = PlayerItemStream::read(&empty_save, &huffman).unwrap();
    assert_eq!(empty_stream.dialect, ItemStreamDialect::D2rV3);
    assert_eq!(empty_stream.items.len(), stream.items.len());
    assert!(empty_stream.items[31].socketed_items.is_empty());
    assert_eq!(empty_stream.items[31].num_socketed_items, 0);
    assert_eq!(empty_stream.items[31].sockets, Some(1));
    assert_eq!(empty_stream.items[31].current_durability, Some(49));
    assert_eq!(
        range_bits(&empty_save, empty_stream.items[31].range),
        empty_bits
    );
    for (index, (before, after)) in stream.items.iter().zip(&empty_stream.items).enumerate() {
        if index != 31 {
            assert_eq!(
                range_bits(&source, before.range),
                range_bits(&empty_save, after.range),
                "collateral {index}"
            );
        }
    }
    let before_map = save::map_core_sections(&source).unwrap();
    let empty_map = save::map_core_sections(&empty_save).unwrap();
    assert_eq!(
        &source[before_map.jm_positions[1]..],
        &empty_save[empty_map.jm_positions[1]..]
    );
    assert_eq!(source.len() - empty_save.len(), 10);
    assert_save_integrity(&empty_save);

    for child in removed {
        ItemEditor::new(&mut items[31]).add_socketed_item(child);
    }
    assert_eq!(items[31].num_socketed_items, 1);
    assert_eq!(
        items[31]
            .body
            .d2r_v3_auxiliary
            .as_ref()
            .unwrap()
            .filled_sockets,
        1
    );
    assert_eq!(items[31].properties, original_properties);
    assert_eq!(items[31].stats.properties, original_properties);
    assert_eq!(items[31].to_bits_d2r_v3(&huffman).unwrap(), expected);
    items[31].sync_socket_payload();
    items[31].sync_socket_payload();
    assert_eq!(items[31].properties, original_properties);
    assert_eq!(items[31].to_bits_d2r_v3(&huffman).unwrap(), expected);
    let restored = save::rebuild_item_section(&empty_save, &items, &huffman, false).unwrap();
    assert_eq!(restored, source);
    assert_save_integrity(&restored);
    let restored_stream = PlayerItemStream::read(&restored, &huffman).unwrap();
    assert_eq!(restored_stream.items[31].socketed_items.len(), 1);
    let proof = json!({
        "mode":"public-api-edit-reversal", "independent_manufacture":false,
        "target_index":31,"source_range":[11488,11760],"composite_bits":272,
        "empty_host_bits":192,"removed_children":1,"restored_children":1,
        "collateral_exact":32,"restored_full_save_exact":true,
        "repeated_sync_exact":true,"checksums_valid":true,"game_confirmation":"unobserved"
    });
    emit_proof("removed-child.d2s", &empty_save);
    emit_proof("restored-child.d2s", &restored);
    emit_proof(
        "socket-proof.json",
        &serde_json::to_vec_pretty(&proof).unwrap(),
    );
}

#[settled_contract_test]
fn v3_socket_sync_preserves_identification_and_does_not_synthesize_properties() {
    let stream = PlayerItemStream::read(&source_bytes(), &HuffmanTree::new()).unwrap();
    let mut item = stream.items[31].clone();
    item.header.flags &= !(1 << 4);
    item.header.is_identified = false;
    let properties = item.properties.clone();
    item.sync_socket_payload();
    assert!(!item.header.is_identified);
    assert_eq!(item.header.flags & (1 << 4), 0);
    assert_eq!(item.properties, properties);
    assert_eq!(item.stats.properties, properties);
}

#[settled_contract_test]
fn legacy_socket_sync_retains_recursive_marker_contract() {
    let mut item = Item::empty_for_tests();
    item.header.version = 5;
    item.header.save_is_alpha = true;
    assert!(item.body.d2r_v3_auxiliary.is_none());
    item.add_socketed_item(Item::empty_for_tests());
    assert_eq!(item.num_socketed_items, 1);
    assert_eq!(item.sockets, Some(1));
    assert!(item.header.is_socketed);
    assert_eq!(
        item.properties.iter().filter(|p| p.stat_id == 317).count(),
        1
    );
    assert_eq!(item.stats.properties, item.properties);
    item.sync_socket_payload();
    assert_eq!(
        item.properties.iter().filter(|p| p.stat_id == 317).count(),
        1
    );
}
