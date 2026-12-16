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

fn unsigned(bytes: &[u8], start: u64, count: u64) -> u32 {
    (0..count).fold(0, |v, n| {
        v | ((bytes[((start + n) / 8) as usize] >> ((start + n) % 8) & 1) as u32) << n
    })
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
    let mut s = spec(358, true, false);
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

fn role(id: u32) -> (u32, i32, i32, u64) {
    match id {
        358 => (107, 36, 60, 9),
        400 => (83, 0, 7, 3),
        _ => panic!("unknown role"),
    }
}
fn values(id: u32, key: i32) -> Vec<(u32, i32)> {
    UNIQUE_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == id)
        .unwrap()
        .primary
        .iter()
        .map(|m| {
            (
                m.slot,
                if matches!(m.code, "skill-rand" | "randclassskill") {
                    key
                } else {
                    m.source_min.unwrap()
                },
            )
        })
        .collect()
}
fn selected(bytes: &[u8], index: usize, id: u32, key: i32, bonus: i32) {
    let items = read(bytes);
    let item = &items[index];
    let (stat, _, _, param_bits) = role(id);
    assert_eq!(item.unique_id, Some(id as u16));
    assert!(item.header.is_identified);
    let p = item.properties.iter().find(|p| p.stat_id == stat).unwrap();
    assert_eq!((p.param, p.value, p.raw_value), (key as u32, bonus, bonus));
    assert_eq!(p.range.end - p.range.start, 9 + param_bits + 3);
    assert_eq!(unsigned(bytes, p.range.start, 9), stat);
    assert_eq!(unsigned(bytes, p.range.start + 9, param_bits), key as u32);
    assert_eq!(unsigned(bytes, p.range.end - 3, 3), bonus as u32);
    assert_eq!(
        item.to_bits_d2r_v3(&HuffmanTree::new()).unwrap(),
        bits(bytes, item.range.start, item.range.end)
    );
    assert_eq!(
        EditorSession::from_bytes(bytes, "selected-reopen")
            .unwrap()
            .to_save_bytes()
            .unwrap(),
        bytes
    );
}
fn mask_only(base: &[u8], after: &[u8], index: usize, stat: u32, parameter: bool) {
    assert_eq!(base.len(), after.len());
    let a = read(base);
    let b = read(after);
    let old = a[index]
        .properties
        .iter()
        .find(|p| p.stat_id == stat)
        .unwrap();
    let new = b[index]
        .properties
        .iter()
        .find(|p| p.stat_id == stat)
        .unwrap();
    assert_eq!(old.range, new.range);
    let range = if parameter {
        old.range.start + 9..old.range.end - 3
    } else {
        old.range.end - 3..old.range.end
    };
    for bit in 0..base.len() as u64 * 8 {
        if !(64..128).contains(&bit) && !range.contains(&bit) {
            assert_eq!(
                bits(base, bit, bit + 1),
                bits(after, bit, bit + 1),
                "collateral bit {bit}"
            );
        }
    }
    collateral(base, after, index);
}

