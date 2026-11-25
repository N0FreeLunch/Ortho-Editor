use std::{fs, path::Path};

use d2r_core::data::generated::layout_policy::D2rV3ItemHeaderFlags;
use d2r_core::domain::header::axiom::{CHECKSUM_OFFSET, FILE_SIZE_OFFSET};
use d2r_core::domain::item::stream::{ItemContainer, ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{Item, ItemQuality};
use d2r_core::item::HuffmanTree;
use d2r_core::projection::{ContainerKind, EditorSession, UiIntent};
use d2r_core::save::{Save, recalculate_checksum};
use d2r_macros::invariant_test;

const MITTS: &str = "tests/fixtures/savegames/gameplay/items/NEC_ITEM_Set_ArcticMitts_tgl.d2s";
const PERSONALIZED: &str =
    "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaPersonalizeComplete.d2s";

#[invariant_test]
fn native_set_unidentify_changes_only_the_flag_and_roundtrips_after_reopen() {
    let original = fixture(MITTS);
    let before = read_v3(&original);
    let index = before
        .items
        .iter()
        .position(|item| item.code.trim() == "tgl")
        .unwrap();
    let native = &before.items[index];
    assert_eq!(native.quality, Some(ItemQuality::Set));
    assert!(native.is_identified && native.mode == 0 && !native.properties.is_empty());
    assert!(native.set_list_count > 0);

    let mut editor = EditorSession::from_bytes(&original, MITTS).unwrap();
    set_identified(&mut editor, index, false, false);
    let concealed = editor.to_save_bytes().unwrap();
    assert_save_integrity(&concealed);
    let forward = read_v3(&concealed);
    let hidden = &forward.items[index];
    assert!(!hidden.is_identified && hidden.properties.is_empty());
    assert_eq!(hidden.set_list_count, native.set_list_count);
    assert!(hidden.set_attributes.iter().all(Vec::is_empty));

    assert_eq!(concealed.len(), original.len());
    let different: Vec<_> = original
        .iter()
        .zip(&concealed)
        .enumerate()
        .filter(|(offset, (a, b))| {
            !(CHECKSUM_OFFSET..CHECKSUM_OFFSET + 4).contains(offset) && a != b
        })
        .map(|(offset, (a, b))| (offset, a ^ b))
        .collect();
    assert_eq!(
        different,
        vec![(
            byte(native.range.start),
            D2rV3ItemHeaderFlags::IDENTIFIED as u8
        )]
    );

    let mut reopened = EditorSession::from_bytes(&concealed, MITTS).unwrap();
    set_identified(&mut reopened, index, true, false);
    let restored = reopened.to_save_bytes().unwrap();
    assert!(
        restored == original,
        "re-identification must restore the original save"
    );
}

#[invariant_test]
fn native_lossy_unidentify_removes_attachments_and_preserves_properties_and_boundaries() {
    let original = fixture(PERSONALIZED);
    let initial = read_v3(&original);
    let index = initial
        .items
        .iter()
        .position(|item| item.code.trim() == "brs" && item.header.is_personalized)
        .unwrap();
    let mut editor = EditorSession::from_bytes(&original, PERSONALIZED).unwrap();
    let stored = editor.apply_intent(UiIntent::QuickMoveItem {
        item_index: index as i32,
        target_container: ContainerKind::Stash,
    });
    assert!(stored.ok, "{:?}", stored.rejection);
    let baseline = editor.to_save_bytes().unwrap();
    let before = read_v3(&baseline);
    let native = &before.items[index];
    assert_eq!(before.placement(native).container, ItemContainer::Stash);
    assert_eq!(native.quality, Some(ItemQuality::Unique));
    assert!(native.is_identified && native.header.is_personalized);
    assert!(native.personalized_player_name.is_some());
    assert_eq!(native.socketed_items.len(), 1);
    assert!(!native.properties.is_empty());

    let mut editor = EditorSession::from_bytes(&baseline, PERSONALIZED).unwrap();
    set_identified(&mut editor, index, false, true);
    let output = editor.to_save_bytes().unwrap();
    assert_save_integrity(&output);
    let forward = read_v3(&output);
    let hidden = &forward.items[index];
    assert!(!hidden.is_identified && hidden.properties.is_empty());
    assert!(!hidden.header.is_personalized && hidden.personalized_player_name.is_none());
    assert!(hidden.socketed_items.is_empty());
    assert_eq!(hidden.sockets, native.sockets);
    assert_eq!(hidden.unique_id, native.unique_id);
    assert_eq!(forward.placement(hidden), before.placement(native));
    assert_only_target_shortened(&baseline, &before, &output, &forward, index);

    let mut reopened = EditorSession::from_bytes(&output, PERSONALIZED).unwrap();
    set_identified(&mut reopened, index, true, false);
    let revealed = reopened.to_save_bytes().unwrap();
    assert_save_integrity(&revealed);
    let reidentified = read_v3(&revealed);
    let item = &reidentified.items[index];
    assert!(item.is_identified && !item.header.is_personalized);
    assert!(item.socketed_items.is_empty());
    assert_eq!(item.sockets, native.sockets);
    assert_eq!(properties(item), properties(native));
    assert_only_target_shortened(&baseline, &before, &revealed, &reidentified, index);

    let undone = editor.apply_intent(UiIntent::Undo);
    assert!(undone.ok, "{:?}", undone.rejection);
    assert!(
        editor.to_save_bytes().unwrap() == baseline,
        "Undo must restore both removed attachments"
    );
}

fn fixture(relative: &str) -> Vec<u8> {
    fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(relative)).unwrap()
}

