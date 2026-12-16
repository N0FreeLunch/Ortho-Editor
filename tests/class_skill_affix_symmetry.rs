use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{HuffmanTree, Item};
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy,
};
use d2r_core::projection::{EditorSession, ShopSpawnTarget, UiIntent};
use d2r_macros::invariant_test;

const CARRIER: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/savegames/retail/amazon_initial.d2s"
));

fn manufacture(kind: ManufactureKind, code: &str) -> (i32, Vec<u8>) {
    let mut session = EditorSession::from_bytes(CARRIER, "class-affix.d2s").unwrap();
    let result = session.apply_intent(UiIntent::ManufactureItem {
        spec: ManufactureItemSpec {
            code: code.into(),
            kind,
            roll: ManufactureRollPolicy::RollMaximum,
            item_level: Some(85),
            quantity: None,
            ethereal: false,
            sockets: None,
            staffmods: vec![],
            automagic_row_id: None,
            graphics: None,
        },
        target_container: ShopSpawnTarget::SpawnInventory,
    });
    assert!(result.ok, "{code}: {:?}", result.rejection);
    let index = result
        .session
        .unwrap()
        .items
        .iter()
        .rfind(|item| item.code.trim() == code)
        .unwrap()
        .index;
    (index, session.to_save_bytes().unwrap())
}

fn magic(prefix: Option<i32>) -> (i32, Vec<u8>) {
    manufacture(
        ManufactureKind::ManufactureMagic {
            prefix_id: prefix,
            suffix_id: Some(313),
        },
        "amu",
    )
}

fn forge(item_index: i32, affix_id: Option<i32>, apply_effects: bool) -> UiIntent {
    UiIntent::SetItemAffixSlot {
        item_index,
        slot_index: 0,
        affix_id,
        apply_effects,
    }
}

fn apply(bytes: &[u8], intent: UiIntent) -> Vec<u8> {
    let mut session = EditorSession::from_bytes(bytes, "class-affix.d2s").unwrap();
    let result = session.apply_intent(intent);
    assert!(result.ok, "{:?}", result.rejection);
    session.to_save_bytes().unwrap()
}

fn read(bytes: &[u8], index: i32) -> Item {
    let stream = PlayerItemStream::read(bytes, &HuffmanTree::new()).unwrap();
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    assert!(stream.diagnostics.is_empty());
    stream.items.into_iter().nth(index as usize).unwrap()
}

fn class_skills(item: &Item) -> Vec<(u32, i32)> {
    item.properties
        .iter()
        .filter(|property| property.stat_id == 83)
        .map(|property| (property.param, property.value))
        .collect()
}

fn add_manual_class(item_index: i32, param: i32, value: i32) -> UiIntent {
    UiIntent::AddItemProperty {
        item_index,
        stat_id: 83,
        value,
        param,
    }
}

#[invariant_test]
fn manufacture_and_forge_agree_on_class_zero_and_cross_class_replacement() {
    let (index, amazon) = magic(Some(560));
    let (_, necromancer) = magic(Some(570));
    let (_, bare) = magic(None);
    assert_eq!(class_skills(&read(&amazon, index)), [(0, 1)]);
    assert_eq!(class_skills(&read(&necromancer, index)), [(2, 1)]);
    assert_eq!(apply(&amazon, forge(index, Some(560), true)), amazon);
    assert_eq!(apply(&amazon, forge(index, Some(570), true)), necromancer);
    assert_eq!(apply(&necromancer, forge(index, Some(560), true)), amazon);
    assert_eq!(apply(&necromancer, forge(index, None, true)), bare);
    assert_eq!(apply(&bare, forge(index, Some(570), true)), necromancer);
}

