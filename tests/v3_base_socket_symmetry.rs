use d2r_core::domain::contracts::{
    BatchItemContract, ItemBoundaryValidator, ItemContractError, ItemTarget, ItemWireDto,
};
use d2r_core::domain::item::builder::AffixRoll;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{HuffmanTree, Item, ItemBuilder};
use d2r_core::engine::validation::check_socket_legitimacy;
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy, manufacture_v3_item,
};
use d2r_core::projection::{EditorSession, UiIntent};
use d2r_core::save::{
    rebuild_item_section, try_apply_batch_item_mutation, try_apply_item_mutation,
};
use d2r_macros::{invariant_test, settled_contract_test};

const SAVE: &[u8] =
    include_bytes!("fixtures/savegames/gameplay/normal/act3/TESTDRUID_Q6_JerhynMeshifTalked.d2s");
const WAND: usize = 39;
const BUCKLER: usize = 40;

fn parse(bytes: &[u8], tree: &HuffmanTree) -> Vec<Item> {
    let header = d2r_core::save::Save::from_bytes(bytes).unwrap().header;
    assert_eq!(header.file_size as usize, bytes.len());
    assert_eq!(
        header.checksum,
        d2r_core::save::recalculate_checksum(bytes).unwrap()
    );
    let parsed = PlayerItemStream::read(bytes, tree).unwrap();
    assert_eq!(parsed.dialect, ItemStreamDialect::D2rV3);
    parsed.items
}

fn socket_request(index: usize, sockets: u8) -> ItemWireDto {
    ItemWireDto {
        target: ItemTarget::by_index(index),
        sockets: Some(sockets),
        ..Default::default()
    }
}

fn assert_socket_one(item: &Item) {
    assert_eq!(item.sockets, Some(1));
    assert!(item.header.is_socketed);
    assert_eq!(item.num_socketed_items, 0);
    assert!(item.socketed_items.is_empty());
    assert!(check_socket_legitimacy(item).is_empty());
}

fn bits(bytes: &[u8], item: &Item) -> Vec<bool> {
    (item.range.start..item.range.end)
        .map(|pos| (bytes[(pos / 8) as usize] & (1 << (pos % 8))) != 0)
        .collect()
}

#[invariant_test]
fn native_wand_single_edit_uses_its_base_cap_and_is_byte_reversible() {
    let tree = HuffmanTree::new();
    let old = parse(SAVE, &tree);
    let target = &old[WAND];
    assert_eq!(target.code.trim(), "wnd");
    assert_eq!(target.header.id, Some(760_168_070));
    assert_eq!((target.range.start, target.range.end), (12976, 13288));
    assert_eq!(target.sockets, None);
    let too_many = socket_request(WAND, 2);
    assert!(matches!(
        ItemBoundaryValidator::validate(&too_many, Some(target)),
        Err(ItemContractError::FieldViolations(errors)) if errors["item.sockets"][0].code == "invalid_range"
    ));
    let unconstrained = ItemBoundaryValidator::validate(&too_many, None).unwrap();
    assert!(matches!(
        try_apply_item_mutation(SAVE, &unconstrained, &tree),
        Err(ItemContractError::FieldViolations(errors)) if errors["item.sockets"][0].code == "invalid_range"
    ));

    let valid = ItemBoundaryValidator::validate(&socket_request(WAND, 1), Some(target)).unwrap();
    let edited = try_apply_item_mutation(SAVE, &valid, &tree).unwrap();
    let new = parse(&edited, &tree);
    assert_eq!(new.len(), old.len());
    assert_eq!(new[WAND].header.id, target.header.id);
    assert_socket_one(&new[WAND]);
    let properties = |item: &Item| {
        item.properties
            .iter()
            .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
            .collect::<Vec<_>>()
    };
    assert_eq!(properties(&new[WAND]), properties(target));
    for (index, (before, after)) in old.iter().zip(&new).enumerate() {
        if index != WAND {
            assert_eq!(bits(SAVE, before), bits(&edited, after), "item {index}");
        }
    }
    let baseline_tail = old.last().unwrap().range.end as usize / 8;
    let edited_tail = new.last().unwrap().range.end as usize / 8;
    assert_eq!(&SAVE[baseline_tail..], &edited[edited_tail..]);
    let inverse =
        ItemBoundaryValidator::validate(&socket_request(WAND, 0), Some(&new[WAND])).unwrap();
    assert_eq!(
        try_apply_item_mutation(&edited, &inverse, &tree).unwrap(),
        SAVE
    );
}

