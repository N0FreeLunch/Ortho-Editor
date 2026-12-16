use d2r_core::data::unique_construction::UNIQUE_CREATION_TEMPLATES;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{HuffmanTree, Item};
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy, manufacture_v3_item,
};
use d2r_core::projection::{EditorSession, ShopSpawnTarget, UiIntent};
use d2r_macros::{invariant_test, settled_contract_test};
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

fn reject(s: &mut EditorSession, intent: UiIntent) -> String {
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
    r.rejection.unwrap().raw_code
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

fn recipe_for_key(id: u32, key: i32) -> ManufactureItemSpec {
    let mut recipe = spec(id, true, false);
    recipe.roll = ManufactureRollPolicy::RollUnique {
        values: values(id, key),
    };
    recipe
}
fn source_for_key(id: u32, key: i32) -> (usize, Vec<u8>) {
    let mut s = EditorSession::from_bytes(CARRIER, "restore-key").unwrap();
    let index = read(CARRIER).len();
    create(&mut s, recipe_for_key(id, key));
    create(&mut s, normal("cap"));
    (index, s.to_save_bytes().unwrap())
}
fn restore(index: usize, id: u32, key: Option<i32>, bulk: bool) -> UiIntent {
    UiIntent::RestoreUniqueEffect {
        item_index: index as i32,
        stat_id: (!bulk).then_some(role(id).0 as i32),
        param: key,
    }
}
fn erase(s: &mut EditorSession, index: usize, id: u32) {
    apply(
        s,
        UiIntent::RemoveItemProperty {
            item_index: index as i32,
            stat_id: role(id).0 as i32,
        },
    );
}
fn has_effect(s: &EditorSession, index: usize, stat: u32) -> bool {
    let p = s.project();
    let c = p
        .active_item_draft
        .as_ref()
        .map(|d| &d.card)
        .unwrap_or(&p.items[index]);
    c.detailed_properties
        .iter()
        .any(|property| property.stat_id == stat as i32)
}
fn assert_panel(s: &EditorSession, index: usize, id: u32, key: i32, active: Option<i32>) {
    let p = s.project();
    let c = p
        .active_item_draft
        .as_ref()
        .map(|d| &d.card)
        .unwrap_or(&p.items[index]);
    let rows: Vec<_> = c
        .unique_effects
        .iter()
        .filter(|row| row.stat_id == role(id).0 as i32)
        .collect();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (
            rows[0].param,
            rows[0].min_value,
            rows[0].max_value,
            rows[0].active_value
        ),
        (key, 3, 3, active)
    );
}
fn same_factory_span(after: &[u8], index: usize, id: u32, key: i32) {
    let parsed = read(after);
    let actual = &parsed[index];
    let authored =
        manufacture_v3_item(&recipe_for_key(id, key), actual.header.id.unwrap()).unwrap();
    assert!(authored.bits.is_empty() && authored.segments.is_empty());
    assert_eq!(
        authored.to_bits_d2r_v3(&HuffmanTree::new()).unwrap(),
        bits(after, actual.range.start, actual.range.end)
    );
    selected(after, index, id, key, 3);
}

#[settled_contract_test]
fn effect_panels_use_actual_selected_keys_and_fixed_bonus_for_every_source_key() {
    for id in [358, 400] {
        let (_, low, high, _) = role(id);
        for key in low..=high {
            let (index, base) = source_for_key(id, key);
            for draft in [false, true] {
                let mut s = open(&base, index, draft);
                assert_panel(&s, index, id, key, Some(3));
                erase(&mut s, index, id);
                assert_panel(&s, index, id, low, None);
            }
        }
    }
}

#[invariant_test]
fn explicit_key_restores_recreate_full_factory_spans_and_history() {
    for id in [358, 400] {
        let (stat, low, high, _) = role(id);
        for key in [low, high, (low + high) / 2] {
            let (index, base) = source_for_key(id, key);
            for draft in [false, true] {
                let mut s = open(&base, index, draft);
                erase(&mut s, index, id);
                let damaged = s.to_save_bytes().unwrap();
                apply(&mut s, restore(index, id, Some(key), false));
                assert_panel(&s, index, id, key, Some(3));
                apply(&mut s, UiIntent::Undo);
                assert!(!has_effect(&s, index, stat));
                apply(&mut s, UiIntent::Redo);
                assert_panel(&s, index, id, key, Some(3));
                commit(&mut s, draft);
                let after = s.to_save_bytes().unwrap();
                assert_eq!(after, base);
                same_factory_span(&after, index, id, key);
                collateral(&base, &after, index);
                proof(&format!("targeted-{id}-{key}-{draft}.d2s"), &after);
                if !draft {
                    apply(&mut s, UiIntent::Undo);
                    assert_eq!(s.to_save_bytes().unwrap(), damaged);
                    apply(&mut s, UiIntent::Redo);
                    assert_eq!(s.to_save_bytes().unwrap(), after);
                }
            }
        }
    }
}