fn read_v3(bytes: &[u8]) -> PlayerItemStream {
    let parsed = PlayerItemStream::read(bytes, &HuffmanTree::new()).unwrap();
    assert_eq!(parsed.dialect, ItemStreamDialect::D2rV3);
    parsed
}

fn set_identified(editor: &mut EditorSession, index: usize, is_identified: bool, lossy: bool) {
    let result = editor.apply_intent(UiIntent::SetItemIdentified {
        item_index: index as i32,
        is_identified,
        lossy,
    });
    assert!(result.ok, "{:?}", result.rejection);
}

fn assert_save_integrity(bytes: &[u8]) {
    let header = Save::from_bytes(bytes).unwrap().header;
    assert_eq!(header.file_size as usize, bytes.len());
    assert_eq!(header.checksum, recalculate_checksum(bytes).unwrap());
}

fn properties(item: &Item) -> Vec<(u32, u32, i32, i32)> {
    item.properties
        .iter()
        .map(|p| (p.stat_id, p.param, p.raw_value, p.value))
        .collect()
}

fn byte(bit: u64) -> usize {
    assert!(bit.is_multiple_of(8));
    (bit / 8) as usize
}

fn assert_only_target_shortened(
    baseline: &[u8],
    before: &PlayerItemStream,
    output: &[u8],
    after: &PlayerItemStream,
    index: usize,
) {
    let native = &before.items[index];
    let edited = &after.items[index];
    assert_eq!(before.items.len(), after.items.len());
    assert_eq!(native.range.start, edited.range.start);
    assert!(edited.range.end < native.range.end);
    let delta = native.range.end - edited.range.end;
    assert_eq!(baseline.len() - output.len(), byte(delta));
    assert_eq!(&baseline[..FILE_SIZE_OFFSET], &output[..FILE_SIZE_OFFSET]);
    let target_start = byte(native.range.start);
    let header_end = CHECKSUM_OFFSET + 4;
    assert_eq!(
        &baseline[header_end..target_start],
        &output[header_end..target_start]
    );
    assert_eq!(
        &baseline[byte(native.range.end)..],
        &output[byte(edited.range.end)..]
    );

    for (offset, (original, reparsed)) in before.items.iter().zip(&after.items).enumerate() {
        if offset != index {
            let shift = if offset < index { 0 } else { delta };
            assert_eq!(
                original.range.start - shift,
                reparsed.range.start,
                "item {offset} start"
            );
            assert_eq!(
                original.range.end - shift,
                reparsed.range.end,
                "item {offset} end"
            );
            assert_eq!(original.code, reparsed.code);
        }
    }
}
