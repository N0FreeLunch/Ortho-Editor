use std::{fs, path::Path};

use d2r_core::data::generated::layout_policy::D2rV3ItemHeaderLayout as W;
use d2r_core::domain::header::axiom::CHECKSUM_OFFSET;
use d2r_core::domain::item::Item;
use d2r_core::domain::item::stream::{ItemContainer, ItemStreamDialect, PlayerItemStream};
use d2r_core::item::HuffmanTree;
use d2r_core::projection::{ContainerKind, EditorSession, UiIntent};
use d2r_core::save::{Save, recalculate_checksum};
use d2r_macros::invariant_test;

const FIXTURE: &str =
    "tests/fixtures/savegames/gameplay/normal/act4/TESTASSASSIN_Act5_TwoHandedBarb_Guslav.d2s";
const NO_BELT: &str =
    "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_FreshStart.d2s";
const LIGHT_BELT: &str =
    "tests/fixtures/savegames/gameplay/normal/act3/TESTDRUID_Q6_DuranceOfHateEntry.d2s";

#[invariant_test]
fn native_v3_armor_re_equips_with_both_wire_slot_fields_and_restores_the_save() {
    assert_native_placement_inverse(
        "stu",
        ItemContainer::Equipment,
        ContainerKind::Equipment,
        (3, 0),
        false,
    );
}

#[invariant_test]
fn native_v3_compact_potion_returns_to_its_belt_cell_and_restores_the_save() {
    // Target the top occupied cell in column 3 so moving it out preserves zero-shift
    // placement isolation under the bottom-filled belt invariant; bottom-row compaction
    // is verified by v3_belt_column_gap_rejected_and_bottom_removal_compacts_column.
    let (_, stream) = read_v3_fixture(FIXTURE);
    let top_y = stream
        .items
        .iter()
        .filter(|item| item.mode == 2 && item.code.trim() == "rvs" && item.x % 4 == 3)
        .map(|item| i32::from(item.x / 4))
        .max()
        .expect("column 3 must hold an rvs potion");
    assert_native_placement_inverse(
        "rvs",
        ItemContainer::Belt,
        ContainerKind::Belt,
        (3, top_y),
        true,
    );
}

#[invariant_test]
fn native_v3_four_row_belt_preserves_the_highest_row() {
    assert_native_placement_inverse(
        "hp5",
        ItemContainer::Belt,
        ContainerKind::Belt,
        (0, 3),
        true,
    );
}

#[invariant_test]
fn v3_moves_and_previews_respect_the_equipped_belt_height() {
    for (fixture, equipped_belt, first_invalid_row) in
        [(NO_BELT, None, 1), (LIGHT_BELT, Some("vbl"), 2)]
    {
        let (bytes, stream) = read_v3_fixture(fixture);
        let waist = stream
            .items
            .iter()
            .find(|item| item.mode == 1 && item.location == 8);
        assert_eq!(waist.map(|item| item.code.trim()), equipped_belt);
        let (index, item) = stream
            .items
            .iter()
            .enumerate()
            .find(|(_, item)| item.mode == 2)
            .unwrap();
        let mut editor = EditorSession::from_bytes(&bytes, fixture).unwrap();
        let select = editor.apply_intent(UiIntent::SelectItemForMove {
            item_index: Some(index as i32),
        });
        assert!(select.ok);
        assert!(editor.project().allowed_move_targets.iter().any(|target| {
            target.container == ContainerKind::Belt && target.y == first_invalid_row - 1
        }));

        let blocked = editor.apply_intent(UiIntent::MoveItem {
            item_index: index as i32,
            target_container: ContainerKind::Belt,
            x: i32::from(item.x % 4),
            y: first_invalid_row,
        });
        assert_eq!(
            blocked.rejection.map(|r| r.raw_code),
            Some("out_of_bounds".into()),
            "{fixture}"
        );
        assert!(editor.project().allowed_move_targets.iter().all(|target| {
            target.container != ContainerKind::Belt || target.y < first_invalid_row
        }));
        assert_eq!(editor.to_save_bytes().unwrap(), bytes);
    }
}

