use d2r_core::domain::item::HuffmanTree;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy, manufacture_v3_item,
};
use d2r_core::projection::{ActionRejection, EditorSession, UiIntent};
use d2r_core::save::rebuild_item_section;
use d2r_macros::invariant_test;

const CARRIER: &[u8] = include_bytes!("fixtures/savegames/retail/amazon_initial.d2s");

fn manufacture(code: &str, kind: ManufactureKind) -> Result<Vec<u8>, ActionRejection> {
    let spec = ManufactureItemSpec {
        code: code.into(),
        kind,
        roll: ManufactureRollPolicy::RollMaximum,
        item_level: Some(50),
        quantity: None,
        ethereal: false,
        sockets: None,
        staffmods: Vec::new(),
        automagic_row_id: None,
        graphics: None,
    };
    manufacture_v3_item(&spec, 7928)
        .map(|item| rebuild_item_section(CARRIER, &[item], &HuffmanTree::new(), false).unwrap())
}

fn rare(suffix_ids: Vec<i32>) -> Result<Vec<u8>, ActionRejection> {
    manufacture(
        "gix",
        ManufactureKind::ManufactureRare {
            prefix_ids: vec![26],
            suffix_ids,
        },
    )
}

fn crafted(suffix_ids: Vec<i32>) -> Result<Vec<u8>, ActionRejection> {
    manufacture(
        "rin",
        ManufactureKind::ManufactureCrafted {
            recipe_id: 80,
            prefix_ids: vec![214],
            suffix_ids,
        },
    )
}

fn edit(
    source: &[u8],
    slot_index: i32,
    affix_id: Option<i32>,
    apply_effects: bool,
) -> (Option<ActionRejection>, Vec<u8>) {
    let mut session = EditorSession::from_bytes(source, "affix-groups.d2s").unwrap();
    let result = session.apply_intent(UiIntent::SetItemAffixSlot {
        item_index: 0,
        slot_index,
        affix_id,
        apply_effects,
    });
    assert_eq!(result.ok, result.rejection.is_none());
    (result.rejection, session.to_save_bytes().unwrap())
}

fn apply(source: &[u8], slot: i32, id: Option<i32>, apply_effects: bool) -> Vec<u8> {
    let (rejection, bytes) = edit(source, slot, id, apply_effects);
    assert!(rejection.is_none(), "{rejection:?}");
    bytes
}

fn assert_duplicate_rejected(source: &[u8], id: i32, apply_effects: bool) {
    let (rejection, bytes) = edit(source, 3, Some(id), apply_effects);
    let reason = rejection.expect("peer slot already owns this affix group");
    assert_eq!(reason.raw_code, "duplicate_affix_group");
    assert!(bytes == source);
}

#[invariant_test]
fn rare_peer_group_collision_rejects_applied_and_metadata_only_selection() {
    let source = rare(vec![196]).unwrap();
    let error = rare(vec![196, 195]).unwrap_err();
    assert_eq!(error.raw_code, "duplicate_affix_group");
    assert_duplicate_rejected(&source, 195, true);
    assert_duplicate_rejected(&source, 195, false);
}

#[invariant_test]
fn crafted_peer_group_collision_preserves_recipe_properties_and_ids() {
    let source = crafted(vec![378]).unwrap();
    let error = crafted(vec![378, 379]).unwrap_err();
    assert_eq!(error.raw_code, "duplicate_affix_group");
    assert_duplicate_rejected(&source, 379, true);
}

#[invariant_test]
fn rare_other_group_attach_and_same_slot_replacement_match_independent_saves() {
    let source = rare(vec![36]).unwrap();
    let staged = apply(&source, 3, Some(195), false);
    let stream = PlayerItemStream::read(&staged, &HuffmanTree::new()).unwrap();
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    assert_eq!(stream.items[0].rare_affixes[3], Some(195));
    let applied = apply(&source, 3, Some(195), true);
    assert!(applied == rare(vec![36, 195]).unwrap());
    assert!(apply(&applied, 3, None, true) == source);

    let source = rare(vec![196]).unwrap();
    let replaced = apply(&source, 1, Some(195), true);
    assert!(replaced == rare(vec![195]).unwrap());
    assert!(apply(&replaced, 1, Some(196), true) == source);
}