#[invariant_test]
fn native_forge_limit_and_reparsed_capacity_match_the_save_editor() {
    let mut session = EditorSession::from_bytes(SAVE, "native-wand.d2s").unwrap();
    let card = session
        .project_after_intent()
        .items
        .into_iter()
        .find(|card| card.index == WAND as i32)
        .unwrap();
    assert_eq!(card.code, "wnd");
    let rejected = session.apply_intent(UiIntent::SetItemSockets {
        item_index: card.index,
        sockets: 2,
    });
    assert!(!rejected.ok, "Forge admitted more than the Wand base cap");
    assert_eq!(rejected.rejection.unwrap().raw_code, "sockets_out_of_range");
    assert_eq!(session.to_save_bytes().unwrap(), SAVE);
    assert_eq!(card.max_sockets, 1);
    let applied = session.apply_intent(UiIntent::SetItemSockets {
        item_index: card.index,
        sockets: 1,
    });
    assert!(applied.ok, "{:?}", applied.rejection);
    let edited = session.to_save_bytes().unwrap();
    let tree = HuffmanTree::new();
    let parsed = parse(&edited, &tree);
    assert_socket_one(&parsed[WAND]);
    let old = parse(SAVE, &tree);
    let contract =
        ItemBoundaryValidator::validate(&socket_request(WAND, 1), Some(&old[WAND])).unwrap();
    let save_edit = try_apply_item_mutation(SAVE, &contract, &tree).unwrap();
    assert_eq!(
        bits(&edited, &parsed[WAND]),
        bits(&save_edit, &parse(&save_edit, &tree)[WAND])
    );
    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert_eq!(session.to_save_bytes().unwrap(), SAVE);
}

#[settled_contract_test]
fn batch_clamps_to_native_wand_and_buckler_caps_and_keeps_existing_sockets() {
    let tree = HuffmanTree::new();
    let old = parse(SAVE, &tree);
    let existing = &old[32];
    assert_eq!(existing.code.trim(), "bsd");
    assert_socket_one(existing);
    let selected = [old[WAND].clone(), old[BUCKLER].clone(), existing.clone()];
    let baseline = rebuild_item_section(SAVE, &selected, &tree, false).unwrap();
    let action = BatchItemContract {
        socket_all: Some(6),
        ..Default::default()
    };
    let changed = try_apply_batch_item_mutation(&baseline, &action, &tree).unwrap();
    let changed_items = parse(&changed, &tree);
    assert_eq!(changed_items.len(), 3);
    assert_eq!(
        changed_items
            .iter()
            .map(|i| i.code.trim())
            .collect::<Vec<_>>(),
        ["wnd", "buc", "bsd"]
    );
    assert_socket_one(&changed_items[0]);
    assert_socket_one(&changed_items[1]);
    assert_eq!(
        bits(&baseline, &parse(&baseline, &tree)[2]),
        bits(&changed, &changed_items[2])
    );
    assert_eq!(
        try_apply_batch_item_mutation(&changed, &action, &tree).unwrap(),
        changed
    );
}

#[settled_contract_test]
fn hand_axe_manufacture_and_runeword_use_the_same_base_cap() {
    let mut spec = ManufactureItemSpec {
        code: "hax".into(),
        kind: ManufactureKind::ManufactureNormal,
        roll: ManufactureRollPolicy::RollMaximum,
        item_level: Some(85),
        quantity: None,
        ethereal: false,
        sockets: Some(3),
        staffmods: Vec::new(),
        automagic_row_id: None,
        graphics: None,
    };
    let invalid = manufacture_v3_item(&spec, 50)
        .err()
        .expect("hand axe cap is two");
    assert_eq!(invalid.raw_code, "sockets_out_of_range");
    spec.sockets = Some(2);
    let valid = manufacture_v3_item(&spec, 50).unwrap();
    assert_eq!(valid.sockets, Some(2));
    assert!(check_socket_legitimacy(&valid).is_empty());
    spec.sockets = None;
    let plain = manufacture_v3_item(&spec, 50).unwrap();
    let invalid = ItemBuilder::with_item(plain)
        .generated_runeword_template(170, 27361, &AffixRoll::Minimum)
        .err()
        .expect("three-rune Hustle does not fit on a hand axe");
    assert_eq!(invalid.code, "runeword_socket_capacity");
    let mut invalid = valid;
    invalid.sockets = Some(3);
    assert!(
        check_socket_legitimacy(&invalid)
            .iter()
            .any(|warning| warning.contains("exceeds max 2"))
    );
}

