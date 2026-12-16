use d2r_core::data::stat_costs::STAT_COSTS;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{HuffmanTree, Item};
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy, manufacture_v3_item,
};
use d2r_core::projection::{EditorSession, ItemPropertyView, ShopSpawnTarget, UiIntent};
use d2r_macros::invariant_test;

const CARRIER: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/savegames/retail/amazon_initial.d2s"
));
type Bounds = (i32, i32, i32);
const CASES: &[(i32, &str, &[Bounds])] = &[
    (
        301,
        "7cr",
        &[
            (52, 250, 250),
            (53, 500, 500),
            (54, 250, 250),
            (55, 500, 500),
            (56, 250, 250),
            (17, 230, 270),
            (18, 230, 270),
        ],
    ),
    (41, "kri", &[(57, 460, 460), (58, 460, 460), (59, 100, 100)]),
    (17, "wsp", &[(54, 3, 3), (55, 5, 5), (56, 75, 75)]),
    (8, "gax", &[(48, 15, 15), (49, 35, 35)]),
    (7, "btx", &[(50, 1, 1), (51, 40, 40)]),
    (16, "gsc", &[(21, 3, 3), (22, 7, 7)]),
    (0, "hax", &[(17, 60, 70), (18, 60, 70)]),
];
fn read(bytes: &[u8]) -> Vec<Item> {
    let stream = PlayerItemStream::read(bytes, &HuffmanTree::new()).unwrap();
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    assert!(stream.diagnostics.is_empty());
    stream.items
}
fn apply(s: &mut EditorSession, intent: UiIntent) {
    let r = s.apply_intent(intent);
    assert!(r.ok, "{:?}", r.rejection);
}
fn spec(id: i32, code: &str, maximum: bool) -> ManufactureItemSpec {
    ManufactureItemSpec {
        code: code.into(),
        kind: ManufactureKind::ManufactureUnique { unique_id: id },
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
fn manufactured(recipe: ManufactureItemSpec) -> (usize, Vec<u8>) {
    let index = read(CARRIER).len();
    let mut s = EditorSession::from_bytes(CARRIER, "damage-range.d2s").unwrap();
    apply(
        &mut s,
        UiIntent::ManufactureItem {
            spec: recipe,
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    );
    (index, s.to_save_bytes().unwrap())
}
fn view(s: &EditorSession, index: usize, stat: i32, param: i32) -> ItemPropertyView {
    let v = s.project();
    let card = v
        .active_item_draft
        .as_ref()
        .map(|d| &d.card)
        .unwrap_or(&v.items[index]);
    card.detailed_properties
        .iter()
        .find(|p| (p.stat_id, p.param) == (stat, param))
        .unwrap_or_else(|| {
            panic!(
                "Missing detailed stat {stat}/{param}; available {:?}",
                card.detailed_properties
                    .iter()
                    .map(|p| (p.stat_id, p.param))
                    .collect::<Vec<_>>()
            )
        })
        .clone()
}
fn assert_bounds(s: &EditorSession, index: usize, stat: i32, param: i32, min: i32, max: i32) {
    let p = view(s, index, stat, param);
    assert_eq!(
        (p.affix_min_value, p.affix_max_value),
        (Some(min), Some(max)),
        "stat {stat}/{param}"
    );
    assert!(p.affix_source.is_some() && p.affix_range_strict);
}
fn session(base: &[u8], index: usize, draft: bool) -> EditorSession {
    let mut s = EditorSession::from_bytes(base, "damage-edit.d2s").unwrap();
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
fn edit(index: usize, stat: i32, delta: i32) -> UiIntent {
    UiIntent::MutateItemProperty {
        item_index: index as i32,
        stat_id: stat,
        delta,
    }
}
fn free(s: &mut EditorSession, index: usize, stat: i32, strict: bool) {
    apply(
        s,
        UiIntent::SetAffixRangeStrict {
            item_index: index as i32,
            stat_id: stat,
            param: 0,
            strict,
        },
    );
}
fn commit(s: &mut EditorSession, draft: bool) {
    if draft {
        apply(s, UiIntent::ApplyItemForgeDraft);
    }
}
fn reject(s: &mut EditorSession, intent: UiIntent) {
    let bytes = s.to_save_bytes().unwrap();
    let before = s.project();
    let r = s.apply_intent(intent);
    assert!(!r.ok);
    let after = s.project();
    assert_eq!(format!("{:?}", before.items), format!("{:?}", after.items));
    assert_eq!(
        format!("{:?}", before.active_item_draft),
        format!("{:?}", after.active_item_draft)
    );
    assert_eq!(
        (before.dirty, before.can_undo, before.can_redo),
        (after.dirty, after.can_undo, after.can_redo)
    );
    assert_eq!(s.to_save_bytes().unwrap(), bytes);
}
fn bits(bytes: &[u8], start: u64, end: u64) -> Vec<bool> {
    (start..end)
        .map(|b| bytes[b as usize / 8] & (1 << (b % 8)) != 0)
        .collect()
}
fn collateral(bytes: &[u8]) {
    let a = read(CARRIER);
    let b = read(bytes);
    assert_eq!(a.len() + 1, b.len());
    for (a, b) in a.iter().zip(&b) {
        assert_eq!(
            bits(CARRIER, a.range.start, a.range.end),
            bits(bytes, b.range.start, b.range.end)
        );
    }
    for bit in 0..a[0].range.start - 16 {
        if !(64..128).contains(&bit) {
            assert_eq!(bits(CARRIER, bit, bit + 1), bits(bytes, bit, bit + 1));
        }
    }
    assert_eq!(
        bits(
            CARRIER,
            a.last().unwrap().range.end,
            CARRIER.len() as u64 * 8
        ),
        bits(bytes, b.last().unwrap().range.end, bytes.len() as u64 * 8)
    );
}
fn selected_value_only(base: &[u8], changed: &[u8], index: usize, stat: i32, value: i32) {
    let a = read(base);
    let b = read(changed);
    assert_eq!(base.len(), changed.len());
    assert_eq!(a[index].range, b[index].range);
    let selected_ids: &[u32] = if matches!(stat, 17 | 18) {
        &[17, 18]
    } else {
        &[stat as u32]
    };
    let selected: Vec<_> = a[index]
        .properties
        .iter()
        .filter(|p| selected_ids.contains(&p.stat_id))
        .map(|p| {
            let cost = STAT_COSTS.iter().find(|c| c.id == p.stat_id).unwrap();
            p.range.end - u64::from(cost.save_bits)..p.range.end
        })
        .collect();
    assert_eq!(selected.len(), selected_ids.len());
    assert_eq!(a[index].properties.len(), b[index].properties.len());
    for (old, new) in a[index].properties.iter().zip(&b[index].properties) {
        if selected_ids.contains(&old.stat_id) {
            let cost = STAT_COSTS.iter().find(|c| c.id == old.stat_id).unwrap();
            assert_eq!(
                (new.param, new.value, new.raw_value),
                (old.param, value, value + cost.save_add)
            );
        } else {
            assert_eq!(
                (old.stat_id, old.param, old.value, old.raw_value),
                (new.stat_id, new.param, new.value, new.raw_value)
            );
        }
    }
    for bit in 0..base.len() as u64 * 8 {
        if !(64..128).contains(&bit) && !selected.iter().any(|range| range.contains(&bit)) {
            assert_eq!(bits(base, bit, bit + 1), bits(changed, bit, bit + 1));
        }
    }
    collateral(changed);
    assert_eq!(
        EditorSession::from_bytes(changed, "reopen.d2s")
            .unwrap()
            .to_save_bytes()
            .unwrap(),
        changed
    );
}
fn proof(name: &str, bytes: &[u8]) {
    if let Some(root) = std::env::var_os("D2R_SYMMETRY_PROOF_DIR") {
        use std::io::Write;
        std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(std::path::PathBuf::from(root).join(name))
            .unwrap()
            .write_all(bytes)
            .unwrap();
    }
}

#[invariant_test]
fn seven_grouped_roles_resolve_actual_saved_channel_endpoints() {
    for &(id, code, channels) in CASES {
        for maximum in [false, true] {
            let recipe = spec(id, code, maximum);
            let model = manufacture_v3_item(&recipe, 0xA141_0001).unwrap();
            assert!(model.bits.is_empty() && model.segments.is_empty());
            let (index, bytes) = manufactured(recipe);
            let (_, inferred) = manufactured(spec(id, "", maximum));
            assert_eq!(bytes, inferred);
            let parsed = read(&bytes);
            assert!(parsed[index].is_completely_parsed());
            let s = session(&bytes, index, false);
            for &(stat, min, max) in channels {
                assert_bounds(&s, index, stat, 0, min, max);
                let wanted = if maximum { max } else { min };
                assert_eq!(
                    parsed[index]
                        .properties
                        .iter()
                        .find(|p| p.stat_id == stat as u32)
                        .unwrap()
                        .value,
                    wanted
                );
            }
            collateral(&bytes);
            proof(&format!("range-factory-{id}-{maximum}.d2s"), &bytes);
        }
    }
}

#[invariant_test]
fn fixed_strict_rejections_preserve_direct_draft_and_remaining_redo() {
    for &(id, code, channels) in CASES {
        let (index, base) = manufactured(spec(id, code, false));
        for &(stat, min, max) in channels.iter().filter(|c| c.1 == c.2) {
            for draft in [false, true] {
                let mut s = session(&base, index, draft);
                assert_bounds(&s, index, stat, 0, min, max);
                reject(&mut s, edit(index, stat, if min > 0 { -1 } else { 1 }));
            }
        }
    }
    let (index, base) = manufactured(spec(301, "7cr", false));
    for draft in [false, true] {
        let mut s = session(&base, index, false);
        free(&mut s, index, 53, false);
        apply(&mut s, edit(index, 53, -1));
        let changed = s.to_save_bytes().unwrap();
        apply(&mut s, UiIntent::Undo);
        assert_eq!(s.to_save_bytes().unwrap(), base);
        assert!(s.project().can_redo);
        free(&mut s, index, 53, true);
        if draft {
            apply(
                &mut s,
                UiIntent::OpenItemForgeDraft {
                    item_index: index as i32,
                },
            );
        }
        reject(&mut s, edit(index, 53, -1));
        if draft {
            apply(&mut s, UiIntent::DiscardItemForgeDraft);
        }
        apply(&mut s, UiIntent::Redo);
        assert_eq!(s.to_save_bytes().unwrap(), changed);
    }
}

#[invariant_test]
fn free_fixed_edits_preserve_exact_selected_value_bits_and_inverse() {
    for &(id, code, channels) in CASES {
        let (index, base) = manufactured(spec(id, code, false));
        for &(stat, value, _) in channels.iter().filter(|c| c.1 == c.2) {
            let mut observed = None;
            for draft in [false, true] {
                let delta = if value > 0 { -1 } else { 1 };
                let mut s = session(&base, index, draft);
                free(&mut s, index, stat, false);
                apply(&mut s, edit(index, stat, delta));
                if draft {
                    assert_eq!(s.to_save_bytes().unwrap(), base);
                }
                commit(&mut s, draft);
                let changed = s.to_save_bytes().unwrap();
                selected_value_only(&base, &changed, index, stat, value + delta);
                if id == 301 && stat == 53 {
                    proof(&format!("fixed-free-{draft}.d2s"), &changed);
                }
                if let Some(other) = &observed {
                    assert_eq!(other, &changed);
                } else {
                    observed = Some(changed.clone());
                }
                apply(&mut s, UiIntent::Undo);
                assert_eq!(s.to_save_bytes().unwrap(), base);
                apply(&mut s, UiIntent::Redo);
                assert_eq!(s.to_save_bytes().unwrap(), changed);
                if draft {
                    apply(
                        &mut s,
                        UiIntent::OpenItemForgeDraft {
                            item_index: index as i32,
                        },
                    );
                }
                free(&mut s, index, stat, false);
                apply(&mut s, edit(index, stat, -delta));
                commit(&mut s, draft);
                assert_eq!(s.to_save_bytes().unwrap(), base);
            }
        }
    }
}

#[invariant_test]
fn enhanced_damage_uses_roll_bounds_and_retains_free_wire_limits() {
    for (id, code, min, max) in [(0, "hax", 60, 70), (301, "7cr", 230, 270)] {
        let (index, base) = manufactured(spec(id, code, false));
        for stat in [17, 18] {
            for draft in [false, true] {
                let mut s = session(&base, index, draft);
                assert_bounds(&s, index, stat, 0, min, max);
                reject(&mut s, edit(index, stat, -1));
                apply(&mut s, edit(index, stat, max - min));
                reject(&mut s, edit(index, stat, 1));
                commit(&mut s, draft);
                let at_max = s.to_save_bytes().unwrap();
                selected_value_only(&base, &at_max, index, stat, max);
                apply(&mut s, UiIntent::Undo);
                assert_eq!(s.to_save_bytes().unwrap(), base);
                apply(&mut s, UiIntent::Redo);
                assert_eq!(s.to_save_bytes().unwrap(), at_max);
                let mut free_session = session(&base, index, draft);
                free(&mut free_session, index, stat, false);
                apply(&mut free_session, edit(index, stat, 511 - min));
                reject(&mut free_session, edit(index, stat, 1));
                commit(&mut free_session, draft);
                selected_value_only(
                    &base,
                    &free_session.to_save_bytes().unwrap(),
                    index,
                    stat,
                    511,
                );
                proof(
                    &format!("ed-free-{id}-{stat}-{draft}.d2s"),
                    &free_session.to_save_bytes().unwrap(),
                );
            }
        }
    }
}

#[invariant_test]
fn explicit_scalar_damage_and_aura_ranges_remain_independent() {
    for (id, code, channels) in [
        (
            118,
            "amu",
            vec![(54, 0, 1, 2), (55, 0, 3, 5), (56, 0, 50, 250)],
        ),
        (
            4,
            "wax",
            vec![(57, 0, 128, 128), (58, 0, 128, 128), (59, 0, 75, 75)],
        ),
        (
            31,
            "lsd",
            vec![(57, 0, 48, 48), (58, 0, 96, 96), (59, 0, 150, 150)],
        ),
        (301, "7cr", vec![(151, 119, 10, 13)]),
    ] {
        let (index, base) = manufactured(spec(id, code, false));
        for draft in [false, true] {
            let s = session(&base, index, draft);
            for &(stat, param, min, max) in &channels {
                assert_bounds(&s, index, stat, param, min, max);
            }
        }
    }
}

#[invariant_test]
fn direct_and_draft_conversion_ranges_match_independent_creation() {
    let mut plain = spec(301, "7cr", false);
    plain.kind = ManufactureKind::ManufactureNormal;
    let (index, base) = manufactured(plain);
    let (_, expected) = manufactured(spec(301, "7cr", false));
    for draft in [false, true] {
        let mut s = session(&base, index, draft);
        apply(
            &mut s,
            UiIntent::ConvertItemToUnique {
                item_index: index as i32,
                unique_id: 301,
                allow_any_base: false,
            },
        );
        for &(stat, min, max) in CASES[0].2 {
            assert_bounds(&s, index, stat, 0, min, max);
        }
        commit(&mut s, draft);
        assert_eq!(s.to_save_bytes().unwrap(), expected);
        apply(&mut s, UiIntent::Undo);
        assert_eq!(s.to_save_bytes().unwrap(), base);
        apply(&mut s, UiIntent::Redo);
        assert_eq!(s.to_save_bytes().unwrap(), expected);
    }
}
