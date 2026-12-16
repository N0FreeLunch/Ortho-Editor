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
// Source operands are chance, skill level and resolved skill identity.
const EVENTS: [(u32, u32, u32, u32, i32); 10] = [
    (315, 196, 87, 6, 50),
    (349, 197, 48, 44, 100),
    (392, 197, 53, 47, 100),
    (393, 197, 59, 37, 100),
    (394, 197, 56, 31, 100),
    (395, 197, 92, 51, 100),
    (396, 199, 48, 41, 100),
    (397, 199, 44, 43, 100),
    (398, 199, 46, 29, 100),
    (399, 199, 278, 23, 100),
];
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
    let mut s = spec(315, true, false);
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
fn event(bytes: &[u8], index: usize, id: u32, chance_override: Option<i32>) {
    let items = read(bytes);
    let item = &items[index];
    let (_, stat, skill, level, chance) = *EVENTS.iter().find(|e| e.0 == id).unwrap();
    assert_eq!(item.unique_id, Some(u16::try_from(id).unwrap()));
    assert!(item.header.is_identified);
    let p = item.properties.iter().find(|p| p.stat_id == stat).unwrap();
    let chance = chance_override.unwrap_or(chance);
    assert_eq!(
        (p.param, p.value, p.raw_value),
        ((skill << 6) | level, chance, chance)
    );
    assert_eq!(p.range.end - p.range.start, 32);
    assert_eq!(unsigned(bytes, p.range.start, 9), stat);
    assert_eq!(unsigned(bytes, p.range.start + 9, 16), (skill << 6) | level);
    assert_eq!(unsigned(bytes, p.range.start + 25, 7), chance as u32);
    assert_eq!(
        item.to_bits_d2r_v3(&HuffmanTree::new()).unwrap(),
        bits(bytes, item.range.start, item.range.end)
    );
    assert_eq!(
        EditorSession::from_bytes(bytes, "event-reopen")
            .unwrap()
            .to_save_bytes()
            .unwrap(),
        bytes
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

#[invariant_test]
fn all_ten_templates_have_source_free_endpoint_and_full_span_api_parity() {
    for (id, _, _, _, _) in EVENTS {
        for explicit in [false, true] {
            for maximum in [false, true] {
                let recipe = spec(id, explicit, maximum);
                let mut s = EditorSession::from_bytes(CARRIER, "event-manufacture").unwrap();
                let index = read(CARRIER).len();
                create(&mut s, recipe.clone());
                let bytes = s.to_save_bytes().unwrap();
                let items = read(&bytes);
                assert_eq!(items.len(), 9);
                event(&bytes, index, id, None);
                let authored =
                    manufacture_v3_item(&recipe, items[index].header.id.unwrap()).unwrap();
                assert!(authored.bits.is_empty() && authored.segments.is_empty());
                assert_eq!(
                    authored.to_bits_d2r_v3(&HuffmanTree::new()).unwrap(),
                    bits(&bytes, items[index].range.start, items[index].range.end)
                );
                let old = read(CARRIER);
                for (a, b) in old.iter().zip(&items) {
                    assert_eq!(
                        bits(CARRIER, a.range.start, a.range.end),
                        bits(&bytes, b.range.start, b.range.end)
                    );
                }
                assert_eq!(
                    bits(
                        CARRIER,
                        old.last().unwrap().range.end,
                        CARRIER.len() as u64 * 8
                    ),
                    bits(
                        &bytes,
                        items.last().unwrap().range.end,
                        bytes.len() as u64 * 8
                    )
                );
                apply(&mut s, UiIntent::Undo);
                assert_eq!(s.to_save_bytes().unwrap(), CARRIER);
                apply(&mut s, UiIntent::Redo);
                assert_eq!(s.to_save_bytes().unwrap(), bytes);
            }
        }
    }
}

#[invariant_test]
fn conversion_preserves_real_following_items_and_both_history_owners() {
    for id in [315, 349, 396] {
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
                let p = s.project();
                assert!(p.active_item_draft.as_ref().unwrap().can_undo);
                assert_eq!(s.to_save_bytes().unwrap(), base);
                apply(&mut s, UiIntent::Undo);
                apply(&mut s, UiIntent::Redo);
            }
            commit(&mut s, draft);
            let after = s.to_save_bytes().unwrap();
            event(&after, index, id, None);
            collateral(&base, &after, index);
            let item = &read(&after)[index];
            let authored =
                manufacture_v3_item(&spec(id, true, false), item.header.id.unwrap()).unwrap();
            // Conversion and manufacture use independently selected entrypoints but the same source contract.
            assert_eq!(
                authored
                    .properties
                    .iter()
                    .map(|p| (p.stat_id, p.param, p.value))
                    .collect::<Vec<_>>(),
                item.properties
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
fn chance_edits_touch_only_seven_value_bits_and_preserve_real_redo() {
    for id in [315, 349, 396] {
        let (_, stat, _, _, chance) = *EVENTS.iter().find(|e| e.0 == id).unwrap();
        let (index, base) = target(id, true);
        for draft in [false, true] {
            let mut s = open(&base, index, draft);
            let p = view(&s, index, stat);
            if id == 349 {
                let existing_trigger = view(&s, index, 201);
                assert_eq!(
                    (
                        existing_trigger.affix_min_value,
                        existing_trigger.affix_max_value
                    ),
                    (Some(10), Some(10))
                );
            }
            assert_eq!(
                (p.affix_min_value, p.affix_max_value),
                (Some(chance), Some(chance))
            );
            assert!(p.affix_source.is_some() && p.affix_range_strict);
            reject(&mut s, mutate(index, stat, -1));
            apply(
                &mut s,
                UiIntent::SetAffixRangeStrict {
                    item_index: index as i32,
                    stat_id: stat as i32,
                    param: p.param,
                    strict: false,
                },
            );
            apply(&mut s, mutate(index, stat, -1));
            apply(&mut s, UiIntent::Undo);
            let q = s.project();
            assert!(
                q.active_item_draft
                    .as_ref()
                    .map_or(q.can_redo, |d| d.can_redo)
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
            event(&after, index, id, Some(chance - 1));
            collateral(&base, &after, index);
            assert_eq!(base.len(), after.len());
            let items = read(&base);
            let field = items[index]
                .properties
                .iter()
                .find(|p| p.stat_id == stat)
                .unwrap()
                .range
                .start
                + 25;
            for bit in 0..base.len() as u64 * 8 {
                if !(64..128).contains(&bit) && !(field..field + 7).contains(&bit) {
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
        }
    }
}

#[invariant_test]
fn invalid_trigger_chance_rolls_and_base_mismatches_are_atomic() {
    let values = vec![(1, 240), (2, 25), (3, 33), (4, 50), (5, 30)];
    for invalid in [49, 51] {
        let mut recipe = spec(315, true, false);
        let mut slots = values.clone();
        slots[3].1 = invalid;
        recipe.roll = ManufactureRollPolicy::RollUnique { values: slots };
        let e = manufacture_v3_item(&recipe, 42).unwrap_err();
        assert_eq!(e.raw_code, "roll_out_of_range");
        let mut s = EditorSession::from_bytes(CARRIER, "event-reject").unwrap();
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
    let (index, base) = target(315, false);
    for draft in [false, true] {
        let mut s = open(&base, index, draft);
        reject(
            &mut s,
            UiIntent::ConvertItemToUnique {
                item_index: index as i32,
                unique_id: 349,
                allow_any_base: false,
            },
        );
    }
}
