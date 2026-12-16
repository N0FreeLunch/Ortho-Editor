use d2r_core::domain::item::stream::PlayerItemStream;
use d2r_core::item::HuffmanTree;
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy,
};
use d2r_core::projection::{
    ContainerKind, EditorSession, ItemPropertyView, SessionEnvelope, ShopSpawnTarget, UiIntent,
};
use d2r_macros::{invariant_test, settled_contract_test};

const SAVE: &[u8] =
    include_bytes!("fixtures/savegames/gameplay/normal/act3/TESTASSASSIN_Act3_ColdMercLvl21.d2s");
const MAXIMUM_MANA: i32 = 9;

fn new_session() -> EditorSession {
    EditorSession::from_bytes(SAVE, "forge-range-identity.d2s").unwrap()
}

fn success(result: SessionEnvelope) {
    assert!(result.ok, "{:?}", result.rejection);
}

fn assert_rejection(result: SessionEnvelope, code: &str) {
    assert!(!result.ok);
    assert_eq!(result.rejection.unwrap().raw_code, code);
}

fn spawn_cap(session: &mut EditorSession, target_container: ShopSpawnTarget) -> i32 {
    let mfg = session.apply_intent(UiIntent::ManufactureItem {
        spec: ManufactureItemSpec {
            code: "cap".into(),
            kind: ManufactureKind::ManufactureMagic {
                prefix_id: Some(304),
                suffix_id: None,
            },
            roll: ManufactureRollPolicy::RollMaximum,
            item_level: Some(85),
            quantity: None,
            ethereal: false,
            sockets: None,
            staffmods: Vec::new(),
            automagic_row_id: None,
            graphics: None,
        },
        target_container,
    });
    assert!(mfg.ok, "{:?}", mfg.rejection);
    mfg.session.unwrap().items.last().unwrap().index
}

fn durable_cap(session: &mut EditorSession) -> i32 {
    let index = spawn_cap(session, ShopSpawnTarget::SpawnAuto);
    if session
        .project_after_intent()
        .items
        .iter()
        .any(|card| card.index == index && card.container == ContainerKind::TempInventory)
    {
        success(session.apply_intent(UiIntent::QuickMoveItem {
            item_index: index,
            target_container: ContainerKind::Stash,
        }));
    }
    index
}

fn mana(session: &EditorSession, index: i32) -> ItemPropertyView {
    session
        .project_after_intent()
        .items
        .into_iter()
        .find(|card| card.index == index)
        .unwrap()
        .detailed_properties
        .into_iter()
        .find(|prop| prop.stat_id == MAXIMUM_MANA && prop.affix_max_value.is_some())
        .expect("source-backed maximum mana")
}

fn relax(session: &mut EditorSession, index: i32) {
    success(session.apply_intent(UiIntent::SetAffixRangeStrict {
        item_index: index,
        stat_id: MAXIMUM_MANA,
        param: 0,
        strict: false,
    }));
    assert!(!mana(session, index).affix_range_strict);
}

fn exceed_affix_max(session: &mut EditorSession, index: i32) -> SessionEnvelope {
    let property = mana(session, index);
    session.apply_intent(UiIntent::MutateItemProperty {
        item_index: index,
        stat_id: property.stat_id,
        delta: (property.affix_max_value.unwrap() - property.value) + 1,
    })
}

#[invariant_test]
fn deleting_relaxed_item_keeps_successor_strict_through_undo_and_redo() {
    let mut session = new_session();
    let first = durable_cap(&mut session);
    let second = durable_cap(&mut session);
    assert_eq!(second, first + 1);
    let before = session.to_save_bytes().unwrap();
    relax(&mut session, first);
    assert_eq!(session.to_save_bytes().unwrap(), before);

    success(session.apply_intent(UiIntent::DeleteItem { item_index: first }));
    assert!(mana(&session, first).affix_range_strict);
    assert_rejection(
        exceed_affix_max(&mut session, first),
        "affix_stat_value_out_of_range",
    );
    let deleted = session.to_save_bytes().unwrap();
    success(session.apply_intent(UiIntent::Undo));
    assert!(!mana(&session, first).affix_range_strict);
    assert!(mana(&session, second).affix_range_strict);
    assert_eq!(session.to_save_bytes().unwrap(), before);
    success(session.apply_intent(UiIntent::Redo));
    assert!(mana(&session, first).affix_range_strict);
    assert_eq!(session.to_save_bytes().unwrap(), deleted);

    let fresh = durable_cap(&mut session);
    assert_eq!(fresh, second);
    assert!(mana(&session, fresh).affix_range_strict);
}

