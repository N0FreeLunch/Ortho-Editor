use d2r_core::domain::contracts::{
    ItemMutationContract, ItemStatOpWireDto, ItemTarget, ItemWireDto, NumericOp, SaveMutationDto,
    SaveMutationPipeline, SaveMutationValidator, ValidationErrorResponse,
};
use d2r_core::domain::item::Item;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::engine::validation::check_ethereal_legitimacy;
use d2r_core::item::HuffmanTree;
use d2r_core::projection::{EditorSession, UiIntent};
use d2r_core::save::try_apply_item_mutation;
use d2r_macros::{invariant_test, settled_contract_test};

const CAP_SAVE: &[u8] = include_bytes!(
    "fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_BloodRavenKilled_PreKashya.d2s"
);
const PIKE_SAVE: &[u8] =
    include_bytes!("fixtures/savegames/gameplay/normal/act5/TESTDRUID_Start_NightmareEntered.d2s");
const BOOTS_SAVE: &[u8] =
    include_bytes!("fixtures/savegames/beta/amazon_v105_slice2_equipment.d2s");
const CAP: usize = 11;

fn read(bytes: &[u8], tree: &HuffmanTree) -> Vec<Item> {
    let decoded = PlayerItemStream::read(bytes, tree).unwrap();
    assert_eq!(decoded.dialect, ItemStreamDialect::D2rV3);
    decoded.items
}

fn apply(
    bytes: &[u8],
    tree: &HuffmanTree,
    items: Vec<ItemWireDto>,
) -> Result<Vec<u8>, ValidationErrorResponse> {
    let dto = SaveMutationDto {
        items,
        ..Default::default()
    };
    let contract = SaveMutationValidator::validate(&dto, bytes, tree)?;
    SaveMutationPipeline::execute(bytes, &contract, tree)
}

fn toggle(index: usize, enabled: bool) -> ItemWireDto {
    ItemWireDto {
        target: ItemTarget::by_index(index),
        is_ethereal: Some(enabled),
        ..Default::default()
    }
}

fn span(bytes: &[u8], item: &Item) -> Vec<bool> {
    (item.range.start..item.range.end)
        .map(|bit| bytes[bit as usize / 8] & (1 << (bit % 8)) != 0)
        .collect()
}

fn assert_fields(
    item: &Item,
    code: &str,
    ethereal: bool,
    defense: Option<u32>,
    current: u32,
    maximum: u32,
) {
    assert_eq!(item.code.trim(), code);
    assert_eq!(
        (item.is_ethereal, item.header.is_ethereal),
        (ethereal, ethereal)
    );
    assert_eq!((item.defense, item.body.defense), (defense, defense));
    assert_eq!(
        (item.current_durability, item.body.current_durability),
        (Some(current), Some(current))
    );
    assert_eq!(
        (item.max_durability, item.body.max_durability),
        (Some(maximum), Some(maximum))
    );
}

#[invariant_test]
fn flag_only_cap_edit_matches_explicit_fields_and_reverses() {
    let tree = HuffmanTree::new();
    let source = read(CAP_SAVE, &tree);
    assert_eq!(
        (source[CAP].range.start, source[CAP].range.end),
        (8592, 8760)
    );
    assert_fields(&source[CAP], "cap", false, Some(5), 11, 12);

    let edited = apply(CAP_SAVE, &tree, vec![toggle(CAP, true)]).unwrap();
    let same = apply(
        CAP_SAVE,
        &tree,
        vec![ItemWireDto {
            defense: Some(NumericOp::Set(7)),
            durability: Some(NumericOp::Set(6)),
            max_durability: Some(NumericOp::Set(7)),
            ..toggle(CAP, true)
        }],
    )
    .unwrap();
    assert_eq!(edited, same);
    let direct = try_apply_item_mutation(
        CAP_SAVE,
        &ItemMutationContract {
            target: ItemTarget::by_index(CAP),
            is_ethereal: Some(true),
            ..Default::default()
        },
        &tree,
    )
    .unwrap();
    assert_eq!(edited, direct);
    let reloaded = read(&edited, &tree);
    assert_fields(&reloaded[CAP], "cap", true, Some(7), 6, 7);
    assert!(check_ethereal_legitimacy(&reloaded[CAP]).is_empty());
    assert_eq!(reloaded.len(), source.len());
    for (index, (before, after)) in source.iter().zip(&reloaded).enumerate() {
        assert_eq!(before.range, after.range);
        if index != CAP {
            assert_eq!(span(CAP_SAVE, before), span(&edited, after));
        }
    }
    assert_eq!(
        apply(&edited, &tree, vec![toggle(CAP, true)]).unwrap(),
        edited
    );
    assert_eq!(
        apply(&edited, &tree, vec![toggle(CAP, false)]).unwrap(),
        CAP_SAVE
    );
    assert_eq!(
        apply(CAP_SAVE, &tree, vec![toggle(CAP, true), toggle(CAP, false)]).unwrap(),
        CAP_SAVE
    );

    if let Some(directory) = std::env::var_os("ORTHO_ETHEREAL_EDIT_PROOF_DIR") {
        use std::io::Write;
        let path = std::path::PathBuf::from(directory).join("ethereal-cap.d2s");
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .unwrap()
            .write_all(&edited)
            .unwrap();
    }
}

