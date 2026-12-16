use d2r_core::domain::item::builder::{AffixChoice, AffixRoll};
use d2r_core::domain::item::entity::D2rV3AuxiliaryData;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{
    HuffmanTree, Item, ItemBuilder, ItemEditorExt, ItemHeader, ItemQuality,
};
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy,
};
use d2r_core::projection::{EditorSession, ShopSpawnTarget, UiIntent};
use d2r_core::save::rebuild_item_section;
use d2r_macros::invariant_test;

const NATIVE_SWORD: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/savegames/gameplay/normal/act4/TESTASSASSIN_Act5_TwoHandedBarb_Guslav.d2s"
));
const CARRIER: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/savegames/retail/amazon_initial.d2s"
));
const NIGHTMARE: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Start_NightmareEntered.d2s"
));
const SWORD: usize = 39;

fn read(bytes: &[u8]) -> Vec<Item> {
    let stream = PlayerItemStream::read(bytes, &HuffmanTree::new()).unwrap();
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    assert!(stream.diagnostics.is_empty());
    stream.items
}

fn minimum(item: &Item) -> Vec<(u32, i32)> {
    item.properties
        .iter()
        .filter(|p| matches!(p.stat_id, 21 | 23 | 159))
        .map(|p| (p.stat_id, p.value))
        .collect()
}

fn sword(roll: Option<i32>) -> Item {
    let exact =
        |id, values: &[(u32, i32)]| Some(AffixChoice::new(id, AffixRoll::Values(values.to_vec())));
    let mut item = ItemBuilder::new()
        .header(ItemHeader {
            flags: 0x0080_0010,
            is_identified: true,
            ..Default::default()
        })
        .version(101)
        .identity(2_137_100_475, 40)
        .code("lsd ")
        .placement(0, 0, 6, 0, 4)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(5),
            ..Default::default()
        })
        .quality(ItemQuality::Normal)
        .generated_rare_affixes(
            [180, 10],
            [
                exact(189, &[(1, 45)]),
                exact(166, &[(1, 10)]),
                exact(259, &[(1, 43), (2, 38)]),
                exact(419, &[(1, 5)]),
                exact(550, &[(1, 1), (2, 61)]),
                roll.and_then(|value| exact(223, &[(1, value)])),
            ],
        )
        .unwrap()
        .build();
    item.edit().set_durability(41, 44).commit();
    item
}

fn forge(bytes: &[u8], index: i32, slot: i32, id: Option<i32>) -> Vec<u8> {
    let mut session = EditorSession::from_bytes(bytes, "flat-minimum.d2s").unwrap();
    let result = session.apply_intent(UiIntent::SetItemAffixSlot {
        item_index: index,
        slot_index: slot,
        affix_id: id,
        apply_effects: true,
    });
    assert!(result.ok, "{id:?}: {:?}", result.rejection);
    session.to_save_bytes().unwrap()
}

