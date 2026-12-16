use d2r_core::data::unique_construction::UNIQUE_CREATION_TEMPLATES;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{HuffmanTree, Item};
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy, manufacture_v3_item,
};
use d2r_core::projection::{EditorSession, ItemPropertyView, ShopSpawnTarget, UiIntent};
use d2r_macros::invariant_test;
use std::io::Write;

const CARRIER: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/savegames/retail/amazon_initial.d2s"
));
fn read(bytes: &[u8]) -> Vec<Item> {
    let s = PlayerItemStream::read(bytes, &HuffmanTree::new()).unwrap();
    assert_eq!(s.dialect, ItemStreamDialect::D2rV3);
    assert!(s.diagnostics.is_empty());
    let h = d2r_core::save::Save::from_bytes(bytes).unwrap().header;
    assert_eq!(h.file_size as usize, bytes.len());
    assert_eq!(
        h.checksum,
        d2r_core::save::recalculate_checksum(bytes).unwrap()
    );
    s.items
}

fn bits(bytes: &[u8], start: u64, end: u64) -> Vec<bool> {
    (start..end)
        .map(|p| bytes[p as usize / 8] & (1 << (p % 8)) != 0)
        .collect()
}

fn apply(s: &mut EditorSession, i: UiIntent) {
    let r = s.apply_intent(i);
    assert!(r.ok, "{:?}", r.rejection);
}

fn spec(id: u32, explicit: bool, maximum: bool) -> ManufactureItemSpec {
    let t = UNIQUE_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == id)
        .unwrap();
    ManufactureItemSpec {
        code: if explicit {
            t.code.into()
        } else {
            String::new()
        },
        kind: ManufactureKind::ManufactureUnique {
            unique_id: id as i32,
        },
        roll: if maximum {
            ManufactureRollPolicy::RollMaximum
        } else {
            ManufactureRollPolicy::RollMinimum
        },
        item_level: Some(99),
        quantity: None,
        ethereal: false,
        sockets: None,
        staffmods: vec![],
        automagic_row_id: None,
        graphics: None,
    }
}

fn normal(code: &str) -> ManufactureItemSpec {
    let mut s = spec(256, true, false);
    s.code = code.into();
    s.kind = ManufactureKind::ManufactureNormal;
    s
}

fn create(s: &mut EditorSession, recipe: ManufactureItemSpec) {
    apply(
        s,
        UiIntent::ManufactureItem {
            spec: recipe,
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    );
}

fn proof(name: &str, bytes: &[u8]) {
    if let Some(root) = std::env::var_os("D2R_SYMMETRY_PROOF_DIR") {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(std::path::PathBuf::from(root).join(name))
            .unwrap()
            .write_all(bytes)
            .unwrap();
    }
}

fn target(id: u32, unique: bool) -> (usize, Vec<u8>) {
    let mut s = EditorSession::from_bytes(CARRIER, "event-source").unwrap();
    let index = read(CARRIER).len();
    create(
        &mut s,
        if unique {
            spec(id, true, false)
        } else {
            normal(
                UNIQUE_CREATION_TEMPLATES
                    .iter()
                    .find(|t| t.id == id)
                    .unwrap()
                    .code,
            )
        },
    );
    create(&mut s, normal("cap"));
    let bytes = s.to_save_bytes().unwrap();
    let items = read(&bytes);
    assert_eq!(items.len(), 10);
    assert_eq!(items[index + 1].code.trim(), "cap");
    (index, bytes)
}

fn collateral(before: &[u8], after: &[u8], index: usize) {
    let a = read(before);
    let b = read(after);
    assert_eq!(a.len(), b.len());
    for (n, (x, y)) in a.iter().zip(&b).enumerate() {
        if n != index {
            assert_eq!(
                bits(before, x.range.start, x.range.end),
                bits(after, y.range.start, y.range.end)
            );
            assert_eq!(x.header.id, y.header.id);
        }
    }
    for p in 0..a[index].range.start {
        if !(64..128).contains(&p) {
            assert_eq!(bits(before, p, p + 1), bits(after, p, p + 1));
        }
    }
    assert_eq!(
        bits(before, a[index].range.end, before.len() as u64 * 8),
        bits(after, b[index].range.end, after.len() as u64 * 8)
    );
}

fn open(bytes: &[u8], index: usize, draft: bool) -> EditorSession {
    let mut s = EditorSession::from_bytes(bytes, "event-history").unwrap();
    if draft {
        apply(
            &mut s,
            UiIntent::OpenItemForgeDraft {
                item_index: index as i32,
            },
        );
    }
    s
}

fn commit(s: &mut EditorSession, draft: bool) {
    if draft {
        apply(s, UiIntent::ApplyItemForgeDraft);
    }
}

fn view(s: &EditorSession, index: usize, stat: u32) -> ItemPropertyView {
    let p = s.project();
    let c = p
        .active_item_draft
        .as_ref()
        .map(|d| &d.card)
        .unwrap_or(&p.items[index]);
    c.detailed_properties
        .iter()
        .find(|p| p.stat_id == stat as i32)
        .unwrap()
        .clone()
}

fn reject(s: &mut EditorSession, intent: UiIntent) {
    let before = s.to_save_bytes().unwrap();
    let p = s.project();
    let r = s.apply_intent(intent);
    assert!(!r.ok, "rejection required");
    assert!(r.rejection.is_some());
    let q = s.project();
    assert_eq!(s.to_save_bytes().unwrap(), before);
    assert_eq!(
        (p.dirty, p.can_undo, p.can_redo),
        (q.dirty, q.can_undo, q.can_redo)
    );
    assert_eq!(format!("{:?}", p.items), format!("{:?}", q.items));
    assert_eq!(
        format!("{:?}", p.active_item_draft),
        format!("{:?}", q.active_item_draft)
    );
}

fn mutate(index: usize, stat: u32, delta: i32) -> UiIntent {
    UiIntent::MutateItemProperty {
        item_index: index as i32,
        stat_id: stat as i32,
        delta,
    }
}

fn duration_values(id: u32, value: i32) -> Vec<(u32, i32)> {
    UNIQUE_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == id)
        .unwrap()
        .primary
        .iter()
        .map(|m| {
            (
                m.slot,
                if m.code == "dmg-cold" {
                    value
                } else {
                    m.source_min.unwrap()
                },
            )
        })
        .collect()
}
fn bounds(id: u32) -> (i32, i32) {
    match id {
        256 => (1, 200),
        326 => (4, 44),
        _ => panic!("unknown source"),
    }
}
fn cold(bytes: &[u8], index: usize, id: u32, duration: i32) {
    let items = read(bytes);
    let item = &items[index];
    assert_eq!(item.unique_id, Some(id as u16));
    assert!(item.header.is_identified);
    let (low, high) = bounds(id);
    for (stat, value) in [(54, low), (55, high), (56, duration)] {
        let p = item
            .properties
            .iter()
            .find(|p| (p.stat_id, p.param) == (stat, 0))
            .unwrap();
        assert_eq!((p.value, p.raw_value), (value, value));
    }
    assert_eq!(
        item.to_bits_d2r_v3(&HuffmanTree::new()).unwrap(),
        bits(bytes, item.range.start, item.range.end)
    );
    assert_eq!(
        EditorSession::from_bytes(bytes, "cold-reopen")
            .unwrap()
            .to_save_bytes()
            .unwrap(),
        bytes
    );
}