#[invariant_test]
fn selected_key_endpoint_and_explicit_factories_match_full_source_free_spans() {
    for id in [358, 400] {
        let (_, low, high, _) = role(id);
        for explicit in [false, true] {
            for choice in 0..3 {
                let key = match choice {
                    0 => low,
                    1 => high,
                    _ => (low + high) / 2,
                };
                let mut recipe = spec(id, explicit, choice == 1);
                if choice == 2 {
                    recipe.roll = ManufactureRollPolicy::RollUnique {
                        values: values(id, key),
                    };
                }
                let mut s = EditorSession::from_bytes(CARRIER, "selected-factory").unwrap();
                let index = read(CARRIER).len();
                create(&mut s, recipe.clone());
                let after = s.to_save_bytes().unwrap();
                selected(&after, index, id, key, 3);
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
fn selected_key_conversions_preserve_following_items_and_both_histories() {
    for id in [358, 400] {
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
            selected(&after, index, id, role(id).1, 3);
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
fn key_edits_preserve_fixed_bonus_query_bounds_and_only_parameter_bits() {
    for id in [358, 400] {
        let (stat, _, high, _) = role(id);
        let (index, base) = target(id, true);
        for draft in [false, true] {
            let mut s = open(&base, index, draft);
            let p = view(&s, index, stat);
            assert_eq!((p.affix_min_value, p.affix_max_value), (Some(3), Some(3)));
            assert!(p.affix_source.is_some() && p.affix_range_strict);
            apply(
                &mut s,
                UiIntent::SetItemPropertyParam {
                    item_index: index as i32,
                    stat_id: stat as i32,
                    param: high,
                },
            );
            let p = view(&s, index, stat);
            assert_eq!(
                (p.param, p.value, p.affix_min_value, p.affix_max_value),
                (high, 3, Some(3), Some(3))
            );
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
                    stat_id: stat as i32,
                    param: -1,
                },
            );
            apply(&mut s, UiIntent::Redo);
            commit(&mut s, draft);
            let after = s.to_save_bytes().unwrap();
            selected(&after, index, id, high, 3);
            mask_only(&base, &after, index, stat, true);
            proof(&format!("key-{id}-{draft}.d2s"), &after);
            apply(&mut s, UiIntent::Undo);
            assert_eq!(s.to_save_bytes().unwrap(), base);
            apply(&mut s, UiIntent::Redo);
            assert_eq!(s.to_save_bytes().unwrap(), after);
        }
    }
}

#[invariant_test]
fn bonus_edits_require_free_mode_and_touch_only_three_value_bits() {
    for id in [358, 400] {
        let (stat, low, _, _) = role(id);
        let (index, base) = target(id, true);
        for draft in [false, true] {
            let mut s = open(&base, index, draft);
            reject(&mut s, mutate(index, stat, 1));
            reject(&mut s, mutate(index, stat, -1));
            apply(
                &mut s,
                UiIntent::SetAffixRangeStrict {
                    item_index: index as i32,
                    stat_id: stat as i32,
                    param: low,
                    strict: false,
                },
            );
            apply(&mut s, mutate(index, stat, 1));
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
                    stat_id: stat as i32,
                    param: -1,
                },
            );
            apply(&mut s, UiIntent::Redo);
            commit(&mut s, draft);
            let after = s.to_save_bytes().unwrap();
            selected(&after, index, id, low, 4);
            mask_only(&base, &after, index, stat, false);
            proof(&format!("bonus-{id}-{draft}.d2s"), &after);
            apply(&mut s, UiIntent::Undo);
            assert_eq!(s.to_save_bytes().unwrap(), base);
            apply(&mut s, UiIntent::Redo);
            assert_eq!(s.to_save_bytes().unwrap(), after);
        }
    }
}

#[invariant_test]
fn foreign_wire_valid_keys_withhold_source_and_bad_factory_keys_are_atomic() {
    let (index, base) = target(358, true);
    for draft in [false, true] {
        let mut s = open(&base, index, draft);
        apply(
            &mut s,
            UiIntent::SetItemPropertyParam {
                item_index: index as i32,
                stat_id: 107,
                param: 3,
            },
        );
        let p = view(&s, index, 107);
        assert_eq!((p.param, p.value), (3, 3));
        assert!(p.affix_source.is_none());
        assert_eq!((p.affix_min_value, p.affix_max_value), (None, None));
        commit(&mut s, draft);
        let after = s.to_save_bytes().unwrap();
        selected(&after, index, 358, 3, 3);
        mask_only(&base, &after, index, 107, true);
        proof(&format!("foreign-358-{draft}.d2s"), &after);
        apply(&mut s, UiIntent::Undo);
        assert_eq!(s.to_save_bytes().unwrap(), base);
        apply(&mut s, UiIntent::Redo);
        assert_eq!(s.to_save_bytes().unwrap(), after);
    }
    for id in [358, 400] {
        let (_, low, high, _) = role(id);
        for key in [low - 1, high + 1] {
            let mut recipe = spec(id, true, false);
            recipe.roll = ManufactureRollPolicy::RollUnique {
                values: values(id, key),
            };
            assert_eq!(
                manufacture_v3_item(&recipe, 42).unwrap_err().raw_code,
                "roll_out_of_range"
            );
            let mut s = EditorSession::from_bytes(CARRIER, "selected-reject").unwrap();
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
