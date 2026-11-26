use d2r_core::data::affix_construction::AFFIX_CREATION_DEFINITIONS;
use d2r_core::domain::item::HuffmanTree;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy,
};
use d2r_core::projection::{EditorSession, ItemCardView, ShopSpawnTarget, UiIntent};
use d2r_core::save::rebuild_item_section;
use d2r_macros::invariant_test;

const CARRIER: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/savegames/retail/amazon_initial.d2s"
));
const FIRST: i32 = 12;
const SECOND: i32 = 13;
const HYBRID: i32 = 257;
const COLD: i32 = 23;

fn open(bytes: &[u8]) -> EditorSession {
    EditorSession::from_bytes(bytes, "enhanced-damage-affix.d2s").unwrap()
}

fn hand_axe(session: &EditorSession) -> ItemCardView {
    session
        .project()
        .items
        .into_iter()
        .rfind(|item| item.code.trim() == "hax")
        .expect("manufactured hand axe")
}

fn manufacture(
    rare: bool,
    prefixes: &[i32],
    roll: ManufactureRollPolicy,
) -> Result<Vec<u8>, String> {
    let kind = if rare {
        ManufactureKind::ManufactureRare {
            prefix_ids: prefixes.to_vec(),
            suffix_ids: vec![COLD],
        }
    } else {
        ManufactureKind::ManufactureMagic {
            prefix_id: prefixes.first().copied(),
            suffix_id: Some(COLD),
        }
    };
    let mut session = open(CARRIER);
    let result = session.apply_intent(UiIntent::ManufactureItem {
        spec: ManufactureItemSpec {
            code: "hax".into(),
            kind,
            roll,
            item_level: Some(85),
            quantity: None,
            ethereal: false,
            sockets: None,
            staffmods: vec![],
            automagic_row_id: None,
        },
        target_container: ShopSpawnTarget::SpawnInventory,
    });
    if let Some(rejection) = result.rejection {
        return Err(rejection.raw_code);
    }
    assert!(result.ok);
    session.to_save_bytes()
}

fn intent(
    item_index: i32,
    slot_index: i32,
    affix_id: Option<i32>,
    apply_effects: bool,
) -> UiIntent {
    UiIntent::SetItemAffixSlot {
        item_index,
        slot_index,
        affix_id,
        apply_effects,
    }
}

fn edit(bytes: &[u8], id: Option<i32>, apply_effects: bool) -> Vec<u8> {
    let mut session = open(bytes);
    let index = hand_axe(&session).index;
    let result = session.apply_intent(intent(index, 0, id, apply_effects));
    assert!(result.ok, "{id:?}: {:?}", result.rejection);
    session.to_save_bytes().unwrap()
}

fn assert_stats(bytes: &[u8], expected: &[(u32, i32)]) {
    let stream = PlayerItemStream::read(bytes, &HuffmanTree::new()).unwrap();
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    assert!(stream.diagnostics.is_empty());
    let item = stream
        .items
        .iter()
        .rfind(|item| item.code.trim() == "hax")
        .unwrap();
    let actual = item
        .properties
        .iter()
        .filter(|property| property.stat_id != 511)
        .map(|property| (property.stat_id, property.value))
        .collect::<Vec<_>>();
    assert_eq!(actual, expected);
}

fn assert_rejected(bytes: &[u8], slot: i32, id: Option<i32>, reason: &str) {
    let mut session = open(bytes);
    let index = hand_axe(&session).index;
    let result = session.apply_intent(intent(index, slot, id, true));
    assert!(!result.ok, "unexpected success for {id:?}");
    assert_eq!(result.rejection.unwrap().raw_code, reason);
    assert!(session.to_save_bytes().unwrap() == bytes);
}

fn add_unowned_pair(bytes: &[u8], value: i32) -> Vec<u8> {
    let mut session = open(bytes);
    let index = hand_axe(&session).index;
    let result = session.apply_intent(UiIntent::AddItemProperty {
        item_index: index,
        stat_id: 17,
        value,
        param: 0,
    });
    assert!(result.ok, "{:?}", result.rejection);
    let saved = session.to_save_bytes().unwrap();
    assert_eq!(
        hand_axe(&open(&saved))
            .detailed_properties
            .iter()
            .filter(|property| matches!(property.stat_id, 17 | 18))
            .map(|property| (property.stat_id, property.value))
            .collect::<Vec<_>>(),
        [(17, value), (18, value)]
    );
    saved
}