#[invariant_test]
fn surviving_override_and_open_draft_follow_their_original_item() {
    let mut session = new_session();
    let preceding = durable_cap(&mut session);
    let target = durable_cap(&mut session);
    relax(&mut session, target);
    success(session.apply_intent(UiIntent::DuplicateItem { item_index: target }));
    let duplicate = target + 1;
    assert!(mana(&session, duplicate).affix_range_strict);

    success(session.apply_intent(UiIntent::OpenItemForgeDraft { item_index: target }));
    success(session.apply_intent(UiIntent::DeleteItem {
        item_index: preceding,
    }));
    let staged = session.project_after_intent().active_item_draft.unwrap();
    assert_eq!(staged.item_index, preceding);
    assert!(!mana(&session, preceding).affix_range_strict);
    assert!(mana(&session, target).affix_range_strict);
    let before = session.to_save_bytes().unwrap();
    let original = mana(&session, preceding);
    success(exceed_affix_max(&mut session, preceding));
    let drafted = session.project_after_intent().active_item_draft.unwrap();
    assert_eq!(drafted.item_index, preceding);
    let drafted_mana = drafted
        .card
        .detailed_properties
        .iter()
        .find(|property| property.stat_id == MAXIMUM_MANA)
        .unwrap();
    assert_eq!(drafted_mana.value, original.affix_max_value.unwrap() + 1);
    assert_eq!(mana(&session, preceding).value, original.value);
    success(session.apply_intent(UiIntent::ApplyItemForgeDraft));

    let exported = session.to_save_bytes().unwrap();
    let tree = HuffmanTree::new();
    let before_items = PlayerItemStream::read(&before, &tree).unwrap().items;
    let after_items = PlayerItemStream::read(&exported, &tree).unwrap().items;
    assert_eq!(before_items.len(), after_items.len());
    // The serialized main list excludes mercenary cards; the two surviving caps are appended here.
    let target_ordinal = before_items.len() - 2;
    for item in &before_items[target_ordinal..] {
        assert_eq!(item.code.trim(), "cap");
        assert_eq!(item.magic_prefix, Some(304));
    }
    for (index, (old, new)) in before_items.iter().zip(&after_items).enumerate() {
        assert_eq!(old.range, new.range);
        let same_bits = (old.range.start..old.range.end).all(|bit| {
            let offset = (bit / 8) as usize;
            let mask = 1 << (bit % 8);
            before[offset] & mask == exported[offset] & mask
        });
        assert_eq!(same_bits, index != target_ordinal, "player item {index}");
    }
    let loaded = EditorSession::from_bytes(&exported, "shifted-forge-draft.d2s").unwrap();
    let target_wire = target_ordinal as i32;
    assert_eq!(mana(&loaded, target_wire).value, drafted_mana.value);
    assert_eq!(mana(&loaded, target_wire + 1).value, original.value);
    assert!(mana(&loaded, target_wire).affix_range_strict);
    success(session.apply_intent(UiIntent::Undo));
    assert_eq!(session.to_save_bytes().unwrap(), before);
    assert!(!mana(&session, preceding).affix_range_strict);
}

#[settled_contract_test]
fn bulk_temp_clear_rebinds_survivors_and_discards_removed_draft() {
    let mut session = new_session();
    let temp = spawn_cap(&mut session, ShopSpawnTarget::SpawnTempInventory);
    let survivor = durable_cap(&mut session);
    relax(&mut session, temp);
    relax(&mut session, survivor);
    success(session.apply_intent(UiIntent::OpenItemForgeDraft { item_index: temp }));
    success(session.apply_intent(UiIntent::ClearTempInventory));
    assert!(session.project_after_intent().active_item_draft.is_none());
    assert!(!mana(&session, temp).affix_range_strict);
    let new_temp = spawn_cap(&mut session, ShopSpawnTarget::SpawnTempInventory);
    assert_eq!(new_temp, survivor);
    assert!(mana(&session, new_temp).affix_range_strict);
}

#[settled_contract_test]
fn invalid_toggle_identity_does_not_change_a_valid_property() {
    let mut session = new_session();
    let index = durable_cap(&mut session);
    let bytes = session.to_save_bytes().unwrap();
    for (item_index, stat_id, param, code) in [
        (index + 1000, MAXIMUM_MANA, 0, "item_not_found"),
        (index, -1, 0, "invalid_affix_range_property"),
        (index, MAXIMUM_MANA, -1, "invalid_affix_range_property"),
    ] {
        assert_rejection(
            session.apply_intent(UiIntent::SetAffixRangeStrict {
                item_index,
                stat_id,
                param,
                strict: false,
            }),
            code,
        );
    }
    assert!(mana(&session, index).affix_range_strict);
    assert_eq!(session.to_save_bytes().unwrap(), bytes);
}