#[invariant_test]
fn v3_quick_move_uses_the_default_four_cells_without_a_belt() {
    let (bytes, stream) = read_v3_fixture(NO_BELT);
    let index = stream
        .items
        .iter()
        .position(|item| item.mode == 2 && item.x == 0)
        .unwrap() as i32;
    let mut editor = EditorSession::from_bytes(&bytes, NO_BELT).unwrap();
    let full = editor.apply_intent(UiIntent::QuickMoveItem {
        item_index: index,
        target_container: ContainerKind::Belt,
    });
    assert_eq!(
        full.rejection.map(|r| r.raw_code),
        Some("no_free_slot".into())
    );
    assert_eq!(editor.to_save_bytes().unwrap(), bytes);

    let out = editor.apply_intent(UiIntent::QuickMoveItem {
        item_index: index,
        target_container: ContainerKind::Stash,
    });
    assert!(out.ok, "{:?}", out.rejection);
    let stash = editor.to_save_bytes().unwrap();
    let mut editor = EditorSession::from_bytes(&stash, NO_BELT).unwrap();
    let restored = editor.apply_intent(UiIntent::QuickMoveItem {
        item_index: index,
        target_container: ContainerKind::Belt,
    });
    assert!(restored.ok, "{:?}", restored.rejection);
    assert_eq!(editor.to_save_bytes().unwrap(), bytes);
}

#[invariant_test]
fn v3_belt_removal_requires_empty_upper_rows() {
    let (bytes, stream) = read_v3_fixture(LIGHT_BELT);
    let waist = stream
        .items
        .iter()
        .position(|item| item.mode == 1 && item.location == 8)
        .unwrap() as i32;
    let unequip = || UiIntent::QuickMoveItem {
        item_index: waist,
        target_container: ContainerKind::Stash,
    };
    let mut editor = EditorSession::from_bytes(&bytes, LIGHT_BELT).unwrap();
    for operation in [unequip(), UiIntent::DeleteItem { item_index: waist }] {
        let blocked = editor.apply_intent(operation);
        assert_eq!(
            blocked.rejection.map(|r| r.raw_code),
            Some("belt_capacity_occupied".into())
        );
        assert_eq!(editor.to_save_bytes().unwrap(), bytes);
    }

    for (index, item) in stream.items.iter().enumerate() {
        if item.mode == 2 && item.x >= 4 {
            let moved = editor.apply_intent(UiIntent::QuickMoveItem {
                item_index: index as i32,
                target_container: ContainerKind::Stash,
            });
            assert!(moved.ok, "{:?}", moved.rejection);
        }
    }
    let removed = editor.apply_intent(unequip());
    assert!(removed.ok, "{:?}", removed.rejection);
    let output = editor.to_save_bytes().unwrap();
    assert_save_integrity(&output);
    let after = PlayerItemStream::read(&output, &HuffmanTree::new()).unwrap();
    assert_eq!(after.dialect, ItemStreamDialect::D2rV3);
    assert_eq!(after.items.len(), stream.items.len());
    assert_eq!(
        after.placement(&after.items[waist as usize]).container,
        ItemContainer::Stash
    );
    assert!(
        after
            .items
            .iter()
            .filter(|item| item.mode == 2)
            .all(|item| item.x < 4)
    );
}

#[invariant_test]
fn v3_belt_replacement_checks_the_incoming_belts_capacity() {
    let fixture = "tests/fixtures/savegames/gameplay/normal/act4/TESTDRUID_Act4_DiabloKilled.d2s";
    let (bytes, stream) = read_v3_fixture(fixture);
    let incoming = stream
        .items
        .iter()
        .position(|item| {
            item.code.trim() == "vbl"
                && stream.placement(item).container == ItemContainer::Inventory
        })
        .unwrap() as i32;
    let displaced = stream
        .items
        .iter()
        .position(|item| item.code.trim() == "hbl" && item.mode == 1 && item.location == 8)
        .unwrap() as i32;
    let potion = stream
        .items
        .iter()
        .position(|item| item.mode == 2 && item.x == 7)
        .unwrap() as i32;
    let mut editor = EditorSession::from_bytes(&bytes, fixture).unwrap();
    let duplicate = editor.apply_intent(UiIntent::DuplicateItem { item_index: potion });
    assert!(duplicate.ok, "{:?}", duplicate.rejection);
    let upper = editor.project().items.last().unwrap().index;
    let filled = editor.apply_intent(UiIntent::MoveItem {
        item_index: upper,
        target_container: ContainerKind::Belt,
        x: 3,
        y: 2,
    });
    assert!(filled.ok, "{:?}", filled.rejection);
    let before = editor.to_save_bytes().unwrap();
    let mut editor = EditorSession::from_bytes(&before, fixture).unwrap();
    let filled_stream = PlayerItemStream::read(&before, &HuffmanTree::new()).unwrap();
    let upper = filled_stream
        .items
        .iter()
        .position(|item| item.mode == 2 && item.x == 11)
        .unwrap() as i32;
    let replace = || UiIntent::MoveItem {
        item_index: incoming,
        target_container: ContainerKind::Equipment,
        x: 8,
        y: 0,
    };
    let blocked = editor.apply_intent(replace());
    assert_eq!(
        blocked.rejection.map(|r| r.raw_code),
        Some("belt_capacity_occupied".into())
    );
    assert_eq!(editor.to_save_bytes().unwrap(), before);

    let cleared = editor.apply_intent(UiIntent::QuickMoveItem {
        item_index: upper,
        target_container: ContainerKind::Stash,
    });
    assert!(cleared.ok, "{:?}", cleared.rejection);
    let replaced = editor.apply_intent(replace());
    assert!(replaced.ok, "{:?}", replaced.rejection);
    let stored = editor.apply_intent(UiIntent::QuickMoveItem {
        item_index: displaced,
        target_container: ContainerKind::Stash,
    });
    assert!(stored.ok, "{:?}", stored.rejection);
    let output = editor.to_save_bytes().unwrap();
    assert_save_integrity(&output);
    let reparsed = PlayerItemStream::read(&output, &HuffmanTree::new()).unwrap();
    assert_eq!(reparsed.dialect, ItemStreamDialect::D2rV3);
    assert_eq!(reparsed.items[incoming as usize].location, 8);
    assert_eq!(reparsed.items[incoming as usize].mode, 1);
    assert_eq!(reparsed.items[incoming as usize].code.trim(), "vbl");
    assert_eq!(
        reparsed
            .placement(&reparsed.items[displaced as usize])
            .container,
        ItemContainer::Stash
    );
    assert!(
        reparsed
            .items
            .iter()
            .filter(|item| item.mode == 2)
            .all(|item| item.x < 8)
    );
}