#[invariant_test]
fn default_restores_choose_minimum_key_and_preserve_all_other_bits() {
    for id in [358, 400] {
        let (stat, low, high, _) = role(id);
        for key in [low, high, (low + high) / 2] {
            let (index, base) = source_for_key(id, key);
            for draft in [false, true] {
                let mut s = open(&base, index, draft);
                erase(&mut s, index, id);
                let damaged = s.to_save_bytes().unwrap();
                apply(&mut s, restore(index, id, None, true));
                assert_panel(&s, index, id, low, Some(3));
                apply(&mut s, UiIntent::Undo);
                assert!(!has_effect(&s, index, stat));
                apply(&mut s, UiIntent::Redo);
                commit(&mut s, draft);
                let after = s.to_save_bytes().unwrap();
                same_factory_span(&after, index, id, low);
                collateral(&base, &after, index);
                mask_only(&base, &after, index, stat, true);
                proof(&format!("default-{id}-{key}-{draft}.d2s"), &after);
                apply(&mut s, UiIntent::Undo);
                assert_eq!(
                    &s.to_save_bytes().unwrap(),
                    if draft { &base } else { &damaged }
                );
                apply(&mut s, UiIntent::Redo);
                assert_eq!(s.to_save_bytes().unwrap(), after);
            }
        }
    }
}

#[invariant_test]
fn existing_foreign_and_invalid_keys_preserve_fixed_bonus_and_real_redo() {
    for id in [358, 400] {
        let (stat, low, high, _) = role(id);
        let (index, base) = source_for_key(id, low);
        for draft in [false, true] {
            let mut s = open(&base, index, draft);
            erase(&mut s, index, id);
            apply(&mut s, restore(index, id, Some(low), false));
            apply(&mut s, UiIntent::Undo);
            let p = s.project();
            assert!(
                p.active_item_draft
                    .as_ref()
                    .map_or(p.can_redo, |d| d.can_redo)
            );
            for bad in if id == 358 {
                vec![-1, 3, low - 1, high + 1]
            } else {
                vec![-1, high + 1]
            } {
                assert_eq!(
                    reject(&mut s, restore(index, id, Some(bad), false)),
                    "unknown_unique_effect"
                );
            }
            apply(&mut s, UiIntent::Redo);
            assert_panel(&s, index, id, low, Some(3));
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
            assert_eq!(
                reject(&mut s, restore(index, id, Some(high), false)),
                "unique_restore_selected_key_conflict"
            );
            apply(&mut s, UiIntent::Redo);
            assert_panel(&s, index, id, low, Some(4));
            apply(&mut s, restore(index, id, Some(low), false));
            apply(&mut s, restore(index, id, None, true));
            assert_panel(&s, index, id, low, Some(4));
            commit(&mut s, draft);
            let after = s.to_save_bytes().unwrap();
            selected(&after, index, id, low, 4);
            mask_only(&base, &after, index, stat, false);
            collateral(&base, &after, index);
            proof(&format!("existing-{id}-{draft}.d2s"), &after);
        }
    }
    for draft in [false, true] {
        let id = 358;
        let (index, base) = source_for_key(id, 36);
        let mut s = open(&base, index, draft);
        apply(
            &mut s,
            UiIntent::SetItemPropertyParam {
                item_index: index as i32,
                stat_id: 107,
                param: 3,
            },
        );
        assert_panel(&s, index, id, 36, None);
        apply(&mut s, restore(index, id, Some(36), false));
        assert_panel(&s, index, id, 36, Some(3));
        apply(&mut s, restore(index, id, None, true));
        commit(&mut s, draft);
        let after = s.to_save_bytes().unwrap();
        let items = read(&after);
        let keys: Vec<_> = items[index]
            .stats
            .properties
            .iter()
            .filter(|p| p.stat_id == 107)
            .map(|p| (p.param, p.value))
            .collect();
        assert_eq!(keys, vec![(3, 3), (36, 3)]);
        collateral(&base, &after, index);
        assert_eq!(
            items[index].to_bits_d2r_v3(&HuffmanTree::new()).unwrap(),
            bits(&after, items[index].range.start, items[index].range.end)
        );
        proof(&format!("foreign-{draft}.d2s"), &after);
    }
}