#[invariant_test]
fn cold_endpoints_and_explicit_duration_match_source_free_full_span() {
    for id in [256, 326] {
        for explicit in [false, true] {
            for choice in 0..3 {
                let (low, high) = bounds(id);
                let duration = match choice {
                    0 => low,
                    1 => high,
                    _ => high - 1,
                };
                let mut recipe = spec(id, explicit, choice == 1);
                if choice == 2 {
                    recipe.roll = ManufactureRollPolicy::RollUnique {
                        values: duration_values(id, duration),
                    };
                }
                let mut s = EditorSession::from_bytes(CARRIER, "cold-manufacture").unwrap();
                let index = read(CARRIER).len();
                create(&mut s, recipe.clone());
                let after = s.to_save_bytes().unwrap();
                cold(&after, index, id, duration);
                let parsed = read(&after);
                assert_eq!(parsed.len(), 9);
                let authored =
                    manufacture_v3_item(&recipe, parsed[index].header.id.unwrap()).unwrap();
                assert!(authored.bits.is_empty() && authored.segments.is_empty());
                assert_eq!(
                    authored.to_bits_d2r_v3(&HuffmanTree::new()).unwrap(),
                    bits(&after, parsed[index].range.start, parsed[index].range.end)
                );
                let old = read(CARRIER);
                for (a, b) in old.iter().zip(&parsed) {
                    assert_eq!(
                        bits(CARRIER, a.range.start, a.range.end),
                        bits(&after, b.range.start, b.range.end)
                    );
                }
                assert_eq!(
                    bits(
                        CARRIER,
                        old.last().unwrap().range.end,
                        CARRIER.len() as u64 * 8
                    ),
                    bits(
                        &after,
                        parsed.last().unwrap().range.end,
                        after.len() as u64 * 8
                    )
                );
                apply(&mut s, UiIntent::Undo);
                assert_eq!(s.to_save_bytes().unwrap(), CARRIER);
                apply(&mut s, UiIntent::Redo);
                assert_eq!(s.to_save_bytes().unwrap(), after);
            }
        }
    }
}