#[invariant_test]
fn real_weapon_and_superior_armor_preserve_wear_across_a_toggle() {
    let tree = HuffmanTree::new();
    let plain = apply(PIKE_SAVE, &tree, vec![toggle(18, false)]).unwrap();
    assert_fields(&read(&plain, &tree)[18], "pik", false, None, 25, 25);
    assert_eq!(
        apply(&plain, &tree, vec![toggle(18, true)]).unwrap(),
        PIKE_SAVE
    );

    let with_modifier = |percent| {
        vec![ItemStatOpWireDto {
            stat_id: 75,
            op: NumericOp::Set(percent),
        }]
    };
    let boots = read(BOOTS_SAVE, &tree);
    assert_fields(&boots[7], "lbt", false, Some(4), 13, 12);
    let edited = apply(
        BOOTS_SAVE,
        &tree,
        vec![ItemWireDto {
            stats: with_modifier(100),
            ..toggle(7, true)
        }],
    )
    .unwrap();
    let parsed = read(&edited, &tree);
    assert_fields(&parsed[7], "lbt", true, Some(6), 14, 7);
    assert!(
        parsed[7]
            .properties
            .iter()
            .any(|p| p.stat_id == 75 && p.value == 100)
    );
    let inverse = apply(
        &edited,
        &tree,
        vec![ItemWireDto {
            stats: with_modifier(14),
            ..toggle(7, false)
        }],
    )
    .unwrap();
    assert_eq!(inverse, BOOTS_SAVE);
}

#[settled_contract_test]
fn ambiguous_reverse_defense_and_unrepresentable_wear_require_explicit_fields() {
    let tree = HuffmanTree::new();
    let unusual = apply(
        CAP_SAVE,
        &tree,
        vec![ItemWireDto {
            defense: Some(NumericOp::Set(8)),
            ..toggle(CAP, true)
        }],
    )
    .unwrap();
    let error = apply(&unusual, &tree, vec![toggle(CAP, false)]).unwrap_err();
    assert_eq!(error.errors["item.defense"][0].code, "ethereal_transition");
    let inverse = apply(
        &unusual,
        &tree,
        vec![ItemWireDto {
            defense: Some(NumericOp::Set(5)),
            durability: Some(NumericOp::Set(11)),
            ..toggle(CAP, false)
        }],
    )
    .unwrap();
    assert_eq!(inverse, CAP_SAVE);

    let worn = apply(
        CAP_SAVE,
        &tree,
        vec![ItemWireDto {
            target: ItemTarget::by_index(CAP),
            durability: Some(NumericOp::Set(1)),
            ..Default::default()
        }],
    )
    .unwrap();
    let error = apply(&worn, &tree, vec![toggle(CAP, true)]).unwrap_err();
    assert_eq!(
        error.errors["item.durability"][0].code,
        "ethereal_transition"
    );
}

#[invariant_test]
fn forge_draft_shares_the_save_transition_and_keeps_rejected_edits_atomic() {
    let tree = HuffmanTree::new();
    let expected = apply(CAP_SAVE, &tree, vec![toggle(CAP, true)]).unwrap();
    let mut forge = EditorSession::from_bytes(CAP_SAVE, "ethereal-edit").unwrap();
    let item_index = CAP as i32;
    assert!(
        forge
            .apply_intent(UiIntent::OpenItemForgeDraft { item_index })
            .ok
    );
    let invalid = forge.apply_intent(UiIntent::MutateItemBase {
        item_index,
        defense: Some(8),
        current_durability: None,
        max_durability: None,
        quantity: Some(1),
        is_ethereal: Some(true),
    });
    assert!(!invalid.ok);
    let draft = invalid.session.unwrap().active_item_draft.unwrap();
    assert!(!draft.dirty);
    assert_eq!(draft.card.defense, Some(5));
    assert!(!draft.card.is_ethereal);

    let toggle = |enabled| UiIntent::MutateItemBase {
        item_index,
        defense: None,
        current_durability: None,
        max_durability: None,
        quantity: None,
        is_ethereal: Some(enabled),
    };
    let updated = forge.apply_intent(toggle(true));
    assert!(updated.ok, "{:?}", updated.rejection);
    assert!(forge.apply_intent(UiIntent::ApplyItemForgeDraft).ok);
    assert_eq!(forge.to_save_bytes().unwrap(), expected);
    assert!(forge.apply_intent(toggle(false)).ok);
    assert_eq!(forge.to_save_bytes().unwrap(), CAP_SAVE);
}
