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
    assert_native_placement_inverse(
        "rvs",
        ItemContainer::Belt,
        ContainerKind::Belt,
        (3, 0),
        true,
    );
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
