use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{HuffmanTree, Item, ItemBuilder};
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy, manufacture_v3_item,
};
use d2r_core::projection::{ActionRejection, EditorSession, UiIntent};
use d2r_core::save::rebuild_item_section;
use d2r_macros::invariant_test;

const CARRIER: &[u8] = include_bytes!("fixtures/savegames/retail/amazon_initial.d2s");

fn manufacture(prefix: i32, suffix: Option<i32>) -> Result<Item, ActionRejection> {
    manufacture_v3_item(
        &ManufactureItemSpec {
            code: "hax".into(),
            kind: ManufactureKind::ManufactureRare {
                prefix_ids: vec![prefix],
                suffix_ids: suffix.into_iter().collect(),
            },
            roll: ManufactureRollPolicy::RollMaximum,
            item_level: Some(50),
            quantity: None,
            ethereal: false,
            sockets: None,
            staffmods: Vec::new(),
            automagic_row_id: None,
            graphics: None,
        },
        7928,
    )
}

fn insert(item: Item, tree: &HuffmanTree) -> Vec<u8> {
    rebuild_item_section(CARRIER, &[item], tree, false).unwrap()
}

fn poison(bytes: &[u8], tree: &HuffmanTree) -> Vec<(u32, i32)> {
    let saved = PlayerItemStream::read(bytes, tree).unwrap();
    assert_eq!(saved.dialect, ItemStreamDialect::D2rV3);
    assert_eq!(saved.items.len(), 1);
    assert_eq!(saved.items[0].code.trim(), "hax");
    saved.items[0]
        .properties
        .iter()
        .filter(|property| [57, 58, 59].contains(&property.stat_id))
        .map(|property| (property.stat_id, property.value))
        .collect()
}

fn slot(id: Option<i32>, apply_effects: bool) -> UiIntent {
    UiIntent::SetItemAffixSlot {
        item_index: 0,
        slot_index: 1,
        affix_id: id,
        apply_effects,
    }
}

fn open(source: &[u8]) -> EditorSession {
    EditorSession::from_bytes(source, "forge-poison.d2s").unwrap()
}

fn edit(source: &[u8], id: Option<i32>, apply_effects: bool) -> Vec<u8> {
    let mut session = open(source);
    let result = session.apply_intent(slot(id, apply_effects));
    assert!(result.ok, "{:?}", result.rejection);
    session.to_save_bytes().unwrap()
}

fn assert_rejected(source: &[u8], id: Option<i32>, code: &str) {
    let mut session = open(source);
    let result = session.apply_intent(slot(id, true));
    assert!(!result.ok);
    assert_eq!(result.rejection.unwrap().raw_code, code);
    assert!(session.to_save_bytes().unwrap() == source);
}

#[invariant_test]
fn forge_fills_replaces_and_clears_the_complete_poison_tuple() {
    let tree = HuffmanTree::new();
    let plain = insert(manufacture(26, None).unwrap(), &tree);
    let blight = insert(manufacture(26, Some(234)).unwrap(), &tree);
    let venom = insert(manufacture(26, Some(235)).unwrap(), &tree);
    let staged = edit(&plain, Some(234), false);
    assert!(poison(&staged, &tree).is_empty());
    assert!(open(&staged).project().items[0].affix_slots[1].missing_options);

    let filled = edit(&staged, Some(234), true);
    assert_eq!(poison(&filled, &tree), [(57, 24), (58, 24), (59, 75)]);
    assert!(filled == blight);
    assert!(!open(&filled).project().items[0].affix_slots[1].missing_options);
    assert!(edit(&filled, Some(234), true) == filled);

    let replaced = edit(&filled, Some(235), true);
    assert_eq!(poison(&replaced, &tree), [(57, 54), (58, 54), (59, 100)]);
    assert!(replaced == venom);
    assert!(edit(&replaced, None, true) == plain);
}

#[invariant_test]
fn forge_and_manufacture_reject_the_same_competing_poison_affix() {
    let tree = HuffmanTree::new();
    let source = insert(manufacture(555, None).unwrap(), &tree);
    assert_eq!(poison(&source, &tree), [(57, 31), (58, 31), (59, 50)]);
    let error = manufacture(555, Some(234)).unwrap_err();
    assert_eq!(error.raw_code, "overlapping_poison_damage");
    assert_rejected(&source, Some(234), &error.raw_code);
}

#[invariant_test]
fn forge_does_not_remove_a_tuple_with_an_independent_duration() {
    let tree = HuffmanTree::new();
    let authored = manufacture(26, Some(234)).unwrap();
    let mut properties = authored.properties.clone();
    let duration = properties.iter_mut().find(|p| p.stat_id == 59).unwrap();
    duration.value += 1;
    duration.raw_value += 1;
    let source = insert(
        ItemBuilder::with_item(authored)
            .properties(properties)
            .build(),
        &tree,
    );
    assert_eq!(poison(&source, &tree), [(57, 24), (58, 24), (59, 76)]);
    assert_rejected(&source, None, "affix_poison_owner_unresolved");
}

#[invariant_test]
fn forge_and_manufacture_reject_obsolete_raw_poison_operands() {
    let tree = HuffmanTree::new();
    let source = insert(manufacture(26, None).unwrap(), &tree);
    let error = manufacture(26, Some(48)).unwrap_err();
    assert_eq!(error.raw_code, "unsupported_poison_channel");
    assert_rejected(&source, Some(48), &error.raw_code);
}