#[invariant_test]
fn batch_socket_all_bounds_zero_noop_and_idempotent_witness() {
    use d2r_core::domain::contracts::{
        BatchItemWireDto, SaveMutationDto, SaveMutationPipeline, SaveMutationValidator,
    };

    let tree = HuffmanTree::new();

    // 1. Both SaveMutationValidator and direct executor reject socket_all > 6.
    let invalid_dto = SaveMutationDto {
        batch_items: Some(BatchItemWireDto {
            socket_all: Some(7),
            ..Default::default()
        }),
        ..Default::default()
    };
    let err = SaveMutationValidator::validate(&invalid_dto, SAVE, &tree)
        .expect_err("socket_all=7 must fail validation");
    assert_eq!(err.code, 422);
    assert_eq!(
        err.errors["batch_items.socket_all"][0].code,
        "invalid_range"
    );

    let direct_err = try_apply_batch_item_mutation(
        SAVE,
        &BatchItemContract {
            socket_all: Some(7),
            ..Default::default()
        },
        &tree,
    )
    .expect_err("direct executor must also reject socket_all=7");
    assert!(matches!(direct_err, ItemContractError::FieldViolations(_)));

    // 2. socket_all=0 is a whole-save 0-diff no-op.
    let zero_dto = SaveMutationDto {
        batch_items: Some(BatchItemWireDto {
            socket_all: Some(0),
            ..Default::default()
        }),
        ..Default::default()
    };
    let zero_contract = SaveMutationValidator::validate(&zero_dto, SAVE, &tree)
        .expect("socket_all=0 must validate");
    let zero_out = SaveMutationPipeline::execute(SAVE, &zero_contract, &tree)
        .expect("socket_all=0 must apply");
    assert_eq!(
        zero_out, SAVE,
        "socket_all=0 must preserve whole-save bytes 0-diff"
    );

    // 3. socket_all=6 preserves non-item prefix, stays idempotent on replay, and emits witness.
    let six_dto = SaveMutationDto {
        batch_items: Some(BatchItemWireDto {
            socket_all: Some(6),
            ..Default::default()
        }),
        ..Default::default()
    };
    let contract_first =
        SaveMutationValidator::validate(&six_dto, SAVE, &tree).expect("socket_all=6 must validate");
    let first =
        SaveMutationPipeline::execute(SAVE, &contract_first, &tree).expect("socket_all=6 execute");
    let m_orig = d2r_core::save::map_core_sections(SAVE).expect("map orig sections");
    let m_first = d2r_core::save::map_core_sections(&first).expect("map first sections");
    assert_eq!(
        SAVE[16..m_orig.jm_positions[0]],
        first[16..m_first.jm_positions[0]],
        "non-item prefix must stay byte-exact after socket_all=6"
    );

    let contract_second = SaveMutationValidator::validate(&six_dto, &first, &tree)
        .expect("replaying socket_all=6 must validate");
    let second = SaveMutationPipeline::execute(&first, &contract_second, &tree)
        .expect("replaying socket_all=6 execute");
    assert_eq!(
        second, first,
        "repeating socket_all=6 must be idempotent 0-diff"
    );

    if let Ok(witness_dir) = std::env::var("D2R_CYCLE170_WITNESS_DIR") {
        let dir = std::path::Path::new(&witness_dir);
        std::fs::create_dir_all(dir).expect("create witness dir");
        std::fs::write(dir.join("01_batch_socket_all_symmetry.d2s"), &first)
            .expect("write Cycle 170 witness save");
    }
}
