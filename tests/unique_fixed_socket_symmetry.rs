use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{HuffmanTree, Item};
use d2r_core::item::ItemEditorExt;
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy, manufacture_v3_item,
};
use d2r_core::projection::{EditorSession, ShopSpawnTarget, UiIntent};
use d2r_macros::invariant_test;
use std::io::Write;

const CARRIER: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/savegames/retail/amazon_initial.d2s"
));
fn read(bytes: &[u8]) -> Vec<Item> {
    let stream = PlayerItemStream::read(bytes, &HuffmanTree::new()).unwrap();
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    assert!(stream.diagnostics.is_empty());
    stream.items
}
fn apply(session: &mut EditorSession, intent: UiIntent) {
    let result = session.apply_intent(intent);
    assert!(result.ok, "{:?}", result.rejection);
}
fn manufactured(recipe: ManufactureItemSpec) -> (usize, Vec<u8>) {
    let index = read(CARRIER).len();
    let mut session = EditorSession::from_bytes(CARRIER, "oskill-carrier.d2s").unwrap();
    apply(
        &mut session,
        UiIntent::ManufactureItem {
            spec: recipe,
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    );
    (index, session.to_save_bytes().unwrap())
}
fn bits(bytes: &[u8], start: u64, end: u64) -> Vec<bool> {
    (start..end)
        .map(|bit| bytes[bit as usize / 8] & (1 << (bit % 8)) != 0)
        .collect()
}
fn collateral(bytes: &[u8]) {
    let before = read(CARRIER);
    let after = read(bytes);
    assert_eq!(after.len(), before.len() + 1);
    for (old, new) in before.iter().zip(&after) {
        assert_eq!(
            bits(CARRIER, old.range.start, old.range.end),
            bits(bytes, new.range.start, new.range.end)
        );
    }
    for bit in 0..before[0].range.start - 16 {
        if !(64..128).contains(&bit) {
            assert_eq!(bits(CARRIER, bit, bit + 1), bits(bytes, bit, bit + 1));
        }
    }
    assert_eq!(
        bits(
            CARRIER,
            before.last().unwrap().range.end,
            CARRIER.len() as u64 * 8
        ),
        bits(
            bytes,
            after.last().unwrap().range.end,
            bytes.len() as u64 * 8
        )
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
fn reject(session: &mut EditorSession, intent: UiIntent) -> String {
    let bytes = session.to_save_bytes().unwrap();
    let before = session.project();
    let result = session.apply_intent(intent);
    assert!(!result.ok);
    let after = session.project();
    assert_eq!(format!("{:?}", before.items), format!("{:?}", after.items));
    assert_eq!(
        (before.dirty, before.can_undo, before.can_redo),
        (after.dirty, after.can_undo, after.can_redo)
    );
    assert_eq!(
        format!("{:?}", before.active_item_draft),
        format!("{:?}", after.active_item_draft)
    );
    assert_eq!(session.to_save_bytes().unwrap(), bytes);
    result.rejection.unwrap().raw_code
}

fn profile(i: &Item) -> Vec<(u32, u32, i32, i32)> {
    i.properties
        .iter()
        .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
        .collect()
}
fn capacity_range(i: &Item) -> std::ops::Range<u64> {
    let start = i.properties.first().unwrap().range.start;
    start - 4..start
}
fn wire(bytes: &[u8], index: usize, capacity: u8) {
    let items = read(bytes);
    let i = &items[index];
    assert_eq!(i.sockets, Some(capacity));
    assert!(i.header.is_socketed && i.is_socketed);
    let range = capacity_range(i);
    assert_eq!(range.end - range.start, 4);
    assert_eq!(
        bits(bytes, range.start, range.end),
        (0..4).map(|b| capacity & (1 << b) != 0).collect::<Vec<_>>()
    );
    assert!(
        i.properties
            .iter()
            .chain(i.set_attributes.iter().flatten())
            .all(|p| p.stat_id != 194)
    );
}
fn tree_end(i: &Item) -> u64 {
    i.socketed_items
        .iter()
        .fold(i.range.end, |end, child| end.max(tree_end(child)))
}
fn peers(before: &[u8], after: &[u8], index: usize) {
    let a = read(before);
    let b = read(after);
    assert_eq!(a.len(), b.len());
    for (n, (old, new)) in a.iter().zip(&b).enumerate() {
        if n != index {
            assert_eq!(
                bits(before, old.range.start, tree_end(old)),
                bits(after, new.range.start, tree_end(new))
            );
        }
    }
    for bit in 0..a[index].range.start {
        if !(64..128).contains(&bit) {
            assert_eq!(bits(before, bit, bit + 1), bits(after, bit, bit + 1));
        }
    }
    assert_eq!(
        bits(before, tree_end(a.last().unwrap()), before.len() as u64 * 8),
        bits(after, tree_end(b.last().unwrap()), after.len() as u64 * 8)
    );
}

const PROFILES: &[(i32, &str, u8)] = &[
    (157, "9fc", 2),
    (175, "9st", 3),
    (192, "8s8", 2),
    (213, "xng", 2),
    (221, "xul", 3),
    (225, "xml", 2),
];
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
fn open(base: &[u8], index: usize, draft: bool) -> EditorSession {
    let mut s = EditorSession::from_bytes(base, "unique-sockets").unwrap();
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
fn convert(index: usize, id: i32) -> UiIntent {
    UiIntent::ConvertItemToUnique {
        item_index: index as i32,
        unique_id: id,
        allow_any_base: false,
    }
}
fn used_range(item: &Item) -> std::ops::Range<u64> {
    use d2r_core::data::generated::layout_policy::{
        D2rV3ExtendedPayloadWidths as W, D2rV3ItemHeaderLayout as H,
    };
    let start = item.range.start
        + u64::from(
            H::FLAGS
                + H::VERSION_EXTENSION
                + H::VERSION_LOW
                + H::MODE
                + 3 * H::POSITION
                + H::STORED_IN,
        )
        + HuffmanTree::new()
            .encode(&format!("{} ", item.code.trim()))
            .unwrap()
            .len() as u64;
    start..start + u64::from(W::FILLED_SOCKETS)
}
fn parent_only_used_count(before: &[u8], after: &[u8], index: usize, used: u8) {
    let a = read(before);
    let b = read(after);
    let old = &a[index];
    let new = &b[index];
    // Counted V3 Item.range includes children; the first child starts after the parent.
    let parent_end = |item: &Item| {
        item.socketed_items
            .first()
            .map_or(item.range.end, |child| child.range.start)
    };
    let old_end = parent_end(old);
    let new_end = parent_end(new);
    assert_eq!(old.range.start, new.range.start);
    assert_eq!(old_end - old.range.start, new_end - new.range.start);
    let mask = used_range(old);
    assert_eq!(mask.end - mask.start, 3);
    assert_eq!(
        bits(after, mask.start, mask.end),
        (0..3).map(|bit| used & (1 << bit) != 0).collect::<Vec<_>>()
    );
    for offset in 0..old_end - old.range.start {
        if !mask.contains(&(old.range.start + offset)) {
            assert_eq!(
                bits(
                    before,
                    old.range.start + offset,
                    old.range.start + offset + 1
                ),
                bits(
                    after,
                    new.range.start + offset,
                    new.range.start + offset + 1
                )
            );
        }
    }
    assert_eq!(profile(old), profile(new));
    let p = old.properties.first().unwrap().range.start;
    assert_eq!(
        bits(before, p, old_end),
        bits(after, new.properties.first().unwrap().range.start, new_end)
    );
    peers(before, after, index);
}

#[invariant_test]
fn independent_factories_support_all_six_parameter_sources_with_bounded_physical_capacity() {
    for &(id, code, capacity) in PROFILES {
        for maximum in [false, true] {
            for explicit in [false, true] {
                let recipe = spec(id, if explicit { code } else { "" }, maximum);
                let model = manufacture_v3_item(&recipe, 0xA1430001)
                    .unwrap_or_else(|e| panic!("source {id}: {}", e.raw_code));
                assert!(model.bits.is_empty() && model.segments.is_empty());
                assert_eq!(model.code.trim(), code);
                assert_eq!(model.unique_id, Some(id as u16));
                assert_eq!(model.sockets, Some(capacity));
                assert_eq!(model.num_socketed_items, 0);
                assert!(model.socketed_items.is_empty());
                let (index, bytes) = manufactured(recipe);
                wire(&bytes, index, capacity);
                let parsed = read(&bytes);
                assert_eq!(profile(&parsed[index]), profile(&model));
                assert_eq!(parsed[index].unique_id, model.unique_id);
                assert_eq!(
                    parsed[index]
                        .body
                        .d2r_v3_auxiliary
                        .as_ref()
                        .unwrap()
                        .filled_sockets,
                    0
                );
                collateral(&bytes);
                proof(
                    &format!("unique-socket-factory-{id}-{maximum}-{explicit}.d2s"),
                    &bytes,
                );
            }
        }
    }
}

#[invariant_test]
fn empty_direct_draft_conversions_reapply_match_factories_and_restore_history() {
    for &(id, code, capacity) in PROFILES {
        let mut plain = spec(id, code, false);
        plain.kind = ManufactureKind::ManufactureNormal;
        let (index, base) = manufactured(plain);
        let (_, expected) = manufactured(spec(id, code, false));
        for draft in [false, true] {
            let mut s = open(&base, index, draft);
            apply(&mut s, convert(index, id));
            if draft {
                assert_eq!(s.to_save_bytes().unwrap(), base);
            }
            commit(&mut s, draft);
            assert_eq!(s.to_save_bytes().unwrap(), expected);
            wire(&expected, index, capacity);
            apply(&mut s, UiIntent::Undo);
            assert_eq!(s.to_save_bytes().unwrap(), base);
            apply(&mut s, UiIntent::Redo);
            assert_eq!(s.to_save_bytes().unwrap(), expected);
            apply(&mut s, convert(index, id));
            assert_eq!(s.to_save_bytes().unwrap(), expected);
            let mut reopened = EditorSession::from_bytes(&expected, "unique-delete").unwrap();
            apply(
                &mut reopened,
                UiIntent::DeleteItem {
                    item_index: index as i32,
                },
            );
            assert_eq!(reopened.to_save_bytes().unwrap(), CARRIER);
            apply(&mut reopened, UiIntent::Undo);
            assert_eq!(reopened.to_save_bytes().unwrap(), expected);
            apply(&mut reopened, UiIntent::Redo);
            assert_eq!(reopened.to_save_bytes().unwrap(), CARRIER);
        }
    }
}

#[invariant_test]
fn actual_two_and_three_rune_trees_preserve_parent_bits_peers_reapply_and_clear_history() {
    for (id, code, count) in [(175, "9st", 3), (157, "9fc", 2)] {
        let (index, base) = manufactured(spec(id, code, false));
        for draft in [false, true] {
            let mut s = open(&base, index, draft);
            let insert = |rune: &str| UiIntent::InsertSocketedRune {
                item_index: index as i32,
                rune_code: rune.into(),
            };
            let runes = &["r08", "r09", "r10"][..count];
            for rune in runes {
                apply(&mut s, insert(rune));
            }
            assert_eq!(reject(&mut s, insert("r11")), "no_empty_socket");
            apply(&mut s, UiIntent::Undo);
            let view = s.project();
            assert!(if draft {
                view.active_item_draft.unwrap().can_redo
            } else {
                view.can_redo
            });
            assert_eq!(reject(&mut s, insert("rin")), "invalid_socket_rune");
            apply(&mut s, UiIntent::Redo);
            if draft {
                assert_eq!(s.to_save_bytes().unwrap(), base);
            }
            commit(&mut s, draft);
            let filled = s.to_save_bytes().unwrap();
            wire(&filled, index, count as u8);
            parent_only_used_count(&base, &filled, index, count as u8);
            let items = read(&filled);
            let host = &items[index];
            assert_eq!(
                (
                    host.num_socketed_items,
                    host.body.d2r_v3_auxiliary.as_ref().unwrap().filled_sockets
                ),
                (count as u8, count as u8)
            );
            assert!(!host.header.is_runeword);
            assert_eq!(
                host.socketed_items
                    .iter()
                    .map(|i| i.code.trim())
                    .collect::<Vec<_>>(),
                runes
            );
            for child in &host.socketed_items {
                assert_eq!(child.header.mode, 6);
                assert!(child.header.is_compact);
                assert!(child.header.id.is_none() && child.socketed_items.is_empty());
                assert!(child.range.end > child.range.start);
            }
            for pair in host.socketed_items.windows(2) {
                assert!(pair[0].range.end <= pair[1].range.start);
            }
            let mut reapplied = open(&filled, index, draft);
            apply(&mut reapplied, convert(index, id));
            commit(&mut reapplied, draft);
            assert_eq!(reapplied.to_save_bytes().unwrap(), filled);
            let mut clear = open(&filled, index, draft);
            apply(
                &mut clear,
                UiIntent::ClearSocketedItems {
                    item_index: index as i32,
                },
            );
            if draft {
                assert_eq!(clear.to_save_bytes().unwrap(), filled);
            }
            commit(&mut clear, draft);
            assert_eq!(clear.to_save_bytes().unwrap(), base);
            apply(&mut clear, UiIntent::Undo);
            assert_eq!(clear.to_save_bytes().unwrap(), filled);
            apply(&mut clear, UiIntent::Redo);
            assert_eq!(clear.to_save_bytes().unwrap(), base);
            let mut cancel = open(&base, index, true);
            apply(&mut cancel, insert("r08"));
            apply(&mut cancel, UiIntent::DiscardItemForgeDraft);
            assert_eq!(cancel.to_save_bytes().unwrap(), base);
            proof(&format!("unique-socket-tree-{id}-{draft}.d2s"), &filled);
        }
    }
}

#[invariant_test]
fn capacity_edits_obey_independent_four_bit_mask_and_level_caps_with_exact_inverse() {
    let (index, base) = manufactured(spec(175, "9st", false));
    for draft in [false, true] {
        let mut s = open(&base, index, draft);
        apply(
            &mut s,
            UiIntent::SetItemSockets {
                item_index: index as i32,
                sockets: 2,
            },
        );
        if draft {
            assert_eq!(s.to_save_bytes().unwrap(), base);
        }
        commit(&mut s, draft);
        let changed = s.to_save_bytes().unwrap();
        wire(&changed, index, 2);
        let items = read(&base);
        let range = capacity_range(&items[index]);
        for bit in 0..base.len() as u64 * 8 {
            if !(64..128).contains(&bit) && !range.contains(&bit) {
                assert_eq!(bits(&base, bit, bit + 1), bits(&changed, bit, bit + 1));
            }
        }
        assert_eq!(profile(&items[index]), profile(&read(&changed)[index]));
        apply(&mut s, UiIntent::Undo);
        assert_eq!(s.to_save_bytes().unwrap(), base);
        assert_eq!(
            reject(
                &mut s,
                UiIntent::SetItemSockets {
                    item_index: index as i32,
                    sockets: 7
                }
            ),
            "sockets_out_of_range"
        );
        apply(&mut s, UiIntent::Redo);
        assert_eq!(s.to_save_bytes().unwrap(), changed);
        apply(
            &mut s,
            UiIntent::SetItemSockets {
                item_index: index as i32,
                sockets: 3,
            },
        );
        assert_eq!(s.to_save_bytes().unwrap(), base);
        proof(&format!("unique-socket-capacity-{draft}.d2s"), &changed);
    }
    for (level, limit) in [(25, 3), (26, 4), (40, 4), (41, 6)] {
        let mut recipe = spec(175, "9st", false);
        recipe.item_level = Some(level);
        let (index, base) = manufactured(recipe);
        wire(&base, index, 3);
        let mut s = EditorSession::from_bytes(&base, "level-bound").unwrap();
        apply(
            &mut s,
            UiIntent::SetItemSockets {
                item_index: index as i32,
                sockets: limit,
            },
        );
        wire(&s.to_save_bytes().unwrap(), index, limit as u8);
        assert_eq!(
            reject(
                &mut s,
                UiIntent::SetItemSockets {
                    item_index: index as i32,
                    sockets: limit + 1
                }
            ),
            "sockets_out_of_range"
        );
        apply(
            &mut s,
            UiIntent::SetItemSockets {
                item_index: index as i32,
                sockets: 3,
            },
        );
        assert_eq!(s.to_save_bytes().unwrap(), base);
    }
    for (id, code, maximum, capacity) in [
        (371, "7sc", false, 1),
        (371, "7sc", true, 2),
        (157, "9fc", false, 2),
    ] {
        let (index, bytes) = manufactured(spec(id, code, maximum));
        wire(&bytes, index, capacity);
        collateral(&bytes);
        proof(&format!("unique-socket-bounded-{id}-{maximum}.d2s"), &bytes);
    }
}

#[invariant_test]
fn mixed_slot_roll_keeps_scalar_and_paired_effects_and_equal_explicit_socket_recipe() {
    let mut recipe = spec(175, "9st", false);
    recipe.roll = ManufactureRollPolicy::RollUnique {
        values: vec![(1, 3), (2, 20), (3, 45), (4, 10), (5, 180)],
    };
    let independent = manufacture_v3_item(&recipe, 0xA1430001).unwrap();
    assert_eq!(
        independent
            .properties
            .iter()
            .map(|p| (p.stat_id, p.param, p.value))
            .collect::<Vec<_>>(),
        vec![
            (17, 0, 180),
            (18, 0, 180),
            (21, 0, 20),
            (22, 0, 40),
            (136, 0, 45),
            (252, 0, 10),
            (511, 0, 0)
        ]
    );
    let (index, bytes) = manufactured(recipe.clone());
    wire(&bytes, index, 3);
    assert_eq!(profile(&read(&bytes)[index]), profile(&independent));
    recipe.sockets = Some(3);
    assert_eq!(manufactured(recipe).1, bytes);
    proof("unique-socket-mixed.d2s", &bytes);
}

#[invariant_test]
fn invalid_recipes_and_incoherent_hosts_preserve_exports_drafts_and_real_redo() {
    use d2r_core::domain::item::ItemBuilder;
    use d2r_core::domain::item::builder::AffixRoll;
    let (index, base) = manufactured(spec(175, "9st", false));
    for draft in [false, true] {
        let mut s = open(&base, index, draft);
        apply(
            &mut s,
            UiIntent::SetItemSockets {
                item_index: index as i32,
                sockets: 2,
            },
        );
        apply(&mut s, UiIntent::Undo);
        let before = s.project();
        assert!(if draft {
            before.active_item_draft.unwrap().can_redo
        } else {
            before.can_redo
        });
        for case in 0..5 {
            let mut recipe = spec(175, "9st", false);
            recipe.roll = match case {
                0 => ManufactureRollPolicy::RollUnique {
                    values: vec![(1, 4), (2, 20), (3, 45), (4, 10), (5, 180)],
                },
                1 => ManufactureRollPolicy::RollUnique {
                    values: vec![(2, 20), (3, 45), (4, 10), (5, 180)],
                },
                2 => ManufactureRollPolicy::RollUnique {
                    values: vec![(1, 3), (1, 3), (2, 20), (3, 45), (4, 10), (5, 180)],
                },
                _ => ManufactureRollPolicy::RollMinimum,
            };
            if case == 3 {
                recipe.code = "9fc".into();
            }
            if case == 4 {
                recipe.sockets = Some(2);
            }
            let mut root = EditorSession::from_bytes(&base, "recipe-rejection").unwrap();
            apply(
                &mut root,
                UiIntent::SetItemSockets {
                    item_index: index as i32,
                    sockets: 2,
                },
            );
            apply(&mut root, UiIntent::Undo);
            let expected = match case {
                0 => "roll_out_of_range",
                1 => "invalid_roll_slots",
                2 => "invalid_roll_slots",
                3 => "template_base_mismatch",
                _ => "sockets_conflict",
            };
            assert_eq!(
                reject(
                    &mut root,
                    UiIntent::ManufactureItem {
                        spec: recipe,
                        target_container: ShopSpawnTarget::SpawnInventory
                    }
                ),
                expected
            );
            assert!(root.project().can_redo);
            apply(&mut root, UiIntent::Redo);
            wire(&root.to_save_bytes().unwrap(), index, 2);
        }
        assert!(!reject(&mut s, convert(index, 157)).is_empty());
        apply(&mut s, UiIntent::Redo);
        commit(&mut s, draft);
        wire(&s.to_save_bytes().unwrap(), index, 2);
    }
    let plain = |code: &str, level: Option<i32>| {
        let mut recipe = spec(175, code, false);
        recipe.kind = ManufactureKind::ManufactureNormal;
        recipe.item_level = level;
        manufacture_v3_item(&recipe, 0xA1430001).unwrap()
    };
    for case in 0..5 {
        let mut host = plain("9st", Some(99));
        match case {
            0 => {
                host.header.level = None;
                host.level = None;
            }
            1 => {
                host.edit().set_sockets(2);
            }
            2 => host.header.is_socketed = true,
            3 => host.num_socketed_items = 1,
            4 => host.body.d2r_v3_auxiliary.as_mut().unwrap().filled_sockets = 1,
            _ => unreachable!(),
        }
        assert_eq!(
            ItemBuilder::with_item(host)
                .generated_unique_template(175, &AffixRoll::Minimum)
                .unwrap_err()
                .code,
            "unique_socket_capacity",
            "case{case}"
        );
    }
    let zero = plain("lbt", Some(99));
    assert_eq!(
        ItemBuilder::with_item(zero)
            .generated_unique_template_with_base_policy(225, &AffixRoll::Minimum, true)
            .unwrap_err()
            .code,
        "unique_socket_capacity"
    );
}