fn read_v3_fixture(fixture: &str) -> (Vec<u8>, PlayerItemStream) {
    let bytes = fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(fixture)).unwrap();
    let stream = PlayerItemStream::read(&bytes, &HuffmanTree::new()).unwrap();
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    (bytes, stream)
}

fn assert_native_placement_inverse(
    code: &str,
    raw_container: ItemContainer,
    target: ContainerKind,
    (slot_x, slot_y): (i32, i32),
    compact: bool,
) {
    let original = fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(FIXTURE)).unwrap();
    let huffman = HuffmanTree::new();
    let original_stream = PlayerItemStream::read(&original, &huffman).unwrap();
    assert_eq!(original_stream.dialect, ItemStreamDialect::D2rV3);
    let (index, native) = original_stream
        .items
        .iter()
        .enumerate()
        .find(|(_, item)| {
            item.code.trim() == code
                && original_stream.placement(item).container == raw_container
                && item.x == (slot_y * 4 + slot_x) as u8
        })
        .expect("native item in the declared slot");
    let native_placement = original_stream.placement(native);
    assert_eq!(native.is_compact, compact);
    assert_eq!(stored_in(native), Some(0));
    let item_index = i32::try_from(index).unwrap();

    let mut editor = EditorSession::from_bytes(&original, FIXTURE).unwrap();
    let result = editor.apply_intent(UiIntent::QuickMoveItem {
        item_index,
        target_container: ContainerKind::Stash,
    });
    assert!(result.ok, "move to stash: {:?}", result.rejection);
    let moved = editor.to_save_bytes().expect("export item in stash");
    assert_save_integrity(&moved);
    let moved_stream = PlayerItemStream::read(&moved, &huffman).unwrap();
    assert_eq!(moved_stream.dialect, ItemStreamDialect::D2rV3);
    let in_stash = &moved_stream.items[index];
    let stash_placement = moved_stream.placement(in_stash);
    assert_eq!(stash_placement.container, ItemContainer::Stash);
    assert_eq!(stored_in(in_stash), Some(5));
    assert_eq!(in_stash.code, native.code);
    assert_eq!(in_stash.is_compact, native.is_compact);
    assert_placement_only(&original, &original_stream, &moved, &moved_stream, index);

    let mut reopened = EditorSession::from_bytes(&moved, FIXTURE).unwrap();
    let view = reopened.project();
    let card = view
        .items
        .iter()
        .find(|card| card.index == item_index)
        .unwrap();
    assert_eq!(card.container, ContainerKind::Stash);
    assert_eq!(
        (card.x, card.y),
        (stash_placement.x.into(), stash_placement.y.into())
    );
    let result = reopened.apply_intent(UiIntent::MoveItem {
        item_index,
        target_container: target,
        x: slot_x,
        y: slot_y,
    });
    assert!(result.ok, "restore original slot: {:?}", result.rejection);
    let restored = reopened.to_save_bytes().expect("export original slot");
    assert_save_integrity(&restored);
    let restored_stream = PlayerItemStream::read(&restored, &huffman).unwrap();
    assert_eq!(restored_stream.dialect, ItemStreamDialect::D2rV3);
    let restored_item = &restored_stream.items[index];
    assert_eq!(restored_stream.placement(restored_item), native_placement);
    assert_eq!(restored_item.location, native.location);
    assert_eq!(restored_item.x, native.x);
    assert_eq!(stored_in(restored_item), Some(0));
    let first_changed_byte = original.iter().zip(&restored).position(|(a, b)| a != b);
    assert!(
        restored == original,
        "original save must be restored, first changed byte: {first_changed_byte:?}"
    );
}