fn packed_source(id: u32, maximum: bool) -> (usize, Vec<u8>) {
    let mut s = EditorSession::from_bytes(CARRIER, "packed-restore").unwrap();
    let index = read(CARRIER).len();
    create(&mut s, spec(id, true, maximum));
    create(&mut s, normal("cap"));
    (index, s.to_save_bytes().unwrap())
}

fn packed_properties(bytes: &[u8], index: usize) -> Vec<d2r_core::domain::stats::ItemProperty> {
    read(bytes)[index]
        .stats
        .properties
        .iter()
        .filter(|property| {
            property.stat_id == 204
                || d2r_core::data::affix_creation_policy::FIXED_TRIGGER_CHANNELS
                    .iter()
                    .any(|(_, stat)| *stat == property.stat_id)
        })
        .cloned()
        .collect()
}

fn packed_restore_case(id: u32, maximum: bool, expected_channels: usize) {
    let (index, base) = packed_source(id, maximum);
    let original = read(&base);
    let properties = packed_properties(&base, index);
    assert_eq!(properties.len(), expected_channels);
    for property in properties {
        for draft in [false, true] {
            let mut s = open(&base, index, draft);
            let before = s.project();
            let card = before
                .active_item_draft
                .as_ref()
                .map(|d| &d.card)
                .unwrap_or(&before.items[index]);
            let row = card
                .unique_effects
                .iter()
                .find(|row| {
                    row.stat_id == property.stat_id as i32 && row.param == property.param as i32
                })
                .unwrap();
            assert_eq!(
                (row.min_value, row.max_value, row.active_value),
                (property.value, property.value, Some(property.value))
            );
            apply(
                &mut s,
                UiIntent::EditItemProperty {
                    item_index: index as i32,
                    stat_id: property.stat_id as i32,
                    param: property.param as i32,
                    edit: d2r_core::projection::ItemPropertyEdit::RemoveProperty,
                },
            );
            let damaged = s.to_save_bytes().unwrap();
            let request = || UiIntent::RestoreUniqueEffect {
                item_index: index as i32,
                stat_id: Some(property.stat_id as i32),
                param: Some(property.param as i32),
            };
            apply(&mut s, request());
            apply(&mut s, UiIntent::Undo);
            if !draft {
                assert_eq!(s.to_save_bytes().unwrap(), damaged);
            }
            let p = s.project();
            assert!(
                p.active_item_draft
                    .as_ref()
                    .map_or(p.can_redo, |d| d.can_redo)
            );
            let (raw_skill, _) =
                d2r_core::domain::stats::semantics::decode_skill_param(property.param);
            assert_eq!(
                reject(
                    &mut s,
                    UiIntent::RestoreUniqueEffect {
                        item_index: index as i32,
                        stat_id: Some(property.stat_id as i32),
                        param: Some(raw_skill as i32)
                    }
                ),
                "unknown_unique_effect"
            );
            apply(&mut s, UiIntent::Redo);
            if !draft {
                assert_eq!(s.to_save_bytes().unwrap(), base);
            }
            apply(
                &mut s,
                UiIntent::RestoreUniqueEffect {
                    item_index: index as i32,
                    stat_id: None,
                    param: None,
                },
            );
            commit(&mut s, draft);
            let after = s.to_save_bytes().unwrap();
            assert_eq!(after, base);
            collateral(&base, &after, index);
            let authored =
                manufacture_v3_item(&spec(id, true, maximum), original[index].header.id.unwrap())
                    .unwrap();
            assert!(authored.bits.is_empty() && authored.segments.is_empty());
            assert_eq!(
                authored.to_bits_d2r_v3(&HuffmanTree::new()).unwrap(),
                bits(
                    &after,
                    original[index].range.start,
                    original[index].range.end
                )
            );
            proof(
                &format!(
                    "packed-{id}-{maximum}-{}-{}-{draft}.d2s",
                    property.stat_id, property.param
                ),
                &after,
            );
        }
    }
}

#[invariant_test]
fn fixed_packed_trigger_and_charge_restores_keep_multiple_full_keys_and_real_redo() {
    for (id, channels) in [(315, 1), (349, 2), (319, 4), (400, 2)] {
        packed_restore_case(id, false, channels);
    }
}

