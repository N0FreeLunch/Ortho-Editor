use std::{fs, path::Path};

use d2r_core::domain::contracts::{
    ItemContractError, ItemMutationContract, ItemPersonalization, ItemTarget, SaveMutationDto,
    SaveMutationPipeline, SaveMutationValidator,
};
use d2r_core::domain::header::axiom::{CHECKSUM_OFFSET, FILE_SIZE_OFFSET};
use d2r_core::domain::item::ItemEditorExt;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::item::HuffmanTree;
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy, manufacture_v3_item,
};
use d2r_core::save::{Save, rebuild_item_section, recalculate_checksum, try_apply_item_mutation};
use d2r_macros::invariant_test;
use serde_json::{Value, json};

const BEFORE: &str =
    "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRewardAndPortalOpened.d2s";
const AFTER: &str =
    "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaPersonalizeComplete.d2s";
const NATIVE_ID: u32 = 2886697716;

#[invariant_test]
fn personalization_reproduces_the_native_anya_item_and_reverses_the_save() {
    let a = fixture(BEFORE);
    let b = fixture(AFTER);
    let tree = HuffmanTree::new();
    let before = read(&a, &tree);
    let after = read(&b, &tree);
    let source_index = index(&before);
    let source = &before.items[source_index];
    let expected = &after.items[index(&after)];
    assert!(source.personalized_player_name.is_none());
    assert_eq!(
        expected.personalized_player_name.as_deref(),
        Some("TESTDRUID")
    );
    assert_eq!(source.current_durability, Some(49));
    assert_eq!(expected.current_durability, Some(50));
    assert_eq!(source.socketed_items.len(), 1);

    let name_only = request(json!({
        "target":{"index":source_index},"personalization":{"op":"Set","value":"TESTDRUID"}
    }));
    let named = apply(&a, &name_only, &tree);
    let with_name = read(&named, &tree);
    let received = &with_name.items[source_index];
    assert_eq!(
        received.personalized_player_name.as_deref(),
        Some("TESTDRUID")
    );
    assert_eq!(received.current_durability, source.current_durability);
    assert!(
        apply(&named, &name_only, &tree) == named,
        "same name must be a byte-preserving no-op"
    );

    let result = apply(
        &a,
        &request(json!({
            "target":{"index":source_index},"personalization":{"op":"Set","value":"TESTDRUID"},
            "durability":{"op":"Set","value":50}
        })),
        &tree,
    );
    assert_integrity(&result);
    let rebuilt = read(&result, &tree);
    assert_eq!(rebuilt.items.len(), before.items.len());
    let candidate = &rebuilt.items[source_index];
    assert!(candidate.header.is_personalized);
    assert_eq!(candidate.header.id, Some(NATIVE_ID));
    assert_eq!(rebuilt.placement(candidate), before.placement(source));
    assert_eq!(candidate.range.start, source.range.start);
    assert_eq!(candidate.range.end - source.range.end, 80);
    assert_eq!(candidate.range.end - candidate.range.start, 416);
    assert!(
        candidate
            .bits
            .iter()
            .map(|bit| bit.bit)
            .eq(expected.bits.iter().map(|bit| bit.bit))
    );
    assert_eq!(&a[..FILE_SIZE_OFFSET], &result[..FILE_SIZE_OFFSET]);
    let header_end = CHECKSUM_OFFSET + 4;
    let start = boundary_byte(source.range.start);
    assert_eq!(&a[header_end..start], &result[header_end..start]);
    assert_eq!(
        &a[boundary_byte(source.range.end)..],
        &result[boundary_byte(candidate.range.end)..]
    );

    let inverse = apply(
        &result,
        &request(json!({
            "target":{"index":source_index},"personalization":{"op":"Clear"},
            "durability":{"op":"Set","value":49}
        })),
        &tree,
    );
    assert!(
        inverse == a,
        "clearing the name and restoring wear must restore the original bytes"
    );
}