fn stored_in(item: &Item) -> Option<u8> {
    item.body.d2r_v3_auxiliary.as_ref().unwrap().stored_in
}

fn assert_save_integrity(bytes: &[u8]) {
    let header = Save::from_bytes(bytes).unwrap().header;
    assert_eq!(header.file_size as usize, bytes.len());
    assert_eq!(header.checksum, recalculate_checksum(bytes).unwrap());
}

fn assert_placement_only(
    original: &[u8],
    before: &PlayerItemStream,
    moved: &[u8],
    after: &PlayerItemStream,
    target: usize,
) {
    assert_eq!(before.items.len(), after.items.len());
    assert_eq!(original.len(), moved.len());
    let payload_start = CHECKSUM_OFFSET + size_of::<u32>();
    let items_start = before.items[0].range.start as usize / 8;
    assert_eq!(original[..CHECKSUM_OFFSET], moved[..CHECKSUM_OFFSET]);
    assert_eq!(
        original[payload_start..items_start],
        moved[payload_start..items_start]
    );

    let placement_start = (W::FLAGS + W::VERSION_EXTENSION + W::VERSION_LOW) as usize;
    let placement_end = placement_start + (W::MODE + 3 * W::POSITION + W::STORED_IN) as usize;
    for (index, (old, new)) in before.items.iter().zip(&after.items).enumerate() {
        assert_eq!(old.range, new.range, "record {index} boundaries");
        let changed = old
            .bits
            .iter()
            .zip(&new.bits)
            .enumerate()
            .filter(|(_, (a, b))| a.bit != b.bit);
        if index == target {
            let offsets = changed.map(|(bit, _)| bit).collect::<Vec<_>>();
            assert!(!offsets.is_empty());
            assert!(
                offsets
                    .iter()
                    .all(|bit| (placement_start..placement_end).contains(bit)),
                "target changed outside placement: {offsets:?}"
            );
        } else {
            assert_eq!(
                changed.count(),
                0,
                "untouched record {index} ({})",
                old.code
            );
        }
    }

    let items_end = before.items.last().unwrap().range.end as usize;
    assert_eq!(items_end % 8, 0);
    assert_eq!(
        original[items_end / 8..],
        moved[items_end / 8..],
        "post-player-item sections"
    );
}