#[invariant_test]
fn variable_trigger_level_keys_restore_at_both_endpoints_without_duplicate_effects() {
    for maximum in [false, true] {
        packed_restore_case(136, maximum, 3);
    }
}

#[invariant_test]
fn ordinary_factory_channels_and_paired_dependencies_restore_without_legacy_aliases() {
    for (id, stats) in [
        (136, vec![17, 18, 21, 22, 73]),
        (315, vec![17, 18]),
        (400, vec![0, 39]),
    ] {
        let (index, base) = packed_source(id, false);
        for stat in stats {
            for draft in [false, true] {
                let mut s = open(&base, index, draft);
                apply(
                    &mut s,
                    UiIntent::RemoveItemProperty {
                        item_index: index as i32,
                        stat_id: stat,
                    },
                );
                let damaged = s.to_save_bytes().unwrap();
                apply(
                    &mut s,
                    UiIntent::RestoreUniqueEffect {
                        item_index: index as i32,
                        stat_id: Some(stat),
                        param: Some(0),
                    },
                );
                apply(&mut s, UiIntent::Undo);
                if !draft {
                    assert_eq!(s.to_save_bytes().unwrap(), damaged);
                }
                let p = s.project();
                assert!(
                    p.active_item_draft
                        .as_ref()
                        .map_or(p.can_redo, |d| d.can_redo)
                );
                if id == 136 || id == 315 {
                    for alias in [111, 75] {
                        assert_eq!(
                            reject(
                                &mut s,
                                UiIntent::RestoreUniqueEffect {
                                    item_index: index as i32,
                                    stat_id: Some(alias),
                                    param: Some(0)
                                }
                            ),
                            "unknown_unique_effect"
                        );
                    }
                }
                apply(&mut s, UiIntent::Redo);
                apply(
                    &mut s,
                    UiIntent::RestoreUniqueEffect {
                        item_index: index as i32,
                        stat_id: None,
                        param: None,
                    },
                );
                commit(&mut s, draft);
                let after = s.to_save_bytes().unwrap();
                assert_eq!(after, base, "Unique{id} stat{stat} draft{draft}");
                collateral(&base, &after, index);
                let item = &read(&after)[index];
                let authored =
                    manufacture_v3_item(&spec(id, true, false), item.header.id.unwrap()).unwrap();
                assert!(authored.bits.is_empty() && authored.segments.is_empty());
                assert_eq!(
                    authored.to_bits_d2r_v3(&HuffmanTree::new()).unwrap(),
                    bits(&after, item.range.start, item.range.end)
                );
                proof(&format!("ordinary-{id}-{stat}-{draft}.d2s"), &after);
            }
        }
    }
}

