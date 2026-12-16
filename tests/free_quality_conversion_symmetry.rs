use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{HuffmanTree, Item};
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy,
};
use d2r_core::projection::{EditorSession, ItemQualityKind as Q, ShopSpawnTarget, UiIntent};
const CARRIER: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/savegames/retail/amazon_initial.d2s"
));
fn read(bytes: &[u8]) -> Vec<Item> {
    let s = PlayerItemStream::read(bytes, &HuffmanTree::new()).unwrap();
    assert_eq!(s.dialect, ItemStreamDialect::D2rV3);
    assert!(s.diagnostics.is_empty());
    s.items
}
fn apply(s: &mut EditorSession, i: UiIntent) {
    let result = s.apply_intent(i);
    assert!(result.ok, "API rejection: {:?}", result.rejection);
}
fn recipe(code: &str, magic: bool) -> ManufactureItemSpec {
    ManufactureItemSpec {
        code: code.into(),
        kind: if magic {
            ManufactureKind::ManufactureMagic {
                prefix_id: None,
                suffix_id: None,
            }
        } else {
            ManufactureKind::ManufactureNormal
        },
        roll: ManufactureRollPolicy::RollMinimum,
        item_level: Some(20),
        quantity: None,
        ethereal: false,
        sockets: None,
        staffmods: vec![],
        automagic_row_id: None,
        graphics: if code == "jew" { Some(2) } else { None },
    }
}
fn source(code: &str) -> (usize, Vec<u8>) {
    let mut s = EditorSession::from_bytes(CARRIER, "free-source").unwrap();
    let index = read(CARRIER).len();
    apply(
        &mut s,
        UiIntent::ManufactureItem {
            spec: recipe(code, false),
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    );
    apply(
        &mut s,
        UiIntent::ConvertItemQuality {
            item_index: index as i32,
            quality: Q::QualityMagic,
            preserve_options: true,
            allow_free_quality: false,
        },
    );
    for (stat, value, param) in [(39, 123, 0), (107, 3, 54)] {
        apply(
            &mut s,
            UiIntent::AddItemProperty {
                item_index: index as i32,
                stat_id: stat,
                value,
                param,
            },
        );
    }
    apply(
        &mut s,
        UiIntent::ManufactureItem {
            spec: recipe("cap", false),
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    );
    let bytes = s.to_save_bytes().unwrap();
    let items = read(&bytes);
    assert_eq!(items.len(), 10);
    assert!(items[index].is_identified);
    assert!(!items[index].is_compact);
    assert!(
        items[index]
            .properties
            .iter()
            .any(|p| p.stat_id == 39 && p.value == 123)
    );
    assert!(
        items[index]
            .properties
            .iter()
            .any(|p| p.stat_id == 107 && p.param == 54 && p.value == 3)
    );
    (index, bytes)
}
fn bytes_equal(a: &[u8], b: &[u8], stage: &str) {
    assert!(
        a == b,
        "{stage}: lengths{}->{},first changed byte {:?}",
        a.len(),
        b.len(),
        a.iter().zip(b).position(|(x, y)| x != y)
    );
}
fn bits(b: &[u8], start: u64, end: u64) -> Vec<bool> {
    (start..end)
        .map(|n| b[n as usize / 8] & (1 << (n % 8)) != 0)
        .collect()
}
fn profile(i: &Item) -> Vec<(u32, u32, i32, i32)> {
    i.properties
        .iter()
        .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
        .collect()
}
fn convert(index: usize, target: Q, preserve: bool, free: bool) -> UiIntent {
    UiIntent::ConvertItemQuality {
        item_index: index as i32,
        quality: target,
        preserve_options: preserve,
        allow_free_quality: free,
    }
}
fn custom_case(code: &str, target: Q, preserve: bool, draft: bool) -> serde_json::Value {
    let (index, base) = source(code);
    let original = read(&base);
    let host = &original[index];
    let mut s = EditorSession::from_bytes(&base, "free-conversion").unwrap();
    let original_card = s.project().items[index].clone();
    let free_only = !original_card.allowed_quality_targets.contains(&target);
    assert_eq!(free_only, !(code == "jew" && target == Q::QualityRare));
    if draft {
        apply(
            &mut s,
            UiIntent::OpenItemForgeDraft {
                item_index: index as i32,
            },
        );
    }
    apply(&mut s, convert(index, target, preserve, true));
    if draft {
        bytes_equal(&s.to_save_bytes().unwrap(), &base, "draft isolation");
        assert_eq!(
            s.project().active_item_draft.as_ref().unwrap().card.quality,
            target
        );
    }
    apply(&mut s, UiIntent::Undo);
    let before = s.project();
    let redo = before
        .active_item_draft
        .as_ref()
        .map_or(before.can_redo, |d| d.can_redo);
    assert!(redo, "actual history owner must expose redo");
    if draft {
        assert_eq!(
            before.active_item_draft.as_ref().unwrap().card.quality,
            Q::QualityMagic
        );
    }
    bytes_equal(&s.to_save_bytes().unwrap(), &base, "undo restores original");
    let rejected = s.apply_intent(convert(
        index,
        if free_only { target } else { Q::QualityLow },
        preserve,
        false,
    ));
    assert!(!rejected.ok);
    assert_eq!(
        rejected.rejection.unwrap().raw_code,
        "quality_conversion_unsupported"
    );
    let after = s.project();
    assert_eq!(
        format!("{:?}", before),
        format!("{:?}", after),
        "rejection must preserve projection and both histories"
    );
    apply(&mut s, UiIntent::Redo);
    if draft {
        apply(&mut s, UiIntent::ApplyItemForgeDraft);
    }
    let changed = s.to_save_bytes().unwrap();
    let parsed = read(&changed);
    let item = &parsed[index];
    assert_eq!(parsed.len(), original.len());
    assert!(item.is_completely_parsed());
    assert!(!item.is_compact);
    assert_eq!(item.header.id, host.header.id);
    assert_eq!(
        (
            item.code.as_str(),
            item.x,
            item.y,
            item.location,
            item.multi_graphics_bits
        ),
        (
            host.code.as_str(),
            host.x,
            host.y,
            host.location,
            host.multi_graphics_bits
        )
    );
    assert_eq!(s.project().items[index].quality, target);
    assert_eq!(
        !s.project().items[index]
            .allowed_quality_targets
            .contains(&target),
        free_only
    );
    assert_eq!(bits(&base, 0, 64), bits(&changed, 0, 64));
    assert_eq!(
        bits(&base, 128, host.range.start),
        bits(&changed, 128, item.range.start)
    );
    assert_eq!(
        bits(&base, host.range.end, base.len() as u64 * 8),
        bits(&changed, item.range.end, changed.len() as u64 * 8),
        "following item and sections"
    );
    for (n, (old, new)) in original.iter().zip(&parsed).enumerate() {
        if n != index {
            assert_eq!(
                bits(&base, old.range.start, old.range.end),
                bits(&changed, new.range.start, new.range.end)
            );
            assert_eq!(old.header.id, new.header.id);
        }
    }
    if preserve {
        assert_eq!(profile(host), profile(item));
    } else {
        assert!(
            !item
                .properties
                .iter()
                .any(|p| p.stat_id == 39 && p.value == 123)
        );
        if target == Q::QualityNormal {
            assert!(item.properties.iter().all(|p| p.stat_id == 511));
        }
    }
    let reopened = EditorSession::from_bytes(&changed, "reopened-free").unwrap();
    bytes_equal(&reopened.to_save_bytes().unwrap(), &changed, "reopen exact");
    if draft {
        apply(&mut s, UiIntent::Undo);
        bytes_equal(&s.to_save_bytes().unwrap(), &base, "committed draft undo");
        apply(&mut s, UiIntent::Redo);
        bytes_equal(
            &s.to_save_bytes().unwrap(),
            &changed,
            "committed draft redo",
        );
    }
    if preserve {
        let mut back = EditorSession::from_bytes(&changed, "inverse-quality").unwrap();
        if draft {
            apply(
                &mut back,
                UiIntent::OpenItemForgeDraft {
                    item_index: index as i32,
                },
            );
        }
        apply(&mut back, convert(index, Q::QualityMagic, true, false));
        if draft {
            bytes_equal(
                &back.to_save_bytes().unwrap(),
                &changed,
                "inverse draft isolation",
            );
            apply(&mut back, UiIntent::ApplyItemForgeDraft);
        }
        bytes_equal(
            &back.to_save_bytes().unwrap(),
            &base,
            "inverse quality with options",
        );
    }
    let mut repeat = EditorSession::from_bytes(&changed, "same-quality").unwrap();
    apply(&mut repeat, convert(index, target, preserve, true));
    bytes_equal(
        &repeat.to_save_bytes().unwrap(),
        &changed,
        "same quality idempotence",
    );
    boundaries(&base, &changed, index);
    if !free_only {
        let mut legit = EditorSession::from_bytes(&base, "legit-positive-control").unwrap();
        if draft {
            apply(
                &mut legit,
                UiIntent::OpenItemForgeDraft {
                    item_index: index as i32,
                },
            );
        }
        apply(&mut legit, convert(index, target, preserve, false));
        if draft {
            bytes_equal(
                &legit.to_save_bytes().unwrap(),
                &base,
                "Legit control draft isolation",
            );
            apply(&mut legit, UiIntent::ApplyItemForgeDraft);
        }
        bytes_equal(
            &legit.to_save_bytes().unwrap(),
            &changed,
            "Legit and Free admission parity",
        );
    }
    proof(&format!("source-custom-{code}.d2s"), &base);
    proof(
        &format!("custom-{code}-{target:?}-{preserve}-{draft}.d2s"),
        &changed,
    );
    let row = serde_json::json!({"kind":"custom","code":code,"target":format!("{target:?}"),"preserve":preserve,"draft":draft,"free_only":free_only,"legit_control_verified":if free_only {None}else{Some(true)},"status":"passed","target_start":item.range.start,"target_end":item.range.end,"following_item":parsed[index+1].code.trim(),"properties":profile(item)});
    record(&row);
    row
}
use d2r_macros::invariant_test;
use std::io::Write;

fn proof(name: &str, bytes: &[u8]) {
    if let Some(root) = std::env::var_os("D2R_SYMMETRY_PROOF_DIR") {
        let path = std::path::Path::new(&root).join(name);
        if path.exists() {
            bytes_equal(
                &std::fs::read(&path).unwrap(),
                bytes,
                "repeated source construction",
            );
        } else {
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)
                .unwrap()
                .write_all(bytes)
                .unwrap();
        }
    }
}
fn record(row: &serde_json::Value) {
    if let Some(root) = std::env::var_os("D2R_SYMMETRY_PROOF_DIR") {
        let mut out = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(std::path::Path::new(&root).join("cells.ndjson"))
            .unwrap();
        writeln!(out, "{row}").unwrap();
    }
}
fn boundaries(before: &[u8], after: &[u8], index: usize) {
    let a = read(before);
    let b = read(after);
    assert_eq!(a.len(), 10);
    assert_eq!(a.len(), b.len());
    let old = &a[index];
    let new = &b[index];
    assert_eq!(new.header.id, old.header.id);
    assert_eq!(new.id, old.id);
    assert_eq!(new.level, old.level);
    assert_eq!(
        (
            new.code.as_str(),
            new.header.mode,
            new.location,
            new.x,
            new.y,
            new.page,
            new.multi_graphics_bits
        ),
        (
            old.code.as_str(),
            old.header.mode,
            old.location,
            old.x,
            old.y,
            old.page,
            old.multi_graphics_bits
        )
    );
    assert!(new.is_identified && !new.is_compact && new.is_completely_parsed());
    assert!(new.socketed_items.is_empty());
    assert_eq!(new.sockets, old.sockets);
    assert_eq!(&before[..8], &after[..8]);
    assert_eq!(
        u32::from_le_bytes(after[8..12].try_into().unwrap()) as usize,
        after.len()
    );
    assert_eq!(
        u32::from_le_bytes(after[12..16].try_into().unwrap()),
        d2r_core::engine::checksum::recalculate_checksum(after).unwrap()
    );
    assert_eq!(
        bits(before, 128, old.range.start),
        bits(after, 128, new.range.start)
    );
    assert_eq!(
        bits(before, old.range.end, before.len() as u64 * 8),
        bits(after, new.range.end, after.len() as u64 * 8)
    );
    for (n, (old, new)) in a.iter().zip(&b).enumerate() {
        if n != index {
            assert_eq!(
                bits(before, old.range.start, old.range.end),
                bits(after, new.range.start, new.range.end)
            );
            assert_eq!(old.header.id, new.header.id);
        }
    }
    assert_eq!(b[index + 1].code.trim(), "cap");
    assert!(b[index + 1].range.start >= new.range.end);
}

#[invariant_test]
fn charm_free_quality_matrix_preserves_options_boundaries_and_both_histories() {
    for target in [Q::QualityNormal, Q::QualityRare, Q::QualityCrafted] {
        for preserve in [false, true] {
            for draft in [false, true] {
                custom_case("cm1", target, preserve, draft);
            }
        }
    }
}
#[invariant_test]
fn jewel_free_quality_matrix_includes_legit_rare_control_and_exact_custom_inverse() {
    for target in [Q::QualityNormal, Q::QualityRare, Q::QualityCrafted] {
        for preserve in [false, true] {
            for draft in [false, true] {
                custom_case("jew", target, preserve, draft);
            }
        }
    }
}

fn affix_source(code: &str) -> (usize, Vec<u8>) {
    let (index, base) = source(code);
    let mut s = EditorSession::from_bytes(&base, "affix-backed-source").unwrap();
    apply(&mut s, convert(index, Q::QualityNormal, false, true));
    apply(&mut s, convert(index, Q::QualityMagic, false, false));
    let bytes = s.to_save_bytes().unwrap();
    let items = read(&bytes);
    let host = &items[index];
    assert!(host.magic_prefix.unwrap_or(0) > 0 || host.magic_suffix.unwrap_or(0) > 0);
    assert!(host.properties.iter().any(|p| p.stat_id != 511));
    assert!(host.is_identified);
    (index, bytes)
}
#[invariant_test]
fn affix_backed_payload_survives_lossless_conversion_and_exact_undo_without_assuming_provenance() {
    for (code, target) in [("cm1", Q::QualityNormal), ("jew", Q::QualityCrafted)] {
        for draft in [false, true] {
            let (index, base) = affix_source(code);
            let original = read(&base);
            let mut s = EditorSession::from_bytes(&base, "affix-quality").unwrap();
            if draft {
                apply(
                    &mut s,
                    UiIntent::OpenItemForgeDraft {
                        item_index: index as i32,
                    },
                );
            }
            apply(&mut s, convert(index, target, true, true));
            if draft {
                bytes_equal(&s.to_save_bytes().unwrap(), &base, "affix draft isolation");
                apply(&mut s, UiIntent::ApplyItemForgeDraft);
            }
            let changed = s.to_save_bytes().unwrap();
            let output = read(&changed);
            assert_eq!(s.project().items[index].quality, target);
            assert_eq!(profile(&original[index]), profile(&output[index]));
            boundaries(&base, &changed, index);
            apply(&mut s, UiIntent::Undo);
            bytes_equal(
                &s.to_save_bytes().unwrap(),
                &base,
                "affix provenance restored by undo",
            );
            apply(&mut s, UiIntent::Redo);
            bytes_equal(&s.to_save_bytes().unwrap(), &changed, "affix redo");
            bytes_equal(
                &EditorSession::from_bytes(&changed, "affix-reopen")
                    .unwrap()
                    .to_save_bytes()
                    .unwrap(),
                &changed,
                "affix exact reparse",
            );
            proof(&format!("source-affix-{code}.d2s"), &base);
            proof(&format!("affix-{code}-{target:?}-{draft}.d2s"), &changed);
            record(
                &serde_json::json!({"kind":"affix-backed","code":code,"target":format!("{target:?}"),"draft":draft,"status":"passed","input_affixes":[original[index].magic_prefix,original[index].magic_suffix],"output_magic_affixes":[output[index].magic_prefix,output[index].magic_suffix],"output_rare_affixes":output[index].rare_affixes,"option_profile_equal":true,"quality_inverse_affix_provenance_claim":false}),
            );
        }
    }
}

#[invariant_test]
fn set_quality_alias_matches_explicit_lossy_conversion_and_cancels_atomically() {
    for (code, target) in [("cm1", Q::QualityCrafted), ("jew", Q::QualityNormal)] {
        let (index, base) = source(code);
        let mut expected = EditorSession::from_bytes(&base, "explicit-quality").unwrap();
        apply(&mut expected, convert(index, target, false, true));
        let expected = expected.to_save_bytes().unwrap();
        for draft in [false, true] {
            let mut s = EditorSession::from_bytes(&base, "quality-alias").unwrap();
            let alias = || UiIntent::SetItemQuality {
                item_index: index as i32,
                quality: target,
                allow_free_quality: true,
            };
            if draft {
                apply(
                    &mut s,
                    UiIntent::OpenItemForgeDraft {
                        item_index: index as i32,
                    },
                );
                apply(&mut s, alias());
                bytes_equal(&s.to_save_bytes().unwrap(), &base, "alias isolation");
                apply(&mut s, UiIntent::DiscardItemForgeDraft);
                bytes_equal(&s.to_save_bytes().unwrap(), &base, "alias cancel");
                apply(
                    &mut s,
                    UiIntent::OpenItemForgeDraft {
                        item_index: index as i32,
                    },
                );
            }
            apply(&mut s, alias());
            if draft {
                apply(&mut s, UiIntent::ApplyItemForgeDraft);
            }
            let changed = s.to_save_bytes().unwrap();
            bytes_equal(&changed, &expected, "set/convert alias parity");
            boundaries(&base, &changed, index);
            apply(&mut s, UiIntent::Undo);
            bytes_equal(&s.to_save_bytes().unwrap(), &base, "alias undo");
            apply(&mut s, UiIntent::Redo);
            bytes_equal(&s.to_save_bytes().unwrap(), &expected, "alias redo");
            proof(&format!("alias-{code}-{target:?}-{draft}.d2s"), &changed);
            record(
                &serde_json::json!({"kind":"quality-alias","code":code,"target":format!("{target:?}"),"draft":draft,"status":"passed","whole_save_alias_equal":true}),
            );
        }
    }
}