#[invariant_test]
fn forge_enhanced_damage_matches_independent_magic_and_rare_manufacture() {
    let attack = AFFIX_CREATION_DEFINITIONS
        .iter()
        .find(|definition| definition.kind == "prefix" && definition.id == HYBRID as u32)
        .unwrap()
        .modifiers
        .iter()
        .find(|modifier| modifier.code == "att")
        .unwrap()
        .source_max
        .unwrap();
    for rare in [false, true] {
        let base = manufacture(rare, &[], ManufactureRollPolicy::RollMaximum).unwrap();
        let first = manufacture(rare, &[FIRST], ManufactureRollPolicy::RollMaximum).unwrap();
        let second = manufacture(rare, &[SECOND], ManufactureRollPolicy::RollMaximum).unwrap();
        let hybrid = manufacture(rare, &[HYBRID], ManufactureRollPolicy::RollMaximum).unwrap();
        let minimum = manufacture(rare, &[FIRST], ManufactureRollPolicy::RollMinimum).unwrap();

        assert_stats(&first, &[(17, 20), (18, 20), (54, 1), (55, 4), (56, 125)]);
        assert_stats(&second, &[(17, 30), (18, 30), (54, 1), (55, 4), (56, 125)]);
        assert_stats(
            &hybrid,
            &[
                (17, 20),
                (18, 20),
                (19, attack),
                (54, 1),
                (55, 4),
                (56, 125),
            ],
        );
        assert_stats(&minimum, &[(17, 10), (18, 10), (54, 1), (55, 1), (56, 125)]);
        assert!(!hand_axe(&open(&minimum)).affix_slots[0].missing_options);
        assert!(edit(&minimum, Some(FIRST), true) == minimum);

        let staged = edit(&base, Some(FIRST), false);
        assert!(hand_axe(&open(&staged)).affix_slots[0].missing_options);
        assert!(edit(&staged, Some(FIRST), true) == first);
        assert!(edit(&base, Some(FIRST), true) == first);
        assert!(edit(&first, Some(SECOND), true) == second);
        assert!(edit(&second, Some(FIRST), true) == first);
        assert!(edit(&first, Some(HYBRID), true) == hybrid);
        assert!(edit(&hybrid, Some(FIRST), true) == first);
        assert!(edit(&hybrid, None, true) == base);
    }
}

#[invariant_test]
fn forge_refuses_detached_and_out_of_range_damage_pairs_atomically() {
    let base = manufacture(false, &[], ManufactureRollPolicy::RollMaximum).unwrap();
    let detached = add_unowned_pair(&base, 20);
    assert_rejected(&detached, 0, Some(FIRST), "overlapping_enhanced_damage");

    let out_of_range = edit(&add_unowned_pair(&base, 35), Some(FIRST), false);
    assert!(hand_axe(&open(&out_of_range)).affix_slots[0].missing_options);
    assert_rejected(
        &out_of_range,
        0,
        None,
        "affix_enhanced_damage_owner_unresolved",
    );
}

#[invariant_test]
fn forge_refuses_unequal_saved_damage_fields_atomically() {
    let source = manufacture(false, &[FIRST], ManufactureRollPolicy::RollMaximum).unwrap();
    let huffman = HuffmanTree::new();
    let mut items = PlayerItemStream::read(&source, &huffman).unwrap().items;
    let target = items
        .iter_mut()
        .rfind(|item| item.code.trim() == "hax")
        .unwrap();
    // Model a saved pair from an independent producer, outside the Forge's coupled edit API.
    let field = target
        .properties
        .iter_mut()
        .find(|property| property.stat_id == 18)
        .unwrap();
    field.value -= 1;
    field.raw_value -= 1;
    target.stats.properties = target.properties.clone();
    target.bits.clear();
    let unequal = rebuild_item_section(&source, &items, &huffman, false).unwrap();
    assert_stats(&unequal, &[(17, 20), (18, 19), (54, 1), (55, 4), (56, 125)]);
    assert!(hand_axe(&open(&unequal)).affix_slots[0].missing_options);
    assert_rejected(
        &unequal,
        0,
        Some(SECOND),
        "affix_enhanced_damage_owner_unresolved",
    );
}

#[invariant_test]
fn manufacture_and_forge_refuse_two_damage_pair_owners() {
    assert_eq!(
        manufacture(true, &[FIRST, HYBRID], ManufactureRollPolicy::RollMaximum).unwrap_err(),
        "overlapping_enhanced_damage"
    );
    let one = manufacture(true, &[FIRST], ManufactureRollPolicy::RollMaximum).unwrap();
    assert_rejected(&one, 2, Some(HYBRID), "overlapping_enhanced_damage");
}
