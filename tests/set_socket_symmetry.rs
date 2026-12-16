use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{HuffmanTree, Item};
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

const PROFILES: &[(i32, &str, u8, u8)] = &[
    (66, "dr8", 2, 2),
    (64, "ucl", 1, 3),
    (68, "9mt", 2, 3),
    (70, "ba5", 2, 2),
    (75, "7m7", 2, 2),
    (81, "urn", 2, 2),
    (82, "xar", 3, 3),
    (83, "7ws", 3, 4),
    (84, "paf", 3, 3),
];
fn spec(id: i32, code: &str, max: bool) -> ManufactureItemSpec {
    ManufactureItemSpec {
        code: code.into(),
        kind: ManufactureKind::ManufactureSet { set_item_id: id },
        roll: if max {
            ManufactureRollPolicy::RollMaximum
        } else {
            ManufactureRollPolicy::RollMinimum
        },
        item_level: Some(85),
        quantity: None,
        ethereal: false,
        sockets: None,
        staffmods: vec![],
        automagic_row_id: None,
        graphics: None,
    }
}
fn profile(i: &Item) -> Vec<(u32, u32, i32, i32)> {
    i.properties
        .iter()
        .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
        .collect()
}
fn lists(i: &Item) -> Vec<Vec<(u32, u32, i32, i32)>> {
    i.set_attributes
        .iter()
        .map(|s| {
            s.iter()
                .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
                .collect()
        })
        .collect()
}
fn capacity_range(i: &Item) -> std::ops::Range<u64> {
    let start = i.properties.first().unwrap().range.start;
    start - 9..start - 5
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

#[invariant_test]
fn registered_factories_write_primary_capacity_without_a_stat_record_and_keep_every_bonus() {
    for &(id, code, min, max) in PROFILES {
        for maximum in [false, true] {
            let recipe = spec(id, code, maximum);
            let model = manufacture_v3_item(&recipe, 0xA1310001).unwrap();
            assert!(model.bits.is_empty() && model.segments.is_empty());
            let (index, save) = manufactured(recipe);
            let (_, inferred) = manufactured(spec(id, "", maximum));
            assert_eq!(save, inferred);
            let parsed = read(&save);
            let item = &parsed[index];
            let capacity = if maximum { max } else { min };
            wire(&save, index, capacity);
            assert_eq!(profile(item), profile(&model));
            assert_eq!(lists(item), lists(&model));
            assert_eq!(
                (
                    item.defense,
                    item.max_durability,
                    item.current_durability,
                    item.quantity
                ),
                (
                    model.defense,
                    model.max_durability,
                    model.current_durability,
                    model.quantity
                )
            );
            assert!(item.socketed_items.is_empty());
            assert_eq!(
                (
                    item.num_socketed_items,
                    item.body.d2r_v3_auxiliary.as_ref().unwrap().filled_sockets
                ),
                (0, 0)
            );
            let source = d2r_core::data::set_construction::SET_CREATION_TEMPLATES
                .iter()
                .find(|t| t.id == id as u32)
                .unwrap();
            let flags: [bool; 5] = std::array::from_fn(|n| !source.bonuses[n].is_empty());
            assert_eq!(
                item.body
                    .d2r_v3_auxiliary
                    .as_ref()
                    .unwrap()
                    .set_property_flags,
                Some(flags)
            );
            assert_eq!(
                item.set_list_count as usize,
                flags.iter().filter(|f| **f).count()
            );
            if id == 75 {
                assert_eq!(item.set_list_count, 5);
            }
            collateral(&save);
            proof(&format!("set-socket-{id}-{maximum}.d2s"), &save);
        }
    }
}

#[invariant_test]
fn ordered_runes_preserve_set_effects_and_exact_clear_history_in_direct_and_draft_paths() {
    let (index, base) = manufactured(spec(68, "9mt", true));
    for draft in [false, true] {
        let mut s = EditorSession::from_bytes(&base, "set-socket-runes").unwrap();
        if draft {
            apply(
                &mut s,
                UiIntent::OpenItemForgeDraft {
                    item_index: index as i32,
                },
            );
        }
        let insert = |code: &str| UiIntent::InsertSocketedRune {
            item_index: index as i32,
            rune_code: code.into(),
        };
        for code in ["r08", "r09", "r10"] {
            apply(&mut s, insert(code));
        }
        assert_eq!(reject(&mut s, insert("r11")), "no_empty_socket");
        apply(&mut s, UiIntent::Undo);
        let state = s.project();
        assert!(if draft {
            state.active_item_draft.unwrap().can_redo
        } else {
            state.can_redo
        });
        assert_eq!(reject(&mut s, insert("rin")), "invalid_socket_rune");
        apply(&mut s, UiIntent::Redo);
        if draft {
            assert_eq!(s.to_save_bytes().unwrap(), base);
            apply(&mut s, UiIntent::ApplyItemForgeDraft);
        }
        let filled = s.to_save_bytes().unwrap();
        wire(&filled, index, 3);
        let empty = read(&base);
        let parsed = read(&filled);
        let host = &parsed[index];
        assert_eq!(profile(host), profile(&empty[index]));
        assert_eq!(lists(host), lists(&empty[index]));
        assert_eq!(host.header.id, empty[index].header.id);
        assert!(!host.header.is_runeword);
        assert_eq!(
            (
                host.num_socketed_items,
                host.body.d2r_v3_auxiliary.as_ref().unwrap().filled_sockets
            ),
            (3, 3)
        );
        assert_eq!(
            host.socketed_items
                .iter()
                .map(|c| c.code.trim())
                .collect::<Vec<_>>(),
            ["r08", "r09", "r10"]
        );
        for child in &host.socketed_items {
            assert_eq!(child.header.mode, 6);
            assert!(child.header.is_compact);
            assert_eq!(child.header.id, None);
            assert!(child.range.end > child.range.start);
            assert!(child.socketed_items.is_empty());
        }
        for pair in host.socketed_items.windows(2) {
            assert!(pair[0].range.end <= pair[1].range.start);
        }
        peers(&base, &filled, index);
        if draft {
            apply(
                &mut s,
                UiIntent::OpenItemForgeDraft {
                    item_index: index as i32,
                },
            );
        }
        apply(
            &mut s,
            UiIntent::ClearSocketedItems {
                item_index: index as i32,
            },
        );
        if draft {
            assert_eq!(s.to_save_bytes().unwrap(), filled);
            apply(&mut s, UiIntent::ApplyItemForgeDraft);
        }
        assert_eq!(s.to_save_bytes().unwrap(), base);
        apply(&mut s, UiIntent::Undo);
        assert_eq!(s.to_save_bytes().unwrap(), filled);
        apply(&mut s, UiIntent::Redo);
        assert_eq!(s.to_save_bytes().unwrap(), base);
        let mut reopened = EditorSession::from_bytes(&filled, "set-socket-reopened").unwrap();
        apply(
            &mut reopened,
            UiIntent::ClearSocketedItems {
                item_index: index as i32,
            },
        );
        assert_eq!(reopened.to_save_bytes().unwrap(), base);
        proof(&format!("set-socket-filled-{draft}.d2s"), &filled);
    }
    let mut cancel = EditorSession::from_bytes(&base, "set-socket-cancel").unwrap();
    apply(
        &mut cancel,
        UiIntent::OpenItemForgeDraft {
            item_index: index as i32,
        },
    );
    apply(
        &mut cancel,
        UiIntent::InsertSocketedRune {
            item_index: index as i32,
            rune_code: "r08".into(),
        },
    );
    apply(&mut cancel, UiIntent::DiscardItemForgeDraft);
    assert_eq!(cancel.to_save_bytes().unwrap(), base);
}

#[invariant_test]
fn capacity_edits_only_change_the_structural_field_and_level_caps_are_source_driven() {
    let (index, base) = manufactured(spec(83, "7ws", true));
    for draft in [false, true] {
        let mut s = EditorSession::from_bytes(&base, "set-capacity-edit").unwrap();
        if draft {
            apply(
                &mut s,
                UiIntent::OpenItemForgeDraft {
                    item_index: index as i32,
                },
            );
        }
        apply(
            &mut s,
            UiIntent::SetItemSockets {
                item_index: index as i32,
                sockets: 3,
            },
        );
        if draft {
            assert_eq!(s.to_save_bytes().unwrap(), base);
            apply(&mut s, UiIntent::ApplyItemForgeDraft);
        }
        let edited = s.to_save_bytes().unwrap();
        wire(&edited, index, 3);
        let a = read(&base);
        let b = read(&edited);
        assert_eq!(profile(&a[index]), profile(&b[index]));
        assert_eq!(lists(&a[index]), lists(&b[index]));
        assert_eq!(a[index].set_list_count, b[index].set_list_count);
        let range = capacity_range(&a[index]);
        for bit in 0..base.len() as u64 * 8 {
            if !(64..128).contains(&bit) && !range.contains(&bit) {
                assert_eq!(bits(&base, bit, bit + 1), bits(&edited, bit, bit + 1));
            }
        }
        apply(&mut s, UiIntent::Undo);
        assert_eq!(s.to_save_bytes().unwrap(), base);
        assert_eq!(
            reject(
                &mut s,
                UiIntent::SetItemSockets {
                    item_index: index as i32,
                    sockets: 6
                }
            ),
            "sockets_out_of_range"
        );
        apply(&mut s, UiIntent::Redo);
        assert_eq!(s.to_save_bytes().unwrap(), edited);
        apply(
            &mut s,
            UiIntent::SetItemSockets {
                item_index: index as i32,
                sockets: 4,
            },
        );
        assert_eq!(s.to_save_bytes().unwrap(), base);
        proof(&format!("set-socket-capacity-{draft}.d2s"), &edited);
    }
    for (level, capacity) in [(25, 3), (26, 4), (40, 4), (41, 4)] {
        let mut recipe = spec(83, "7ws", true);
        recipe.item_level = Some(level);
        let (index, save) = manufactured(recipe);
        wire(&save, index, capacity);
    }
}

#[invariant_test]
fn source_socket_overrides_and_invalid_context_preserve_redo_and_reopen_deletion_is_exact() {
    let (index, base) = manufactured(spec(84, "paf", false));
    let mut s = EditorSession::from_bytes(&base, "set-socket-reject").unwrap();
    apply(
        &mut s,
        UiIntent::DeleteItem {
            item_index: index as i32,
        },
    );
    assert_eq!(s.to_save_bytes().unwrap(), CARRIER);
    apply(&mut s, UiIntent::Undo);
    for capacity in [2, 4] {
        let mut recipe = spec(84, "paf", false);
        recipe.sockets = Some(capacity);
        assert_eq!(
            reject(
                &mut s,
                UiIntent::ManufactureItem {
                    spec: recipe,
                    target_container: ShopSpawnTarget::SpawnInventory
                }
            ),
            "sockets_conflict"
        );
    }
    let mut wrong = spec(66, "hax", false);
    assert_eq!(
        reject(
            &mut s,
            UiIntent::ManufactureItem {
                spec: wrong.clone(),
                target_container: ShopSpawnTarget::SpawnInventory
            }
        ),
        "template_base_mismatch"
    );
    wrong = spec(66, "dr8", false);
    wrong.sockets = Some(8);
    assert_eq!(
        reject(
            &mut s,
            UiIntent::ManufactureItem {
                spec: wrong,
                target_container: ShopSpawnTarget::SpawnInventory
            }
        ),
        "sockets_out_of_range"
    );
    apply(&mut s, UiIntent::Redo);
    assert_eq!(s.to_save_bytes().unwrap(), CARRIER);
    apply(&mut s, UiIntent::Undo);
    assert_eq!(s.to_save_bytes().unwrap(), base);
    let mut reopened = EditorSession::from_bytes(&base, "set-socket-remove").unwrap();
    apply(
        &mut reopened,
        UiIntent::DeleteItem {
            item_index: index as i32,
        },
    );
    assert_eq!(reopened.to_save_bytes().unwrap(), CARRIER);
}
