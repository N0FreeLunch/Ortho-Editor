use d2r_core::data::affix_construction::AFFIX_CREATION_DEFINITIONS;
use d2r_core::domain::item::builder::{AffixChoice, AffixRoll};
use d2r_core::domain::item::entity::D2rV3AuxiliaryData;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{
    HuffmanTree, Item, ItemBuilder, ItemEditorExt, ItemHeader, ItemQuality,
};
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
const NATIVE: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/savegames/gameplay/normal/act4/TESTASSASSIN_Act5_TwoHandedBarb_Guslav.d2s"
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
            graphics: None,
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
fn forge_adds_and_resolves_two_damage_pair_owners_at_a_unique_endpoint() {
    let first = manufacture(true, &[189], ManufactureRollPolicy::RollMaximum).unwrap();
    let both = manufacture(true, &[189, 259], ManufactureRollPolicy::RollMaximum).unwrap();
    let replacement = manufacture(true, &[190, 259], ManufactureRollPolicy::RollMaximum).unwrap();
    assert_stats(
        &both,
        &[(17, 90), (18, 90), (19, 60), (54, 1), (55, 4), (56, 125)],
    );
    assert_stats(
        &replacement,
        &[(17, 105), (18, 105), (19, 60), (54, 1), (55, 4), (56, 125)],
    );

    let edit_prefix = |bytes: &[u8], slot, id| {
        let mut session = open(bytes);
        let item = hand_axe(&session);
        let result = session.apply_intent(intent(item.index, slot, id, true));
        assert!(result.ok, "{slot}={id:?}: {:?}", result.rejection);
        session.to_save_bytes().unwrap()
    };
    assert!(edit_prefix(&first, 2, Some(259)) == both);
    assert!(edit_prefix(&both, 2, None) == first);
    assert!(edit_prefix(&both, 0, Some(190)) == replacement);
    assert!(edit_prefix(&replacement, 0, Some(189)) == both);
}

fn native_sword() -> Item {
    let exact =
        |id, values: &[(u32, i32)]| Some(AffixChoice::new(id, AffixRoll::Values(values.to_vec())));
    // One feasible assignment of the saved total, without identifying the original rolls.
    let mut item = ItemBuilder::new()
        .header(ItemHeader {
            flags: 0x0080_0010,
            is_identified: true,
            ..Default::default()
        })
        .version(101)
        .identity(906_314_357, 22)
        .code("lsd ")
        .placement(0, 0, 8, 0, 4)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(5),
            ..Default::default()
        })
        .quality(ItemQuality::Normal)
        .generated_rare_affixes(
            [169, 148],
            [
                exact(595, &[(1, 61), (2, 33)]),
                exact(383, &[(1, 2)]),
                exact(258, &[(1, 24), (2, 25)]),
                exact(359, &[(1, 4)]),
                exact(186, &[(1, 16)]),
                None,
            ],
        )
        .unwrap()
        .build();
    item.edit().set_durability(37, 44).commit();
    item
}

#[invariant_test]
fn independently_manufactures_the_native_two_owner_sword() {
    let huffman = HuffmanTree::new();
    let mut original = PlayerItemStream::read(NATIVE, &huffman).unwrap();
    assert_eq!(original.dialect, ItemStreamDialect::D2rV3);
    let range = original.items[46].range;
    assert_eq!((range.start, range.end), (14848, 15192));
    let authored = native_sword();
    assert!(authored.bits.is_empty());
    let expected: Vec<_> = (range.start..range.end)
        .map(|bit| NATIVE[(bit / 8) as usize] & (1 << (bit % 8)) != 0)
        .collect();
    assert_eq!(authored.to_bits_d2r_v3(&huffman).unwrap(), expected);
    original.items[46] = authored;
    let output = rebuild_item_section(NATIVE, &original.items, &huffman, false).unwrap();
    assert!(output == NATIVE);
}

#[invariant_test]
fn native_aggregate_reapplies_exactly_and_rejects_an_ambiguous_remove() {
    for (index, slots) in [(39, [(0, 189), (2, 259)]), (46, [(2, 258), (4, 186)])] {
        for (slot, id) in slots {
            let mut session = open(NATIVE);
            let view = session.project();
            let card = view
                .items
                .iter()
                .find(|card| card.index == index && card.code.trim() == "lsd")
                .unwrap();
            assert_eq!(card.affix_slots[slot as usize].affix_id, Some(id));
            let same = session.apply_intent(intent(index, slot, Some(id), true));
            assert!(same.ok, "{index}/{slot}: {:?}", same.rejection);
            assert!(!card.affix_slots[slot as usize].missing_options);
            assert!(session.to_save_bytes().unwrap() == NATIVE);

            let removed = session.apply_intent(intent(index, slot, None, true));
            assert!(!removed.ok);
            assert_eq!(
                removed.rejection.unwrap().raw_code,
                "affix_enhanced_damage_owner_unresolved"
            );
            assert!(session.to_save_bytes().unwrap() == NATIVE);
        }
    }
}
