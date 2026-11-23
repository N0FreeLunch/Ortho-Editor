use d2r_core::domain::contracts::{
    ItemMutationContract, ItemStatOpWireDto, ItemTarget, ItemWireDto, NumericOp, SaveMutationDto,
    SaveMutationPipeline, SaveMutationValidator, ValidationErrorResponse,
};
use d2r_core::domain::item::builder::{AffixChoice, AffixRoll};
use d2r_core::domain::item::entity::D2rV3AuxiliaryData;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{Item, ItemBuilder, ItemEditorExt, ItemHeader, ItemQuality};
use d2r_core::item::HuffmanTree;
use d2r_core::projection::{EditorSession, UiIntent};
use d2r_core::save::{rebuild_item_section, try_apply_item_mutation};
use d2r_macros::{invariant_test, settled_contract_test};

const SOURCE: &[u8] = include_bytes!(
    "fixtures/savegames/gameplay/items/verified_passed/NEC_ITEM_Unique_Deathbit_9tk.d2s"
);

fn request(quantity: Option<NumericOp<u32>>, extra: Option<i32>) -> ItemWireDto {
    ItemWireDto {
        target: ItemTarget::by_index(0),
        quantity,
        stats: extra
            .map(|value| ItemStatOpWireDto::new(254, NumericOp::Set(value)))
            .into_iter()
            .collect(),
        ..Default::default()
    }
}

fn apply(
    bytes: &[u8],
    item: ItemWireDto,
    tree: &HuffmanTree,
) -> Result<Vec<u8>, ValidationErrorResponse> {
    let dto = SaveMutationDto {
        items: vec![item],
        ..Default::default()
    };
    let contract = SaveMutationValidator::validate(&dto, bytes, tree)?;
    SaveMutationPipeline::execute(bytes, &contract, tree)
}

fn read(bytes: &[u8], tree: &HuffmanTree) -> Item {
    let stream = PlayerItemStream::read(bytes, tree).unwrap();
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    let [item] = stream
        .items
        .try_into()
        .expect("Expected one native-shaped stack");
    item
}

fn assert_limit(error: ValidationErrorResponse, limit: u64) {
    assert_eq!(error.code, 422);
    let violation = &error.errors["items[0].quantity"][0];
    assert_eq!(violation.code, "invalid_range");
    assert_eq!(violation.constraint.as_ref().unwrap().max, Some(limit));
}

fn write_proof(name: &str, bytes: &[u8]) {
    if let Some(directory) = std::env::var_os("ORTHO_CAPACITY_PROOF_DIR") {
        use std::io::Write;
        let path = std::path::PathBuf::from(directory).join(name);
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .unwrap()
            .write_all(bytes)
            .unwrap();
    }
}

#[invariant_test]
fn deathbit_native_edits_respect_base_limit_and_reverse() {
    let tree = HuffmanTree::new();
    let request_value = |value| request(Some(NumericOp::Set(value)), None);
    let source = read(SOURCE, &tree);
    assert_eq!(source.quantity, Some(240));
    assert!(
        source
            .properties
            .iter()
            .any(|p| p.stat_id == 253 && p.value == 25)
    );
    assert_limit(apply(SOURCE, request_value(241), &tree).unwrap_err(), 240);
    assert_limit(
        apply(SOURCE, request(Some(NumericOp::Add(1)), None), &tree).unwrap_err(),
        240,
    );
    let bypass = ItemMutationContract {
        target: ItemTarget::by_index(0),
        quantity: Some(241),
        ..Default::default()
    };
    assert!(try_apply_item_mutation(SOURCE, &bypass, &tree).is_err());

    let edited = apply(SOURCE, request_value(239), &tree).unwrap();
    assert_eq!(read(&edited, &tree).quantity, Some(239));
    assert_eq!(apply(&edited, request_value(239), &tree).unwrap(), edited);
    assert_eq!(apply(&edited, request_value(240), &tree).unwrap(), SOURCE);
    assert_eq!(
        (0..SOURCE.len())
            .flat_map(|n| (0..8).map(move |bit| (n, bit)))
            .filter_map(|(n, bit)| (!((12..16).contains(&n))
                && (SOURCE[n] ^ edited[n]) & (1 << bit) != 0)
                .then_some(n * 8 + bit))
            .collect::<Vec<_>>(),
        (7406..7411).collect::<Vec<_>>()
    );
    write_proof("deathbit-239.d2s", &edited);
}