#[invariant_test]
fn incompatible_personalization_is_reported_at_the_item_boundary() {
    let bytes = fixture(BEFORE);
    let tree = HuffmanTree::new();
    let stream = read(&bytes, &tree);
    let equipment = index(&stream);
    let compact = stream
        .items
        .iter()
        .position(|item| item.header.is_compact)
        .unwrap();
    for body in [
        json!({"target":{"index":equipment},"personalization":{"op":"Set","value":""}}),
        json!({"target":{"index":equipment},"personalization":{"op":"Set","value":"ABCDEFGHIJKLMNOPQ"}}),
        json!({"target":{"index":equipment},"personalization":{"op":"Set","value":"A\0B"}}),
        json!({"target":{"index":equipment},"personalization":{"op":"Set","value":"\u{0100}"}}),
        json!({"target":{"index":compact},"personalization":{"op":"Set","value":"TESTDRUID"}}),
        json!({"target":{"index":equipment},"is_identified":false,"personalization":{"op":"Set","value":"TESTDRUID"}}),
    ] {
        let error = SaveMutationValidator::validate(&request(body), &bytes, &tree)
            .expect_err("the unsupported personalization must be rejected before execution");
        assert_eq!(error.code, 422);
        assert_eq!(
            error.errors["items[0].personalization"][0].code,
            "invalid_personalization"
        );
    }

    let stale = ItemMutationContract {
        target: ItemTarget::by_index(compact),
        personalization: Some(ItemPersonalization::Set("TESTDRUID".into())),
        ..Default::default()
    };
    let Err(ItemContractError::FieldViolations(violations)) =
        try_apply_item_mutation(&bytes, &stale, &tree)
    else {
        panic!("a stale contract must be rejected against the actual compact item");
    };
    assert_eq!(
        violations["item.personalization"][0].code,
        "invalid_personalization"
    );
}

#[invariant_test]
fn source_free_weapon_accepts_a_full_width_name_and_clears_without_drift() {
    let tree = HuffmanTree::new();
    let carrier = fixture("tests/fixtures/savegames/retail/amazon_initial.d2s");
    let spec = ManufactureItemSpec {
        code: "hax".into(),
        kind: ManufactureKind::ManufactureNormal,
        roll: ManufactureRollPolicy::RollMaximum,
        item_level: Some(12),
        quantity: None,
        ethereal: false,
        sockets: None,
        staffmods: Vec::new(),
        automagic_row_id: None,
        graphics: None,
    };
    let mut fresh = manufacture_v3_item(&spec, 2728).unwrap();
    let plain = rebuild_item_section(&carrier, std::slice::from_ref(&fresh), &tree, false).unwrap();
    let plain_items = read(&plain, &tree).items;
    assert_eq!(plain_items.len(), 1);
    assert!(plain_items[0].personalized_player_name.is_none());
    let name = "ABCDEFGHIJKLMNOP";
    fresh
        .edit()
        .set_v3_personalized_name(Some(name))
        .unwrap()
        .commit();
    let authored = rebuild_item_section(&carrier, &[fresh], &tree, false).unwrap();
    assert_integrity(&authored);
    let parsed = read(&authored, &tree);
    assert_eq!(parsed.items.len(), 1);
    assert_eq!(parsed.items[0].code.trim(), "hax");
    assert_eq!(
        parsed.items[0].personalized_player_name.as_deref(),
        Some(name)
    );
    assert_eq!(authored.len(), plain.len() + name.len());
    let inverse = apply(
        &authored,
        &request(json!({
            "target":{"index":0},"personalization":{"op":"Clear"}
        })),
        &tree,
    );
    assert!(inverse == plain);
}

fn fixture(path: &str) -> Vec<u8> {
    fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(path)).unwrap()
}

fn read(bytes: &[u8], tree: &HuffmanTree) -> PlayerItemStream {
    let stream = PlayerItemStream::read(bytes, tree).unwrap();
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    stream
}

fn index(stream: &PlayerItemStream) -> usize {
    stream
        .items
        .iter()
        .position(|item| item.code.trim() == "brs" && item.header.id == Some(NATIVE_ID))
        .unwrap()
}

fn request(item: Value) -> SaveMutationDto {
    serde_json::from_value(json!({"items":[item]})).unwrap()
}

fn apply(bytes: &[u8], dto: &SaveMutationDto, tree: &HuffmanTree) -> Vec<u8> {
    let contract = SaveMutationValidator::validate(dto, bytes, tree).unwrap();
    SaveMutationPipeline::execute(bytes, &contract, tree).unwrap()
}

fn boundary_byte(bits: u64) -> usize {
    assert!(bits.is_multiple_of(8));
    (bits / 8) as usize
}

fn assert_integrity(bytes: &[u8]) {
    let header = Save::from_bytes(bytes).unwrap().header;
    assert_eq!(header.file_size as usize, bytes.len());
    assert_eq!(header.checksum, recalculate_checksum(bytes).unwrap());
}