fn carrier_item(code: &str, prefix_id: i32, suffix_id: Option<i32>) -> (i32, Vec<u8>) {
    let mut session = EditorSession::from_bytes(CARRIER, "amazon_initial.d2s").unwrap();
    let result = session.apply_intent(UiIntent::ManufactureItem {
        spec: ManufactureItemSpec {
            code: code.into(),
            kind: ManufactureKind::ManufactureMagic {
                prefix_id: Some(prefix_id),
                suffix_id,
            },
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
    assert!(result.ok, "{code} {suffix_id:?}: {:?}", result.rejection);
    let index = result
        .session
        .unwrap()
        .items
        .iter()
        .rfind(|card| card.code.trim() == code)
        .unwrap()
        .index;
    (index, session.to_save_bytes().unwrap())
}

#[invariant_test]
fn one_hand_native_minimum_matches_full_item_and_forge_transitions() {
    let huffman = HuffmanTree::new();
    let mut items = read(NATIVE_SWORD);
    let native = &items[SWORD];
    assert_eq!((native.range.start, native.range.end), (13368, 13744));
    assert_eq!(minimum(native), [(21, 1)]);
    let auth = sword(Some(1));
    assert!(auth.bits.is_empty() && auth.segments.is_empty());
    assert_eq!(
        auth.to_bits_d2r_v3(&huffman).unwrap(),
        (native.range.start..native.range.end)
            .map(|bit| NATIVE_SWORD[(bit / 8) as usize] & (1 << (bit % 8)) != 0)
            .collect::<Vec<_>>()
    );
    items[SWORD] = auth;
    assert!(rebuild_item_section(NATIVE_SWORD, &items, &huffman, false).unwrap() == NATIVE_SWORD);
    assert!(forge(NATIVE_SWORD, SWORD as i32, 5, Some(223)) == NATIVE_SWORD);
    items[SWORD] = sword(None);
    let cleared = rebuild_item_section(NATIVE_SWORD, &items, &huffman, false).unwrap();
    assert!(forge(NATIVE_SWORD, SWORD as i32, 5, None) == cleared);
    items[SWORD] = sword(Some(2));
    let full = rebuild_item_section(NATIVE_SWORD, &items, &huffman, false).unwrap();
    assert!(forge(&cleared, SWORD as i32, 5, Some(223)) == full);
    assert!(forge(&full, SWORD as i32, 5, None) == cleared);
}

#[invariant_test]
fn dual_mode_weapon_uses_two_channels_and_preserves_concealed_source() {
    let items = read(NIGHTMARE);
    let hidden = &items[46];
    assert_eq!(hidden.header.id, Some(387589978));
    assert!(!hidden.is_identified);
    assert!(minimum(hidden).is_empty());
    let aux = hidden.body.d2r_v3_auxiliary.as_ref().unwrap();
    assert_eq!(
        aux.concealed_stats
            .as_ref()
            .unwrap()
            .properties
            .iter()
            .filter(|p| matches!(p.stat_id, 21 | 23 | 159))
            .map(|p| (p.stat_id, p.value))
            .collect::<Vec<_>>(),
        [(21, 5), (23, 5)]
    );
    let mut session = EditorSession::from_bytes(NIGHTMARE, "unidentified-great-sword.d2s").unwrap();
    let rejected = session.apply_intent(UiIntent::SetItemAffixSlot {
        item_index: 46,
        slot_index: 5,
        affix_id: Some(225),
        apply_effects: true,
    });
    assert!(!rejected.ok);
    assert_eq!(
        rejected.rejection.unwrap().raw_code,
        "unidentified_v3_item_immutable"
    );
    assert!(session.to_save_bytes().unwrap() == NIGHTMARE);

    let (index, base) = carrier_item("gsd", 189, None);
    let (_, authored) = carrier_item("gsd", 189, Some(225));
    let parsed = read(&authored);
    assert_eq!(
        minimum(
            parsed
                .iter()
                .rfind(|item| item.code.trim() == "gsd")
                .unwrap()
        ),
        [(21, 8), (23, 8)]
    );
    assert!(forge(&base, index, 1, Some(225)) == authored);
    assert!(forge(&authored, index, 1, None) == base);
}

#[invariant_test]
fn forge_minimum_damage_retains_the_existing_jewel_triplet() {
    let (index, base) = carrier_item("jew", 415, None);
    let (_, authored) = carrier_item("jew", 415, Some(232));
    let parsed = read(&authored);
    let jewel = parsed
        .iter()
        .rfind(|item| item.code.trim() == "jew")
        .unwrap();
    assert_eq!(minimum(jewel), [(21, 4), (23, 4), (159, 4)]);
    assert!(forge(&base, index, 1, Some(232)) == authored);
    assert!(forge(&authored, index, 1, None) == base);
}

#[invariant_test]
fn throwable_melee_profiles_keep_the_primary_and_throw_minimum_channels() {
    for code in ["tax", "tkf", "jav"] {
        let (index, base) = carrier_item(code, 189, None);
        let (_, authored) = carrier_item(code, 189, Some(223));
        let items = read(&authored);
        let item = items.iter().rfind(|item| item.code.trim() == code).unwrap();
        assert_eq!(minimum(item), [(21, 2), (159, 2)]);
        assert_eq!(
            item.quantity,
            read(&base)
                .iter()
                .rfind(|item| item.code.trim() == code)
                .unwrap()
                .quantity
        );
        assert!(forge(&base, index, 1, Some(223)) == authored);
        assert!(forge(&authored, index, 1, Some(223)) == authored);
        assert!(forge(&authored, index, 1, None) == base);
    }
}

#[invariant_test]
fn forge_refuses_a_throw_minimum_group_with_two_different_rolls() {
    let (index, source) = carrier_item("tax", 189, Some(223));
    let mut session = EditorSession::from_bytes(&source, "throw-minimum.d2s").unwrap();
    let raw = session.apply_intent(UiIntent::MutateItemProperty {
        item_index: index,
        stat_id: 21,
        delta: -1,
    });
    assert!(raw.ok, "{:?}", raw.rejection);
    let altered = session.to_save_bytes().unwrap();
    let items = read(&altered);
    let item = items
        .iter()
        .rfind(|item| item.code.trim() == "tax")
        .unwrap();
    assert_eq!(minimum(item), [(21, 1), (159, 2)]);

    let mut session = EditorSession::from_bytes(&altered, "throw-minimum-unequal.d2s").unwrap();
    let rejected = session.apply_intent(UiIntent::SetItemAffixSlot {
        item_index: index,
        slot_index: 1,
        affix_id: None,
        apply_effects: true,
    });
    assert!(!rejected.ok);
    assert_eq!(
        rejected.rejection.unwrap().raw_code,
        "affix_flat_damage_unresolved"
    );
    assert!(session.to_save_bytes().unwrap() == altered);
}