#[settled_contract_test]
fn capacity_and_quantity_use_the_same_resulting_item() {
    let tree = HuffmanTree::new();
    let set = |n| Some(NumericOp::Set(n));
    let extended = apply(SOURCE, request(set(260), Some(20)), &tree).unwrap();
    let loaded = read(&extended, &tree);
    assert_eq!(loaded.quantity, Some(260));
    assert!(
        loaded
            .properties
            .iter()
            .any(|p| p.stat_id == 254 && p.param == 0 && p.value == 20)
    );
    assert_eq!(loaded.current_durability, Some(5));
    assert_eq!(loaded.max_durability, Some(6));
    assert_limit(
        apply(&extended, request(set(261), None), &tree).unwrap_err(),
        260,
    );
    assert_limit(
        apply(&extended, request(None, Some(10)), &tree).unwrap_err(),
        250,
    );
    let bypass = ItemMutationContract {
        target: ItemTarget::by_index(0),
        stats: vec![(254, 10)],
        ..Default::default()
    };
    assert!(try_apply_item_mutation(&extended, &bypass, &tree).is_err());
    let reduced = apply(&extended, request(set(250), Some(10)), &tree).unwrap();
    assert_eq!(read(&reduced, &tree).quantity, Some(250));
    assert_eq!(
        apply(&reduced, request(set(260), Some(20)), &tree).unwrap(),
        extended
    );
    write_proof("deathbit-extra-stack-control.d2s", &extended);
}

#[settled_contract_test]
fn existing_overstacks_can_be_repaired_and_concealed_capacity_is_not_assumed() {
    let tree = HuffmanTree::new();
    let mut overstack = read(SOURCE, &tree);
    overstack.edit().set_quantity(241);
    let unchecked_control = rebuild_item_section(SOURCE, &[overstack], &tree, false).unwrap();
    assert_eq!(
        apply(
            &unchecked_control,
            request(Some(NumericOp::Set(240)), None),
            &tree
        )
        .unwrap(),
        SOURCE
    );

    let extended = apply(SOURCE, request(Some(NumericOp::Set(260)), Some(20)), &tree).unwrap();
    let hidden = apply(
        &extended,
        ItemWireDto {
            target: ItemTarget::by_index(0),
            is_identified: Some(false),
            ..Default::default()
        },
        &tree,
    )
    .unwrap();
    let concealed = read(&hidden, &tree);
    assert!(!concealed.header.is_identified && concealed.properties.is_empty());
    let error = apply(&hidden, request(Some(NumericOp::Set(259)), None), &tree).unwrap_err();
    assert_eq!(
        error.errors["items[0].quantity"][0].code,
        "unresolved_stack_capacity"
    );
}

#[invariant_test]
fn forge_quantity_rejection_keeps_draft_and_zero_roundtrips() {
    let tree = HuffmanTree::new();
    let mut forge = EditorSession::from_bytes(SOURCE, "deathbit.d2s").unwrap();
    assert!(
        forge
            .apply_intent(UiIntent::OpenItemForgeDraft { item_index: 0 })
            .ok
    );
    let bad = forge.apply_intent(forge_quantity(241));
    assert!(!bad.ok);
    assert_eq!(bad.rejection.unwrap().raw_code, "quantity_out_of_range");
    let draft = forge.project().active_item_draft.unwrap();
    assert!(!draft.dirty);
    assert_eq!(draft.card.quantity, Some(240));
    assert!(forge.apply_intent(forge_quantity(0)).ok);
    assert!(forge.apply_intent(UiIntent::ApplyItemForgeDraft).ok);
    let saved = forge.to_save_bytes().unwrap();
    let restored = read(&saved, &tree);
    assert!(
        restored
            .body
            .d2r_v3_auxiliary
            .as_ref()
            .unwrap()
            .has_quantity
    );
    assert_eq!(restored.quantity, Some(0));
    assert!(forge.apply_intent(forge_quantity(240)).ok);
    assert_eq!(forge.to_save_bytes().unwrap(), SOURCE);
}

fn forge_quantity(quantity: i32) -> UiIntent {
    UiIntent::MutateItemBase {
        item_index: 0,
        defense: None,
        current_durability: None,
        max_durability: None,
        quantity: Some(quantity),
        is_ethereal: None,
    }
}