#[invariant_test]
fn v3_belt_column_gap_rejected_and_bottom_removal_compacts_column() {
    let (bytes, _) = read_v3_fixture(FIXTURE);
    let huffman = HuffmanTree::new();

    // 1. Floating belt placement (y=1 when y=0 is empty) is rejected and omitted from previews.
    let mut gap_editor = EditorSession::from_bytes(&bytes, FIXTURE).unwrap();
    let mut col3_items: Vec<(i32, i32)> = gap_editor
        .project()
        .items
        .into_iter()
        .filter(|c| c.container == ContainerKind::Belt && c.x == 3)
        .map(|c| (c.y, c.index))
        .collect();
    col3_items.sort_by_key(|&(y, _)| std::cmp::Reverse(y));
    assert!(!col3_items.is_empty(), "fixture must hold column 3 potion");
    let moved_potion = col3_items[0].1;
    for (_, idx) in col3_items {
        let out = gap_editor.apply_intent(UiIntent::QuickMoveItem {
            item_index: idx,
            target_container: ContainerKind::Stash,
        });
        assert!(out.ok, "{:?}", out.rejection);
    }
    let baseline = gap_editor.to_save_bytes().unwrap();
    let select = gap_editor.apply_intent(UiIntent::SelectItemForMove {
        item_index: Some(moved_potion),
    });
    assert!(select.ok);
    assert!(
        !gap_editor
            .project()
            .allowed_move_targets
            .iter()
            .any(|t| t.container == ContainerKind::Belt && t.x == 3 && t.y == 1)
    );
    let gap_rej = gap_editor.apply_intent(UiIntent::MoveItem {
        item_index: moved_potion,
        target_container: ContainerKind::Belt,
        x: 3,
        y: 1,
    });
    assert!(!gap_rej.ok);
    assert_eq!(
        gap_rej.rejection.as_ref().map(|r| r.raw_code.as_str()),
        Some("belt_column_gap")
    );
    assert_eq!(gap_editor.to_save_bytes().unwrap(), baseline);

    // 2. Quick-moving the bottom potion of column 0 compacts upper rows downward + Undo/Redo 0-diff.
    let mut move_editor = EditorSession::from_bytes(&bytes, FIXTURE).unwrap();
    let mut col0: Vec<_> = move_editor
        .project()
        .items
        .into_iter()
        .filter(|c| c.container == ContainerKind::Belt && c.x == 0)
        .collect();
    col0.sort_by_key(|c| c.y);
    assert!(col0.len() >= 2, "column 0 must have multiple belt rows");
    let bottom_idx = col0[0].index;
    let expected_codes: Vec<String> = col0[1..].iter().map(|c| c.code.clone()).collect();
    let expected_raw_xs: Vec<u8> = (0..expected_codes.len()).map(|y| (y * 4) as u8).collect();

    let moved_out = move_editor.apply_intent(UiIntent::QuickMoveItem {
        item_index: bottom_idx,
        target_container: ContainerKind::Stash,
    });
    assert!(moved_out.ok, "{:?}", moved_out.rejection);
    let compacted_move_bytes = move_editor.to_save_bytes().unwrap();
    assert_save_integrity(&compacted_move_bytes);
    let mut live_col0: Vec<_> = move_editor
        .project()
        .items
        .into_iter()
        .filter(|c| c.container == ContainerKind::Belt && c.x == 0)
        .collect();
    live_col0.sort_by_key(|c| c.y);
    assert_eq!(
        live_col0.iter().map(|c| c.y).collect::<Vec<_>>(),
        (0..expected_codes.len() as i32).collect::<Vec<_>>()
    );
    assert_eq!(
        live_col0.iter().map(|c| c.code.clone()).collect::<Vec<_>>(),
        expected_codes
    );
    let reparsed_move = PlayerItemStream::read(&compacted_move_bytes, &huffman).unwrap();
    let mut raw_col0_xs: Vec<u8> = reparsed_move
        .items
        .iter()
        .filter(|i| i.mode == 2 && i.x % 4 == 0)
        .map(|i| i.x)
        .collect();
    raw_col0_xs.sort();
    assert_eq!(raw_col0_xs, expected_raw_xs);
    assert!(move_editor.apply_intent(UiIntent::Undo).ok);
    assert_eq!(move_editor.to_save_bytes().unwrap(), bytes);
    assert!(move_editor.apply_intent(UiIntent::Redo).ok);
    assert_eq!(move_editor.to_save_bytes().unwrap(), compacted_move_bytes);

    // 3. Deleting the bottom potion of column 0 also compacts upper rows downward + Undo/Redo 0-diff.
    let mut del_editor = EditorSession::from_bytes(&bytes, FIXTURE).unwrap();
    let deleted = del_editor.apply_intent(UiIntent::DeleteItem {
        item_index: bottom_idx,
    });
    assert!(deleted.ok, "{:?}", deleted.rejection);
    let compacted_del_bytes = del_editor.to_save_bytes().unwrap();
    assert_save_integrity(&compacted_del_bytes);
    let reparsed_del = PlayerItemStream::read(&compacted_del_bytes, &huffman).unwrap();
    let mut del_col0_xs: Vec<u8> = reparsed_del
        .items
        .iter()
        .filter(|i| i.mode == 2 && i.x % 4 == 0)
        .map(|i| i.x)
        .collect();
    del_col0_xs.sort();
    assert_eq!(del_col0_xs, expected_raw_xs);
    assert!(del_editor.apply_intent(UiIntent::Undo).ok);
    assert_eq!(del_editor.to_save_bytes().unwrap(), bytes);
    assert!(del_editor.apply_intent(UiIntent::Redo).ok);
    assert_eq!(del_editor.to_save_bytes().unwrap(), compacted_del_bytes);

    if let Some(dir) = std::env::var_os("ORTHO_BELT_COMPACT_PROOF_DIR") {
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            Path::new(&dir).join("01_belt_move_out_compacted.d2s"),
            &compacted_move_bytes,
        )
        .unwrap();
        fs::write(
            Path::new(&dir).join("02_belt_delete_compacted.d2s"),
            &compacted_del_bytes,
        )
        .unwrap();
    }
}