#[invariant_test]
fn actual_socket_children_survive_property_restore_and_structural_requests_are_atomic() {
    for (id, count) in [(175, 3), (157, 2)] {
        let (index, empty) = packed_source(id, false);
        let mut prep = EditorSession::from_bytes(&empty, "filled-source").unwrap();
        for rune in &["r08", "r09", "r10"][..count] {
            apply(
                &mut prep,
                UiIntent::InsertSocketedRune {
                    item_index: index as i32,
                    rune_code: (*rune).into(),
                },
            );
        }
        let filled = prep.to_save_bytes().unwrap();
        let items = read(&filled);
        assert_eq!(items[index].socketed_items.len(), count);
        assert_eq!(items[index].num_socketed_items, count as u8);
        let property = items[index]
            .stats
            .properties
            .iter()
            .find(|property| {
                property.stat_id != 511
                    && property.stat_id != 152
                    && !d2r_core::data::generated::layout_policy::D2R_V3_PAIRED_STAT_IDS
                        .iter()
                        .any(|(head, children)| {
                            *head == property.stat_id || children.contains(&property.stat_id)
                        })
            })
            .unwrap()
            .clone();
        for draft in [false, true] {
            let mut s = open(&filled, index, draft);
            apply(
                &mut s,
                if d2r_core::data::stat_costs::STAT_COSTS
                    .iter()
                    .find(|cost| cost.id == property.stat_id)
                    .unwrap()
                    .save_param_bits
                    == 0
                {
                    UiIntent::RemoveItemProperty {
                        item_index: index as i32,
                        stat_id: property.stat_id as i32,
                    }
                } else {
                    UiIntent::EditItemProperty {
                        item_index: index as i32,
                        stat_id: property.stat_id as i32,
                        param: property.param as i32,
                        edit: d2r_core::projection::ItemPropertyEdit::RemoveProperty,
                    }
                },
            );
            let request = || UiIntent::RestoreUniqueEffect {
                item_index: index as i32,
                stat_id: Some(property.stat_id as i32),
                param: Some(property.param as i32),
            };
            apply(&mut s, request());
            apply(&mut s, UiIntent::Undo);
            assert_eq!(
                reject(
                    &mut s,
                    UiIntent::RestoreUniqueEffect {
                        item_index: index as i32,
                        stat_id: Some(194),
                        param: Some(0)
                    }
                ),
                "unique_restore_structural_effect"
            );
            apply(&mut s, UiIntent::Redo);
            apply(
                &mut s,
                UiIntent::RestoreUniqueEffect {
                    item_index: index as i32,
                    stat_id: None,
                    param: None,
                },
            );
            commit(&mut s, draft);
            let after = s.to_save_bytes().unwrap();
            assert_eq!(after, filled);
            collateral(&filled, &after, index);
            let actual = read(&after);
            assert_eq!(actual[index].sockets, Some(count as u8));
            assert_eq!(actual[index].socketed_items.len(), count);
            assert_eq!(actual[index].num_socketed_items, count as u8);
            let parent_end = actual[index].socketed_items[0].range.start;
            let tree_end = actual[index]
                .socketed_items
                .iter()
                .fold(actual[index].range.end, |end, child| {
                    end.max(child.range.end)
                });
            // Socket-host serialization includes the parent and its children.
            let emitted = actual[index].to_bits_d2r_v3(&HuffmanTree::new()).unwrap();
            let parent_length = (parent_end - actual[index].range.start) as usize;
            assert!(tree_end > parent_end);
            assert_eq!(emitted, bits(&after, actual[index].range.start, tree_end));
            assert_eq!(
                emitted[..parent_length],
                bits(&after, actual[index].range.start, parent_end)
            );
            for child in &actual[index].socketed_items {
                assert_eq!(
                    child.to_bits_d2r_v3(&HuffmanTree::new()).unwrap(),
                    bits(&after, child.range.start, child.range.end)
                );
            }
            proof(&format!("socket-{id}-{draft}.d2s"), &after);
        }
    }
}

#[invariant_test]
fn every_enabled_unique_factory_endpoint_has_exact_effect_keys_and_idempotent_bulk_restore() {
    use d2r_core::projection::manufacture::{build_item_unique_effects, restore_unique_effect};
    let mut rows = Vec::new();
    for template in UNIQUE_CREATION_TEMPLATES
        .iter()
        .filter(|template| template.spawnable)
    {
        for maximum in [false, true] {
            let mut item =
                manufacture_v3_item(&spec(template.id, true, maximum), 0x10203040).unwrap();
            let wire = item.to_bits_d2r_v3(&HuffmanTree::new()).unwrap();
            let original = item.properties.clone();
            let panel = build_item_unique_effects(&item);
            let expected: std::collections::BTreeSet<_> = item
                .properties
                .iter()
                .filter(|property| property.stat_id != 511)
                .map(|property| (property.stat_id, property.param))
                .collect();
            let actual: std::collections::BTreeSet<_> = panel
                .iter()
                .map(|row| (row.stat_id as u32, row.param as u32))
                .collect();
            assert_eq!(expected, actual, "Unique{} maximum{}", template.id, maximum);
            assert_eq!(actual.len(), panel.len());
            for row in &panel {
                let value = item
                    .properties
                    .iter()
                    .find(|property| {
                        (property.stat_id as i32, property.param as i32) == (row.stat_id, row.param)
                    })
                    .unwrap()
                    .value;
                assert_eq!(row.active_value, Some(value));
                assert!((row.min_value..=row.max_value).contains(&value));
            }
            restore_unique_effect(&mut item, None, None, 0).unwrap();
            assert_eq!(item.properties, original);
            assert_eq!(item.to_bits_d2r_v3(&HuffmanTree::new()).unwrap(), wire);
            rows.push(serde_json::json!({"id":template.id,"maximum":maximum,"effect_keys":actual,"wire_bits":wire.len(),"status":"exact_noop"}));
        }
    }
    assert_eq!(rows.len(), 786);
    if let Some(path) = std::env::var_os("UNIQUE_CATALOG_RESULT") {
        std::fs::write(path,serde_json::to_vec_pretty(&serde_json::json!({"definitions":393,"cells":786,"rows":rows,"limit":"Canonical factory effect catalog andwhole-item bits;not save-container/native/game proof"})).unwrap()).unwrap();
    }
}
