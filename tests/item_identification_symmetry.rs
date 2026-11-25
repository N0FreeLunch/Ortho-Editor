use std::{fs, path::Path};

use d2r_core::data::generated::layout_policy::D2rV3ItemHeaderFlags;
use d2r_core::domain::contracts::{
    BatchItemWireDto, ItemBoundaryValidator, ItemContractError, ItemStatOpWireDto, ItemTarget,
    ItemWireDto, NumericOp, SaveMutationDto, SaveMutationPipeline, SaveMutationValidator,
};
use d2r_core::domain::header::axiom::{CHECKSUM_OFFSET, FILE_SIZE_OFFSET};
use d2r_core::domain::item::stream::{ItemContainer, ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{Item, ItemQuality};
use d2r_core::item::HuffmanTree;
use d2r_core::projection::{ContainerKind, EditorSession, UiIntent};
use d2r_core::save::{Save, recalculate_checksum, try_apply_item_mutation};
use d2r_macros::invariant_test;

const MITTS: &str = "tests/fixtures/savegames/gameplay/items/NEC_ITEM_Set_ArcticMitts_tgl.d2s";
const PERSONALIZED: &str =
    "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaPersonalizeComplete.d2s";
const COLDKILL: &str = "tests/fixtures/savegames/gameplay/items/NEC_ITEM_Unique_Coldkill_9ha.d2s";
const INCREASED_ATTACK_SPEED: u32 = 93;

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

#[invariant_test]
fn composite_validation_rejects_property_changes_on_an_item_being_unidentified() {
    let bytes = fixture(COLDKILL);
    let index = coldkill_index(&read_v3(&bytes));
    let request = SaveMutationDto {
        items: vec![ItemWireDto {
            is_identified: Some(false),
            ..coldkill_damage_edit(index, NumericOp::Add(1))
        }],
        ..Default::default()
    };
    let error = SaveMutationValidator::validate(&request, &bytes, &HuffmanTree::new())
        .expect_err("validation must reject a property request whose result is unidentified");
    assert_eq!(error.code, 422);
    assert_eq!(error.errors["items[0].stats"][0].code, "unidentified_item");
}

#[invariant_test]
fn ordered_validation_and_direct_execution_check_current_identification() {
    let bytes = fixture(COLDKILL);
    let before = read_v3(&bytes);
    let index = coldkill_index(&before);
    let native = &before.items[index];
    let tree = HuffmanTree::new();
    let edit = coldkill_damage_edit(index, NumericOp::Add(1));
    let request = SaveMutationDto {
        items: vec![
            ItemWireDto {
                target: ItemTarget::by_index(index),
                is_identified: Some(false),
                ..Default::default()
            },
            edit.clone(),
        ],
        ..Default::default()
    };
    let rejected = SaveMutationValidator::validate(&request, &bytes, &tree)
        .expect_err("a preceding unidentify step cancels the transaction during validation");
    assert_eq!(rejected.code, 422);
    assert_eq!(
        rejected
            .errors
            .get("items[1].stats")
            .map(|v| v[0].code.as_ref()),
        Some("unidentified_item")
    );

    let mut editor = EditorSession::from_bytes(&bytes, COLDKILL).unwrap();
    set_identified(&mut editor, index, false, false);
    let hidden = editor.to_save_bytes().unwrap();
    assert!(!read_v3(&hidden).items[index].is_identified);
    let single = ItemBoundaryValidator::validate(&edit, Some(native)).unwrap();
    let failed = try_apply_item_mutation(&hidden, &single, &tree)
        .expect_err("the same contract cannot edit an unidentified host");
    let ItemContractError::FieldViolations(fields) = failed else {
        panic!("must reject before serialization: {failed:?}");
    };
    assert_eq!(fields["item.stats"][0].code, "unidentified_item");
}

#[invariant_test]
fn explicitly_reidentified_item_accepts_a_reversible_property_edit() {
    let bytes = fixture(COLDKILL);
    let before = read_v3(&bytes);
    let index = coldkill_index(&before);
    let mut editor = EditorSession::from_bytes(&bytes, COLDKILL).unwrap();
    set_identified(&mut editor, index, false, false);
    let hidden = editor.to_save_bytes().unwrap();
    let mut reopened = EditorSession::from_bytes(&hidden, COLDKILL).unwrap();
    set_identified(&mut reopened, index, true, false);
    let identified = reopened.to_save_bytes().unwrap();
    assert!(identified == bytes);

    let tree = HuffmanTree::new();
    let edit = coldkill_damage_edit(index, NumericOp::Add(1));
    let request = SaveMutationDto {
        items: vec![edit],
        ..Default::default()
    };
    let contract = SaveMutationValidator::validate(&request, &identified, &tree).unwrap();
    let output = SaveMutationPipeline::execute(&identified, &contract, &tree).unwrap();
    assert_save_integrity(&output);
    let changed = read_v3(&output);
    assert!(changed.items[index].is_identified);
    let range = before.items[index].range;
    assert_eq!(changed.items[index].range, range);
    assert_eq!(&bytes[..CHECKSUM_OFFSET], &output[..CHECKSUM_OFFSET]);
    let header_end = CHECKSUM_OFFSET + 4;
    assert_eq!(
        &bytes[header_end..byte(range.start)],
        &output[header_end..byte(range.start)]
    );
    assert_eq!(&bytes[byte(range.end)..], &output[byte(range.end)..]);
    let original_damage = before.items[index]
        .properties
        .iter()
        .find(|p| p.stat_id == 17)
        .unwrap();
    let new_damage = changed.items[index]
        .properties
        .iter()
        .find(|p| p.stat_id == 17)
        .unwrap();
    assert_eq!(new_damage.value, original_damage.value + 1);
    let reverse = coldkill_damage_edit(index, NumericOp::Sub(1));
    let contract = ItemBoundaryValidator::validate(&reverse, Some(&changed.items[index])).unwrap();
    let restored = try_apply_item_mutation(&output, &contract, &tree).unwrap();
    assert!(
        restored == bytes,
        "restoring enhanced damage must restore the native save"
    );
}

#[invariant_test]
fn ordered_relative_item_edits_equal_independent_calls_and_reverse_exactly() {
    let bytes = fixture(COLDKILL);
    let before = read_v3(&bytes);
    let index = coldkill_index(&before);
    let add = coldkill_damage_edit(index, NumericOp::Add(1));
    let one = |edit: ItemWireDto| SaveMutationDto {
        items: vec![edit],
        ..Default::default()
    };
    let once = apply_save_request(&bytes, &one(add.clone()));
    let twice = apply_save_request(&once, &one(add.clone()));
    let two = SaveMutationDto {
        items: vec![add.clone(), add],
        ..Default::default()
    };
    let ordered = apply_save_request(&bytes, &two);
    assert!(
        ordered == twice,
        "each relative step must see the previous result"
    );
    assert_save_integrity(&ordered);
    let after = read_v3(&ordered);
    let native = &before.items[index];
    let edited = &after.items[index];
    for stat_id in [17, 18] {
        let old = native
            .properties
            .iter()
            .find(|p| p.stat_id == stat_id)
            .unwrap();
        let new = edited
            .properties
            .iter()
            .find(|p| p.stat_id == stat_id)
            .unwrap();
        assert_eq!(new.value, old.value + 2);
    }
    assert_eq!(edited.range, native.range);
    let item_end = byte(native.range.end);
    assert_eq!(&ordered[item_end..], &bytes[item_end..]);
    let restored = apply_save_request(
        &ordered,
        &one(coldkill_damage_edit(index, NumericOp::Sub(2))),
    );
    assert!(
        restored == bytes,
        "the inverse must restore the original save bytes"
    );
}

#[invariant_test]
fn ordered_durability_subtraction_rejects_underflow_on_the_second_step() {
    let bytes = fixture(COLDKILL);
    let before = read_v3(&bytes);
    let index = coldkill_index(&before);
    let durability = before.items[index].current_durability.unwrap();
    assert!(durability > 1);
    let subtract = |amount| ItemWireDto {
        target: ItemTarget::by_index(index),
        durability: Some(NumericOp::Sub(amount)),
        ..Default::default()
    };
    let request = SaveMutationDto {
        items: vec![subtract(u32::from(durability)), subtract(1)],
        ..Default::default()
    };
    let error = SaveMutationValidator::validate(&request, &bytes, &HuffmanTree::new())
        .expect_err("the first request consumes all available durability");
    assert_eq!(error.code, 422);
    assert_eq!(error.errors["items[1].durability"][0].code, "underflow");
}

#[invariant_test]
fn item_edit_uses_the_preceding_batch_identification_result() {
    let bytes = fixture(COLDKILL);
    let index = coldkill_index(&read_v3(&bytes));
    let individual = SaveMutationDto {
        items: vec![coldkill_damage_edit(index, NumericOp::Add(1))],
        ..Default::default()
    };
    let separate = apply_save_request(&bytes, &individual);

    let mut editor = EditorSession::from_bytes(&bytes, COLDKILL).unwrap();
    set_identified(&mut editor, index, false, false);
    let hidden = editor.to_save_bytes().unwrap();
    assert!(!read_v3(&hidden).items[index].is_identified);
    let combined = SaveMutationDto {
        batch_items: Some(BatchItemWireDto {
            identify_all: Some(true),
            ..Default::default()
        }),
        ..individual
    };
    let ordered = apply_save_request(&hidden, &combined);
    assert!(
        ordered == separate,
        "the following property edit must see the batch identification result"
    );
}

#[invariant_test]
fn raw_options_follow_array_order_and_match_independent_native_edits() {
    let bytes = fixture(COLDKILL);
    let before = read_v3(&bytes);
    let index = coldkill_index(&before);
    let one = raw_speed_request(index, [NumericOp::Add(1)]);
    let first = apply_save_request(&bytes, &one);
    let separate = apply_save_request(&first, &one);
    let ordered = apply_save_request(
        &bytes,
        &raw_speed_request(index, [NumericOp::Add(1), NumericOp::Add(1)]),
    );
    assert!(
        ordered == separate,
        "two relative operations must use successive values"
    );
    assert_save_integrity(&ordered);
    let after = read_v3(&ordered);
    let original = &before.items[index];
    let edited = &after.items[index];
    assert_eq!(original.range, edited.range);
    assert_eq!(
        &bytes[byte(original.range.end)..],
        &ordered[byte(edited.range.end)..]
    );
    let mut expected = properties(original);
    let speed = expected
        .iter_mut()
        .find(|(id, _, _, _)| *id == INCREASED_ATTACK_SPEED)
        .unwrap();
    assert_eq!(speed.3, 30);
    speed.2 += 2;
    speed.3 += 2;
    assert_eq!(properties(edited), expected);
    let inverse = apply_save_request(&ordered, &raw_speed_request(index, [NumericOp::Sub(2)]));
    assert!(inverse == bytes);

    let mixed_ops = [NumericOp::Set(34), NumericOp::Sub(2), NumericOp::Add(1)];
    let mixed = apply_save_request(&bytes, &raw_speed_request(index, mixed_ops));
    let individual = mixed_ops.into_iter().fold(bytes, |saved, op| {
        apply_save_request(&saved, &raw_speed_request(index, [op]))
    });
    assert!(
        mixed == individual,
        "assignment and both relative directions must compose"
    );
}

#[invariant_test]
fn raw_relative_properties_see_named_values_written_earlier_in_the_item_request() {
    let bytes = fixture(COLDKILL);
    let index = coldkill_index(&read_v3(&bytes));
    let named = coldkill_damage_edit(index, NumericOp::Add(1));
    let dto = SaveMutationDto {
        items: vec![ItemWireDto {
            stats: [17, 18]
                .map(|id| ItemStatOpWireDto::new(id, NumericOp::Add(1)))
                .to_vec(),
            ..named
        }],
        ..Default::default()
    };
    let expected = SaveMutationDto {
        items: vec![coldkill_damage_edit(index, NumericOp::Add(2))],
        ..Default::default()
    };
    assert!(apply_save_request(&bytes, &dto) == apply_save_request(&bytes, &expected));
}

#[invariant_test]
fn raw_v3_stat_ranges_reject_each_invalid_intermediate_value() {
    use d2r_core::domain::stats::{stat_save_add, stat_save_bits};

    let bytes = fixture(COLDKILL);
    let index = coldkill_index(&read_v3(&bytes));
    let save_add = stat_save_add(INCREASED_ATTACK_SPEED).unwrap();
    let min = -save_add;
    let max = (1 << stat_save_bits(INCREASED_ATTACK_SPEED).unwrap()) - 1 - save_add;
    assert_eq!((min, max), (-20, 107));
    let tree = HuffmanTree::new();
    for (ops, code) in [
        (
            [NumericOp::Set(max), NumericOp::Add(1), NumericOp::Sub(1)],
            "overflow",
        ),
        (
            [NumericOp::Set(min), NumericOp::Add(-1), NumericOp::Add(1)],
            "underflow",
        ),
        (
            [NumericOp::Set(max), NumericOp::Sub(-1), NumericOp::Sub(1)],
            "overflow",
        ),
    ] {
        let dto = raw_speed_request(index, ops);
        let err = SaveMutationValidator::validate(&dto, &bytes, &tree)
            .expect_err("a later correction cannot conceal an illegal intermediate stat value");
        assert_eq!(err.code, 422);
        assert_eq!(err.errors["items[0].stats[1].value"][0].code, code);
    }
}

fn raw_speed_request(
    index: usize,
    ops: impl IntoIterator<Item = NumericOp<i32>>,
) -> SaveMutationDto {
    SaveMutationDto {
        items: vec![ItemWireDto {
            target: ItemTarget::by_index(index),
            stats: ops
                .into_iter()
                .map(|op| ItemStatOpWireDto::new(INCREASED_ATTACK_SPEED, op))
                .collect(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn apply_save_request(bytes: &[u8], request: &SaveMutationDto) -> Vec<u8> {
    let tree = HuffmanTree::new();
    let contract = SaveMutationValidator::validate(request, bytes, &tree).unwrap();
    SaveMutationPipeline::execute(bytes, &contract, &tree).unwrap()
}

fn coldkill_index(stream: &PlayerItemStream) -> usize {
    stream
        .items
        .iter()
        .position(|item| item.code.trim() == "9ha" && item.is_identified && item.mode == 0)
        .unwrap()
}

fn coldkill_damage_edit(index: usize, op: NumericOp<i32>) -> ItemWireDto {
    ItemWireDto {
        target: ItemTarget::by_index(index),
        enhanced_damage: Some(op),
        ..Default::default()
    }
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
