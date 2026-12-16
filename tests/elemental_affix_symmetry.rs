use d2r_core::domain::item::HuffmanTree;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy, manufacture_v3_item,
};
use d2r_core::projection::{EditorSession, UiIntent};
use d2r_core::save::rebuild_item_section;
use d2r_macros::invariant_test;

const CARRIER: &[u8] = include_bytes!("fixtures/savegames/retail/amazon_initial.d2s");

fn make(rare: bool, suffix: Option<i32>) -> Vec<u8> {
    make_at_level(rare, suffix, 2)
}

fn make_at_level(rare: bool, suffix: Option<i32>, level: i32) -> Vec<u8> {
    let kind = if rare {
        ManufactureKind::ManufactureRare {
            prefix_ids: vec![26],
            suffix_ids: suffix.into_iter().collect(),
        }
    } else {
        ManufactureKind::ManufactureMagic {
            prefix_id: Some(26),
            suffix_id: suffix,
        }
    };
    let spec = ManufactureItemSpec {
        code: "hax".into(),
        kind,
        roll: ManufactureRollPolicy::RollMaximum,
        item_level: Some(level),
        quantity: None,
        ethereal: false,
        sockets: None,
        staffmods: Vec::new(),
        automagic_row_id: None,
        graphics: None,
    };
    let item = manufacture_v3_item(&spec, 7928).unwrap();
    rebuild_item_section(CARRIER, &[item], &HuffmanTree::new(), false).unwrap()
}

fn open(source: &[u8]) -> EditorSession {
    EditorSession::from_bytes(source, "elemental-affix.d2s").unwrap()
}

fn slot(affix_id: Option<i32>, apply_effects: bool) -> UiIntent {
    UiIntent::SetItemAffixSlot {
        item_index: 0,
        slot_index: 1,
        affix_id,
        apply_effects,
    }
}

fn edit(source: &[u8], affix_id: Option<i32>, apply_effects: bool) -> Vec<u8> {
    let mut session = open(source);
    let result = session.apply_intent(slot(affix_id, apply_effects));
    assert!(result.ok, "{affix_id:?}: {:?}", result.rejection);
    session.to_save_bytes().unwrap()
}

fn channels(source: &[u8]) -> Vec<(u32, i32)> {
    let stream = PlayerItemStream::read(source, &HuffmanTree::new()).unwrap();
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    assert_eq!(stream.items.len(), 1);
    assert_eq!(stream.items[0].code.trim(), "hax");
    stream.items[0]
        .properties
        .iter()
        .filter(|p| (48..=59).contains(&p.stat_id))
        .map(|p| (p.stat_id, p.value))
        .collect()
}

fn assert_rejected(source: &[u8], id: Option<i32>, code: &str) {
    let mut session = open(source);
    let result = session.apply_intent(slot(id, true));
    assert!(!result.ok);
    assert_eq!(result.rejection.unwrap().raw_code, code);
    assert!(session.to_save_bytes().unwrap() == source);
}

#[invariant_test]
fn forge_fixed_elemental_groups_match_independent_magic_and_rare_manufacture() {
    for rare in [false, true] {
        let plain = make(rare, None);
        let mut previous: Option<(i32, Vec<u8>)> = None;
        for (id, expected) in [
            (735, &[(54, 1), (55, 1), (56, 25)][..]),
            (736, &[(48, 1), (49, 2)][..]),
            (738, &[(50, 1), (51, 3)][..]),
        ] {
            let independent = make(rare, Some(id));
            let attached = edit(&plain, Some(id), true);
            assert_eq!(channels(&independent), expected);
            assert_eq!(channels(&attached), expected);
            assert!(attached == independent, "affix {id}, Rare={rare}");
            assert!(!open(&attached).project().items[0].affix_slots[1].missing_options);
            assert!(edit(&attached, Some(id), true) == attached);
            assert!(edit(&attached, None, true) == plain);
            if let Some((previous_id, previous_save)) = previous {
                assert!(edit(&previous_save, Some(id), true) == attached);
                assert!(edit(&attached, Some(previous_id), true) == previous_save);
            }
            previous = Some((id, attached));
        }
        let staged = edit(&plain, Some(735), false);
        assert!(channels(&staged).is_empty());
        assert!(open(&staged).project().items[0].affix_slots[1].missing_options);
        assert!(edit(&staged, Some(735), true) == make(rare, Some(735)));

        let legacy_base = make_at_level(rare, None, 5);
        let legacy_cold = edit(&legacy_base, Some(23), true);
        assert_eq!(channels(&legacy_cold), [(54, 1), (55, 4), (56, 125)]);
        assert!(legacy_cold == make_at_level(rare, Some(23), 5));
        assert!(edit(&legacy_cold, None, true) == legacy_base);
    }
}

#[invariant_test]
fn forge_rejects_clearing_a_cold_group_with_an_independent_duration() {
    let plain = make(false, None);
    let cold = edit(&plain, Some(735), true);
    let mut session = open(&cold);
    assert!(
        session
            .apply_intent(UiIntent::SetAffixRangeStrict {
                item_index: 0,
                stat_id: 56,
                param: 0,
                strict: false,
            })
            .ok
    );
    let changed = session.apply_intent(UiIntent::MutateItemProperty {
        item_index: 0,
        stat_id: 56,
        delta: 1,
    });
    assert!(changed.ok, "{:?}", changed.rejection);
    let foreign = session.to_save_bytes().unwrap();
    assert_eq!(channels(&foreign), [(54, 1), (55, 1), (56, 26)]);
    assert_rejected(&foreign, None, "affix_elemental_owner_unresolved");
    assert!(open(&foreign).project().items[0].affix_slots[1].missing_options);
}

#[invariant_test]
fn forge_does_not_claim_a_fire_tuple_detached_from_its_affix_label() {
    let plain = make(false, None);
    let fire = edit(&plain, Some(736), true);
    let detached = edit(&fire, None, false);
    assert_eq!(channels(&detached), [(48, 1), (49, 2)]);
    assert_rejected(&detached, Some(736), "overlapping_fire_damage");
}
