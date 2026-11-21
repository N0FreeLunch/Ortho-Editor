use super::ItemBuilder;
use crate::domain::item::{
    Item, ItemHeader, ItemModule, ItemQuality, RecordedBit,
    entity::D2rV3AuxiliaryData,
    stream::{ItemStreamDialect, PlayerItemStream},
    subdomains::affix::RareAffixSegment,
};
use crate::domain::stats::ItemProperty;
use crate::item::HuffmanTree;
use crate::save::{self, Save};
use d2r_macros::{invariant_test, settled_contract_test};
use serde_json::json;

type Change = (&'static str, fn(ItemBuilder) -> ItemBuilder);

fn source() -> Vec<u8> {
    let _ = dotenvy::dotenv();
    let root = std::env::var_os("D2R_CORE_PATH")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    std::fs::read(root.join("tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_BloodRavenKilled_PreKashya.d2s")).unwrap()
}

fn property(id: u32, value: i32) -> ItemProperty {
    let cost = crate::domain::stats::stat_cost(id).unwrap();
    ItemProperty::new(
        id,
        cost.name.to_string(),
        0,
        value + cost.save_add,
        value,
        Default::default(),
    )
}

fn term() -> ItemProperty {
    let width = crate::data::generated::layout_policy::LEGACY_PROPERTY_STREAM_POLICY.stat_id_bits;
    ItemProperty::new(
        (1u32 << width) - 1,
        "terminator".into(),
        0,
        0,
        0,
        Default::default(),
    )
}

fn bits(bytes: &[u8], item: &Item) -> Vec<bool> {
    (item.range.start..item.range.end)
        .map(|p| bytes[p as usize / 8] & (1 << (p % 8)) != 0)
        .collect()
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
    if let Some(directory) = std::env::var_os("ORTHO_BUILDER_CACHE_PROOF_DIR") {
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

fn assert_collateral(before: &[u8], old: &[Item], after: &[u8], new: &[Item], changed: usize) {
    assert_eq!(old.len(), new.len());
    for (i, (a, b)) in old.iter().zip(new).enumerate() {
        if i != changed {
            assert_eq!(bits(before, a), bits(after, b), "collateral {i}");
        }
    }
    let a = save::map_core_sections(before).unwrap();
    let b = save::map_core_sections(after).unwrap();
    assert_eq!(&before[a.jm_positions[1]..], &after[b.jm_positions[1]..]);
}

#[invariant_test]
fn cached_header_edits_persist_and_inverse_restores_two_item_shapes() {
    let bytes = source();
    let huffman = HuffmanTree::new();
    let original = PlayerItemStream::read(&bytes, &huffman).unwrap();
    assert_eq!(original.dialect, ItemStreamDialect::D2rV3);
    let mut records = Vec::new();
    for (index, level) in [(31, 11u8), (14, 1u8)] {
        let item = &original.items[index];
        assert_eq!(item.level, Some(level));
        assert!(!item.bits.is_empty());
        let mut header = item.header.clone();
        header.level = Some(level + 1);
        let changed = ItemBuilder::with_item(item.clone()).header(header).build();
        assert_eq!(changed.level, Some(level + 1));
        let mut items = original.items.clone();
        items[index] = changed;
        let output = save::rebuild_item_section(&bytes, &items, &huffman, false).unwrap();
        integrity(&output);
        let parsed = PlayerItemStream::read(&output, &huffman).unwrap();
        assert_eq!(
            parsed.items[index].level,
            Some(level + 1),
            "requested edit must reach stored bits"
        );
        assert_ne!(output, bytes);
        assert_collateral(&bytes, &original.items, &output, &parsed.items, index);
        assert_eq!(
            parsed.items[index].socketed_items.len(),
            item.socketed_items.len()
        );
        for (a, b) in item
            .socketed_items
            .iter()
            .zip(&parsed.items[index].socketed_items)
        {
            assert_eq!(bits(&bytes, a), bits(&output, b));
        }
        let mut repeated = parsed.items.clone();
        repeated[index] = ItemBuilder::with_item(repeated[index].clone())
            .header(repeated[index].header.clone())
            .build();
        assert_eq!(
            save::rebuild_item_section(&output, &repeated, &huffman, false).unwrap(),
            output
        );
        repeated[index] = ItemBuilder::with_item(repeated[index].clone())
            .header(item.header.clone())
            .build();
        let inverse = save::rebuild_item_section(&output, &repeated, &huffman, false).unwrap();
        assert_eq!(inverse, bytes);
        integrity(&inverse);
        records.push(json!({"index":index,"before":level,"requested":level+1,"reparsed":level+1,
            "collateral_exact":original.items.len()-1,"children_preserved":item.socketed_items.len(),"inverse_full_save_exact":true,"repeat_exact":true}));
        emit(&format!("header-{index}-forward.d2s"), &output);
        emit(&format!("header-{index}-inverse.d2s"), &inverse);
    }
    emit(
        "header-edit-proof.json",
        &serde_json::to_vec_pretty(
            &json!({"mode":"cached item edit","records":records,"game_confirmation":"unobserved"}),
        )
        .unwrap(),
    );
}

#[settled_contract_test]
fn cached_affixes_and_stat_replacement_reach_reparse() {
    let bytes = source();
    let huffman = HuffmanTree::new();
    let original = PlayerItemStream::read(&bytes, &huffman).unwrap();
    let item = &original.items[14];
    assert_eq!(item.magic_suffix, Some(740));
    let mut records = Vec::new();
    for variant in 0..2 {
        let changed = if variant == 0 {
            ItemBuilder::with_item(item.clone())
                .magic_affixes(Some(0), Some(741))
                .build()
        } else {
            ItemBuilder::with_item(item.clone())
                .properties(vec![property(1, 2), term()])
                .build()
        };
        let mut items = original.items.clone();
        items[14] = changed;
        let output = save::rebuild_item_section(&bytes, &items, &huffman, false).unwrap();
        let parsed = PlayerItemStream::read(&output, &huffman).unwrap();
        if variant == 0 {
            assert_eq!(parsed.items[14].magic_suffix, Some(741));
        } else {
            assert_eq!(
                parsed.items[14]
                    .properties
                    .iter()
                    .find(|p| p.stat_id == 1)
                    .unwrap()
                    .value,
                2
            );
        }
        assert_ne!(output, bytes);
        integrity(&output);
        assert_collateral(&bytes, &original.items, &output, &parsed.items, 14);
        let mut reverted = parsed.items.clone();
        reverted[14] = if variant == 0 {
            ItemBuilder::with_item(reverted[14].clone())
                .magic_affixes(item.magic_prefix, item.magic_suffix)
                .build()
        } else {
            ItemBuilder::with_item(reverted[14].clone())
                .properties(item.properties.clone())
                .build()
        };
        let inverse = save::rebuild_item_section(&output, &reverted, &huffman, false).unwrap();
        assert_eq!(inverse, bytes);
        records.push(json!({"variant":variant,"requested_value_reparsed":true,"collateral_exact":32,"inverse_full_save_exact":true}));
        emit(&format!("field-{variant}-forward.d2s"), &output);
        emit(&format!("field-{variant}-inverse.d2s"), &inverse);
    }
    emit(
        "field-edit-proof.json",
        &serde_json::to_vec_pretty(&records).unwrap(),
    );
}

#[settled_contract_test]
fn changed_inputs_invalidate_all_fifteen_setters() {
    let bytes = source();
    let stream = PlayerItemStream::read(&bytes, &HuffmanTree::new()).unwrap();
    let changes: Vec<Change> = vec![
        ("code", |b| b.code("zzzz")),
        ("version", |b| b.version(255)),
        ("is_compact", |b| b.is_compact(true)),
        ("quality", |b| b.quality(ItemQuality::Rare)),
        ("magic_affixes", |b| b.magic_affixes(Some(1), Some(2))),
        ("graphics", |b| b.graphics(Some(7))),
        ("quality_subtype", |b| b.quality_subtype(Some(1))),
        ("rare_affixes", |b| {
            b.rare_affixes(RareAffixSegment {
                names: [Some(1), Some(2)],
                ..Default::default()
            })
        }),
        ("runeword", |b| {
            b.d2r_v3_runeword_data(20509, None, vec![term()])
        }),
        ("property", |b| b.property(property(0, 1))),
        ("properties", |b| b.properties(vec![term()])),
        ("properties_complete", |b| b.properties_complete(false)),
        ("header", |b| {
            b.header(ItemHeader {
                level: Some(2),
                ..Default::default()
            })
        }),
        ("placement", |b| b.placement(0, 0, 0, 0, 0)),
        ("auxiliary", |b| {
            b.d2r_v3_auxiliary(D2rV3AuxiliaryData {
                save_version: 105,
                stored_in: Some(1),
                ..Default::default()
            })
        }),
    ];
    assert_eq!(changes.len(), 15);
    let mut names = Vec::new();
    for (name, change) in changes {
        let item = change(ItemBuilder::with_item(stream.items[14].clone())).build();
        assert!(item.bits.is_empty(), "stale whole-item cache after {name}");
        if name == "code" {
            assert!(item.body.alpha_code_bits.is_empty());
        }
        names.push(name);
    }
    emit(
        "changed-setters-proof.json",
        &serde_json::to_vec_pretty(&json!({"controls":names,"count":15})).unwrap(),
    );
}

fn auxiliary() -> D2rV3AuxiliaryData {
    D2rV3AuxiliaryData {
        save_version: 105,
        stored_in: Some(0),
        ..Default::default()
    }
}

fn unparsed() -> Item {
    let mut item = ItemBuilder::new()
        .header(ItemHeader {
            version: 101,
            quality: Some(ItemQuality::Normal),
            ..Default::default()
        })
        .code("zzzz")
        .placement(0, 0, 0, 0, 0)
        .d2r_v3_auxiliary(auxiliary())
        .properties(vec![term()])
        .properties_complete(true)
        .d2r_v3_runeword_data(20509, None, vec![term()])
        .build();
    item.modules.push(ItemModule::Opaque(vec![true, false]));
    item.bits = [true, false, true, false, false, true, false, true]
        .into_iter()
        .enumerate()
        .map(|(offset, bit)| RecordedBit {
            bit,
            offset: offset as u64,
        })
        .collect();
    item.body.alpha_code_bits = vec![true, false];
    item
}

#[settled_contract_test]
fn identical_inputs_keep_unparsed_replay_across_fourteen_setters() {
    let changes: Vec<Change> = vec![
        ("code", |b| b.code("zzzz")),
        ("version", |b| b.version(101)),
        ("is_compact", |b| b.is_compact(false)),
        ("quality", |b| b.quality(ItemQuality::Normal)),
        ("magic_affixes", |b| b.magic_affixes(None, None)),
        ("graphics", |b| b.graphics(None)),
        ("quality_subtype", |b| b.quality_subtype(None)),
        ("rare_affixes", |b| {
            b.rare_affixes(RareAffixSegment::default())
        }),
        ("runeword", |b| {
            b.d2r_v3_runeword_data(20509, None, vec![term()])
        }),
        ("properties", |b| b.properties(vec![term()])),
        ("properties_complete", |b| b.properties_complete(true)),
        ("header", |b| b.header(unparsed().header)),
        ("placement", |b| b.placement(0, 0, 0, 0, 0)),
        ("auxiliary", |b| b.d2r_v3_auxiliary(auxiliary())),
    ];
    assert_eq!(changes.len(), 14);
    let original = unparsed();
    let raw = original.bits.iter().map(|b| b.bit).collect::<Vec<_>>();
    assert_eq!(
        ItemBuilder::with_item(original.clone())
            .build()
            .to_bits_d2r_v3(&HuffmanTree::new())
            .unwrap(),
        raw
    );
    let mut names = Vec::new();
    for (name, change) in changes {
        let item = change(ItemBuilder::with_item(original.clone())).build();
        assert_eq!(
            item.bits.len(),
            raw.len(),
            "no-op discarded unparsed cache at {name}"
        );
        assert_eq!(item.body.alpha_code_bits, original.body.alpha_code_bits);
        assert_eq!(item.to_bits_d2r_v3(&HuffmanTree::new()).unwrap(), raw);
        names.push(name);
    }
    emit(
        "unchanged-setters-proof.json",
        &serde_json::to_vec_pretty(&json!({"controls":names,"count":14,"synthetic_only":true}))
            .unwrap(),
    );
}

#[settled_contract_test]
fn invalid_cached_models_reach_writer_guards() {
    let stream = PlayerItemStream::read(&source(), &HuffmanTree::new()).unwrap();
    let changes: Vec<Change> = vec![
        ("version", |b| b.version(255)),
        ("compact_payload", |b| b.is_compact(true)),
        ("rare_without_names", |b| b.quality(ItemQuality::Rare)),
        ("incomplete_properties", |b| b.properties_complete(false)),
        ("property_after_terminator", |b| b.property(property(0, 1))),
        ("unsupported_code", |b| b.code("zzzz")),
    ];
    let mut names = Vec::new();
    for (name, change) in changes {
        let item = change(ItemBuilder::with_item(stream.items[14].clone())).build();
        assert!(
            item.to_bits_d2r_v3(&HuffmanTree::new()).is_err(),
            "cached bytes bypassed {name} guard"
        );
        names.push(name);
    }
    emit(
        "guard-proof.json",
        &serde_json::to_vec_pretty(&json!({"rejected":names,"count":6})).unwrap(),
    );
}