#[invariant_test]
fn rare_throwing_axe_replaces_the_fixed_count_and_reverses_clear() {
    let rare = |id: Option<i32>| ManufactureKind::ManufactureRare {
        prefix_ids: id.into_iter().collect(),
        suffix_ids: vec![166],
    };
    let (index, plus_one) = manufacture(rare(Some(580)), "tax");
    let (_, plus_two) = manufacture(rare(Some(581)), "tax");
    let (_, bare) = manufacture(rare(None), "tax");
    assert_eq!(class_skills(&read(&plus_one, index)), [(4, 1)]);
    assert_eq!(class_skills(&read(&plus_two, index)), [(4, 2)]);
    assert_eq!(apply(&plus_one, forge(index, Some(581), true)), plus_two);
    assert_eq!(apply(&plus_two, forge(index, Some(580), true)), plus_one);
    assert_eq!(apply(&plus_one, forge(index, None, true)), bare);
    assert_eq!(apply(&bare, forge(index, Some(580), true)), plus_one);
}

#[invariant_test]
fn id_only_class_affix_exposes_missing_effect_and_retains_an_unrelated_class() {
    let (index, bare) = magic(None);
    let manual = apply(&bare, add_manual_class(index, 0, 1));
    let staged = apply(&manual, forge(index, Some(570), false));
    let session = EditorSession::from_bytes(&staged, "class-affix.d2s").unwrap();
    let card = session
        .project()
        .items
        .into_iter()
        .find(|item| item.index == index)
        .unwrap();
    assert!(card.affix_slots[0].missing_options);
    assert_eq!(class_skills(&read(&staged, index)), [(0, 1)]);

    let filled = apply(&staged, forge(index, Some(570), true));
    assert_eq!(class_skills(&read(&filled, index)), [(0, 1), (2, 1)]);
    let session = EditorSession::from_bytes(&filled, "class-affix.d2s").unwrap();
    let card = session
        .project()
        .items
        .into_iter()
        .find(|item| item.index == index)
        .unwrap();
    assert!(!card.affix_slots[0].missing_options);
    let amazon = card
        .detailed_properties
        .iter()
        .find(|p| p.stat_id == 83 && p.param == 0)
        .unwrap();
    let necromancer = card
        .detailed_properties
        .iter()
        .find(|p| p.stat_id == 83 && p.param == 2)
        .unwrap();
    assert!(amazon.affix_source.is_none());
    assert_eq!(
        necromancer.affix_source.as_deref(),
        Some("Prefix #570 Summoner's")
    );
    assert_eq!(apply(&filled, forge(index, None, true)), manual);
}

#[invariant_test]
fn forge_refuses_a_foreign_class_key_without_removing_the_previous_affix() {
    let (index, bare) = magic(None);
    let manual = apply(&bare, add_manual_class(index, 0, 1));
    let saved = apply(&manual, forge(index, Some(570), true));
    assert_eq!(class_skills(&read(&saved, index)), [(0, 1), (2, 1)]);
    let mut session = EditorSession::from_bytes(&saved, "class-affix.d2s").unwrap();
    let result = session.apply_intent(forge(index, Some(560), true));
    assert!(!result.ok);
    assert_eq!(
        result.rejection.unwrap().raw_code,
        "affix_class_skill_unresolved"
    );
    assert_eq!(session.to_save_bytes().unwrap(), saved);
    assert_eq!(read(&saved, index).magic_prefix, Some(570));
}

#[invariant_test]
fn legacy_zero_modifier_argument_does_not_override_the_class_operand() {
    let (index, bytes) = magic(Some(106));
    assert_eq!(class_skills(&read(&bytes, index)), [(2, 1)]);
    assert_eq!(apply(&bytes, forge(index, Some(106), true)), bytes);
}

#[invariant_test]
fn crafted_class_affix_roundtrip_preserves_recipe_properties() {
    let crafted = |prefix: Option<i32>| ManufactureKind::ManufactureCrafted {
        recipe_id: 88,
        prefix_ids: prefix.into_iter().collect(),
        suffix_ids: vec![313],
    };
    let (index, enhanced) = manufacture(crafted(Some(570)), "amu");
    let (_, bare) = manufacture(crafted(None), "amu");
    assert_eq!(class_skills(&read(&enhanced, index)), [(2, 1)]);
    assert_eq!(apply(&enhanced, forge(index, None, true)), bare);
    assert_eq!(apply(&bare, forge(index, Some(570), true)), enhanced);
}