#[invariant_test]
fn cold_conversion_preserves_following_items_and_both_history_owners() {
    for id in [256, 326] {
        let (index, base) = target(id, false);
        proof(&format!("source-{id}.d2s"), &base);
        for draft in [false, true] {
            let mut s = open(&base, index, draft);
            apply(
                &mut s,
                UiIntent::ConvertItemToUnique {
                    item_index: index as i32,
                    unique_id: id as i32,
                    allow_any_base: false,
                },
            );
            if draft {
                assert_eq!(s.to_save_bytes().unwrap(), base);
                apply(&mut s, UiIntent::Undo);
                apply(&mut s, UiIntent::Redo);
            }
            commit(&mut s, draft);
            let after = s.to_save_bytes().unwrap();
            cold(&after, index, id, bounds(id).0);
            collateral(&base, &after, index);
            let parsed = read(&after);
            let authored =
                manufacture_v3_item(&spec(id, true, false), parsed[index].header.id.unwrap())
                    .unwrap();
            assert_eq!(
                authored
                    .properties
                    .iter()
                    .map(|p| (p.stat_id, p.param, p.value))
                    .collect::<Vec<_>>(),
                parsed[index]
                    .properties
                    .iter()
                    .map(|p| (p.stat_id, p.param, p.value))
                    .collect::<Vec<_>>()
            );
            proof(&format!("convert-{id}-{draft}.d2s"), &after);
            apply(&mut s, UiIntent::Undo);
            assert_eq!(s.to_save_bytes().unwrap(), base);
            apply(&mut s, UiIntent::Redo);
            assert_eq!(s.to_save_bytes().unwrap(), after);
        }
    }
}

#[invariant_test]
fn duration_ranges_and_eight_bit_edits_preserve_damage_and_real_redo() {
    for id in [256, 326] {
        let (low, high) = bounds(id);
        let (index, base) = target(id, true);
        for draft in [false, true] {
            let mut s = open(&base, index, draft);
            let duration = view(&s, index, 56);
            assert_eq!(
                (duration.affix_min_value, duration.affix_max_value),
                (Some(low), Some(high))
            );
            assert!(duration.affix_source.is_some() && duration.affix_range_strict);
            for (stat, value) in [(54, low), (55, high)] {
                let p = view(&s, index, stat);
                assert_eq!(
                    (p.affix_min_value, p.affix_max_value),
                    (Some(value), Some(value))
                );
            }
            reject(&mut s, mutate(index, 56, -1));
            apply(&mut s, mutate(index, 56, 1));
            apply(&mut s, UiIntent::Undo);
            let p = s.project();
            assert!(
                p.active_item_draft
                    .as_ref()
                    .map_or(p.can_redo, |d| d.can_redo)
            );
            reject(
                &mut s,
                UiIntent::SetItemPropertyParam {
                    item_index: index as i32,
                    stat_id: 56,
                    param: 1,
                },
            );
            apply(&mut s, UiIntent::Redo);
            commit(&mut s, draft);
            let after = s.to_save_bytes().unwrap();
            cold(&after, index, id, low + 1);
            collateral(&base, &after, index);
            assert_eq!(base.len(), after.len());
            let parsed = read(&base);
            let field = parsed[index]
                .properties
                .iter()
                .find(|p| p.stat_id == 56)
                .unwrap()
                .range
                .end
                - 8;
            for bit in 0..base.len() as u64 * 8 {
                if !(64..128).contains(&bit) && !(field..field + 8).contains(&bit) {
                    assert_eq!(
                        bits(&base, bit, bit + 1),
                        bits(&after, bit, bit + 1),
                        "collateral bit {bit}"
                    );
                }
            }
            proof(&format!("edit-{id}-{draft}.d2s"), &after);
            apply(&mut s, UiIntent::Undo);
            assert_eq!(s.to_save_bytes().unwrap(), base);
            apply(&mut s, UiIntent::Redo);
            assert_eq!(s.to_save_bytes().unwrap(), after);
            let mut upper = open(&base, index, draft);
            apply(&mut upper, mutate(index, 56, high - low));
            reject(&mut upper, mutate(index, 56, 1));
            commit(&mut upper, draft);
            cold(&upper.to_save_bytes().unwrap(), index, id, high);
        }
    }
}

#[invariant_test]
fn explicit_duration_refusals_preserve_bytes_and_populated_history() {
    for id in [256, 326] {
        let (low, high) = bounds(id);
        for invalid in [low - 1, high + 1] {
            let mut recipe = spec(id, true, false);
            recipe.roll = ManufactureRollPolicy::RollUnique {
                values: duration_values(id, invalid),
            };
            assert_eq!(
                manufacture_v3_item(&recipe, 42).unwrap_err().raw_code,
                "roll_out_of_range"
            );
            let mut s = EditorSession::from_bytes(CARRIER, "cold-reject").unwrap();
            create(&mut s, normal("cap"));
            apply(&mut s, UiIntent::Undo);
            assert!(s.project().can_redo);
            reject(
                &mut s,
                UiIntent::ManufactureItem {
                    spec: recipe,
                    target_container: ShopSpawnTarget::SpawnInventory,
                },
            );
            apply(&mut s, UiIntent::Redo);
        }
    }
}