#[invariant_test]
fn forge_validates_resulting_capacity_before_recording_an_edit() {
    let tree = HuffmanTree::new();
    let extended = apply(SOURCE, request(Some(NumericOp::Set(260)), Some(20)), &tree).unwrap();
    let mut forge = EditorSession::from_bytes(&extended, "deathbit-extra-stack").unwrap();
    let reduce = || UiIntent::MutateItemProperty {
        item_index: 0,
        stat_id: 254,
        delta: -10,
    };
    let remove = || UiIntent::RemoveItemProperty {
        item_index: 0,
        stat_id: 254,
    };
    let add = || UiIntent::AddItemProperty {
        item_index: 0,
        stat_id: 254,
        param: 0,
        value: 20,
    };

    let rejected = forge.apply_intent(reduce());
    assert!(
        !rejected.ok,
        "a direct bonus reduction must reject a stranded stack"
    );
    assert_eq!(
        rejected.rejection.unwrap().raw_code,
        "quantity_out_of_range"
    );
    assert_eq!(forge.to_save_bytes().unwrap(), extended);

    assert!(
        forge
            .apply_intent(UiIntent::OpenItemForgeDraft { item_index: 0 })
            .ok
    );
    let before = forge.project().active_item_draft.unwrap();
    for edit in [reduce(), remove()] {
        let rejected = forge.apply_intent(edit);
        assert!(
            !rejected.ok,
            "an invalid capacity change must preserve the draft"
        );
        assert_eq!(
            rejected.rejection.unwrap().raw_code,
            "quantity_out_of_range"
        );
        assert_eq!(forge.project().active_item_draft.unwrap(), before);
    }

    assert!(forge.apply_intent(forge_quantity(250)).ok);
    assert!(forge.apply_intent(reduce()).ok);
    assert!(forge.apply_intent(UiIntent::ApplyItemForgeDraft).ok);
    let reduced = forge.to_save_bytes().unwrap();
    let item = read(&reduced, &tree);
    assert_eq!(item.quantity, Some(250));
    assert_eq!(
        item.properties
            .iter()
            .find(|p| p.stat_id == 254)
            .unwrap()
            .value,
        10
    );
    write_proof("deathbit-forge-reduced.d2s", &reduced);

    assert!(forge.apply_intent(forge_quantity(240)).ok);
    assert!(forge.apply_intent(remove()).ok);
    assert_eq!(forge.to_save_bytes().unwrap(), SOURCE);
    assert!(forge.apply_intent(add()).ok);
    assert!(forge.apply_intent(forge_quantity(260)).ok);
    assert_eq!(forge.to_save_bytes().unwrap(), extended);
}

#[invariant_test]
fn source_generated_magic_prefix_supplies_editable_stack_capacity() {
    let tree = HuffmanTree::new();
    let created = ItemBuilder::new()
        .header(ItemHeader {
            flags: 0x0080_0010,
            is_identified: true,
            ..Default::default()
        })
        .code("9tk ")
        .version(101)
        .identity(12345, 55)
        .placement(0, 0, 0, 0, 4)
        .quality(ItemQuality::Normal)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(5),
            ..Default::default()
        })
        .generated_base_physical(None, Some(5))
        .unwrap()
        .generated_magic_affixes(Some(AffixChoice::new(592, AffixRoll::Minimum)), None)
        .unwrap()
        .build();
    assert!(created.bits.is_empty() && created.segments.is_empty());
    let empty = rebuild_item_section(SOURCE, &[], &tree, false).unwrap();
    let inserted = rebuild_item_section(&empty, &[created], &tree, false).unwrap();
    let item = read(&inserted, &tree);
    assert_eq!(item.magic_prefix, Some(592));
    assert_eq!(item.quantity, Some(240));
    assert!(
        item.properties
            .iter()
            .any(|p| p.stat_id == 254 && p.param == 0 && p.value == 20)
    );

    let set = |value| request(Some(NumericOp::Set(value)), None);
    assert_limit(apply(&inserted, set(261), &tree).unwrap_err(), 260);
    let topped_up = apply(&inserted, set(260), &tree).unwrap();
    let updated_item = read(&topped_up, &tree);
    assert_eq!(updated_item.quantity, Some(260));
    assert_eq!(updated_item.magic_prefix, item.magic_prefix);
    assert_eq!(
        updated_item
            .properties
            .iter()
            .map(|p| (p.stat_id, p.param, p.value))
            .collect::<Vec<_>>(),
        item.properties
            .iter()
            .map(|p| (p.stat_id, p.param, p.value))
            .collect::<Vec<_>>()
    );
    assert_eq!(apply(&topped_up, set(240), &tree).unwrap(), inserted);
    assert_eq!(
        rebuild_item_section(&topped_up, &[], &tree, false).unwrap(),
        empty
    );
    write_proof("magic-compact-prefix-260.d2s", &topped_up);
}
