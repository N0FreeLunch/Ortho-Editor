use d2r_core::domain::item::builder::{AffixChoice, AffixRoll};
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{HuffmanTree, Item, ItemBuilder};
use d2r_core::domain::stats::semantics::decode_skill_param;
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy, manufacture_v3_item,
};
use d2r_core::projection::{EditorSession, UiIntent};
use d2r_core::save::rebuild_item_section;
use d2r_macros::invariant_test;

const CARRIER: &[u8] = include_bytes!("fixtures/savegames/retail/amazon_initial.d2s");

fn manufacture_ring(prefix_id: Option<i32>, suffix_id: Option<i32>) -> Item {
    manufacture_ring_kind(ManufactureKind::ManufactureMagic {
        prefix_id,
        suffix_id,
    })
}

fn manufacture_ring_kind(kind: ManufactureKind) -> Item {
    manufacture_v3_item(
        &ManufactureItemSpec {
            code: "rin".into(),
            kind,
            roll: ManufactureRollPolicy::RollMaximum,
            item_level: Some(21),
            quantity: None,
            ethereal: false,
            sockets: None,
            staffmods: Vec::new(),
            automagic_row_id: None,
            graphics: None,
        },
        7928,
    )
    .unwrap()
}

#[invariant_test]
fn rare_ring_matches_independent_manufacture_after_shared_stat_attachment_and_clear() {
    let tree = HuffmanTree::new();
    let make = |prefix_ids, suffix_ids| {
        insert(
            manufacture_ring_kind(ManufactureKind::ManufactureRare {
                prefix_ids,
                suffix_ids,
            }),
            &tree,
        )
    };
    let prefix = make(vec![26], vec![]);
    let suffix = make(vec![], vec![310]);
    let both = make(vec![26], vec![310]);
    let attached = apply(&prefix, affix(1, Some(310), true));
    assert_eq!(stat(&attached, &tree, 19), 35);
    assert!(attached == both);
    let cleared = apply(&attached, affix(0, None, true));
    assert_eq!(stat(&cleared, &tree, 19), 15);
    assert!(cleared == suffix);
}

fn crafted_ring(with_prefix: bool) -> Item {
    manufacture_ring_kind(ManufactureKind::ManufactureCrafted {
        recipe_id: 89,
        prefix_ids: if with_prefix { vec![52] } else { vec![] },
        suffix_ids: vec![310],
    })
}

#[invariant_test]
fn crafted_ring_clear_and_attach_preserve_the_independent_recipe_mana() {
    let tree = HuffmanTree::new();
    let source = insert(crafted_ring(true), &tree);
    let recipe_only_for_mana = insert(crafted_ring(false), &tree);
    assert_eq!(stat(&source, &tree, 9), 25);
    assert_eq!(stat(&recipe_only_for_mana, &tree, 9), 20);
    let cleared = apply(&source, affix(0, None, true));
    assert_eq!(stat(&cleared, &tree, 9), 20);
    assert!(cleared == recipe_only_for_mana);
    assert!(apply(&cleared, affix(0, Some(52), true)) == source);
}

#[invariant_test]
fn crafted_ring_rejects_removal_when_the_recipe_and_affix_split_is_ambiguous() {
    let tree = HuffmanTree::new();
    let craft = |recipe_mana, prefix_mana| {
        let mut affixes = std::array::from_fn(|_| None);
        affixes[0] = Some(AffixChoice::new(
            52,
            AffixRoll::Values(vec![(1, prefix_mana)]),
        ));
        affixes[1] = Some(AffixChoice::new(310, AffixRoll::Maximum));
        let item = ItemBuilder::with_item(crafted_ring(true))
            .generated_crafted_template(
                89,
                &AffixRoll::Values(vec![(1, 10), (2, recipe_mana), (3, 5)]),
                [168, 61],
                affixes,
            )
            .unwrap()
            .build();
        insert(item, &tree)
    };
    let source = craft(20, 2);
    assert_eq!(stat(&source, &tree, 9), 22);
    assert!(source == craft(18, 4));
    let mut session = EditorSession::from_bytes(&source, "ambiguous-crafted-affix.d2s").unwrap();
    let result = session.apply_intent(affix(0, None, true));
    assert!(!result.ok);
    let rejection = result.rejection.unwrap();
    assert_eq!(rejection.raw_code, "affix_shared_stat_unresolved");
    assert!(
        rejection
            .message
            .contains("the previous contribution cannot be isolated")
    );
    assert!(session.to_save_bytes().unwrap() == source);
}

fn mixed_recipe_ring(suffix_ids: Vec<i32>) -> Item {
    manufacture_ring_kind(ManufactureKind::ManufactureCrafted {
        recipe_id: 71,
        prefix_ids: vec![26],
        suffix_ids,
    })
}

fn trigger(save: &[u8], tree: &HuffmanTree) -> (u32, u32, i32, i32) {
    let parsed = PlayerItemStream::read(save, tree).unwrap();
    assert_eq!(parsed.dialect, ItemStreamDialect::D2rV3);
    let property = parsed.items[0]
        .properties
        .iter()
        .find(|p| p.stat_id == 201)
        .unwrap();
    let (skill, level) = decode_skill_param(property.param);
    (skill, level, property.value, property.raw_value)
}

#[invariant_test]
fn crafted_ring_preserves_its_packed_trigger_when_editing_shared_dexterity() {
    let tree = HuffmanTree::new();
    let before = insert(mixed_recipe_ring(vec![]), &tree);
    let after = insert(mixed_recipe_ring(vec![52]), &tree);
    assert_eq!(trigger(&before, &tree), (44, 4, 5, 5));
    assert_eq!(stat(&before, &tree, 2), 5);
    assert_eq!(stat(&after, &tree, 2), 6);

    let edited = apply(&before, affix(1, Some(52), true));
    assert_eq!(stat(&edited, &tree, 2), 6);
    assert_eq!(trigger(&edited, &tree), (44, 4, 5, 5));
    assert!(edited == after);
    assert!(apply(&edited, affix(1, None, true)) == before);
}

#[invariant_test]
fn crafted_ring_with_the_wrong_fixed_trigger_chance_rejects_shared_edit() {
    let tree = HuffmanTree::new();
    let original = insert(mixed_recipe_ring(vec![]), &tree);
    let altered = apply(
        &original,
        UiIntent::MutateItemProperty {
            item_index: 0,
            stat_id: 201,
            delta: 1,
        },
    );
    assert_eq!(trigger(&altered, &tree), (44, 4, 6, 6));
    assert_eq!(stat(&altered, &tree, 78), stat(&original, &tree, 78));
    let mut session = EditorSession::from_bytes(&altered, "wrong-crafted-trigger.d2s").unwrap();
    let result = session.apply_intent(affix(1, Some(52), true));
    assert!(!result.ok);
    assert_eq!(
        result.rejection.unwrap().raw_code,
        "affix_recipe_owner_unresolved"
    );
    assert!(session.to_save_bytes().unwrap() == altered);
}

fn insert(item: Item, tree: &HuffmanTree) -> Vec<u8> {
    rebuild_item_section(CARRIER, &[item], tree, false).unwrap()
}

fn stat(save: &[u8], tree: &HuffmanTree, id: u32) -> i32 {
    let stream = PlayerItemStream::read(save, tree).unwrap();
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    assert_eq!(stream.items.len(), 1);
    assert_eq!(stream.items[0].code.trim(), "rin");
    let mut matches = stream.items[0]
        .properties
        .iter()
        .filter(|property| (property.stat_id, property.param) == (id, 0));
    let value = matches.next().unwrap().value;
    assert!(matches.next().is_none());
    value
}

fn affix(slot_index: i32, affix_id: Option<i32>, apply_effects: bool) -> UiIntent {
    UiIntent::SetItemAffixSlot {
        item_index: 0,
        slot_index,
        affix_id,
        apply_effects,
    }
}

#[invariant_test]
fn forge_projects_missing_shared_affix_effects_through_save_and_reopen() {
    let tree = HuffmanTree::new();
    for (rare, prefix, suffix, id, before_value) in [
        (false, 26, 310, 19, 20),
        (false, 52, 76, 9, 5),
        (true, 52, 76, 9, 5),
    ] {
        let author = |suffix_id: Option<i32>| {
            let item = if rare {
                manufacture_ring_kind(ManufactureKind::ManufactureRare {
                    prefix_ids: vec![prefix],
                    suffix_ids: suffix_id.into_iter().collect(),
                })
            } else {
                manufacture_ring(Some(prefix), suffix_id)
            };
            insert(item, &tree)
        };
        let source = author(None);
        let expected = author(Some(suffix));
        let mut session = EditorSession::from_bytes(&source, "affix-fill-view.d2s").unwrap();
        let staged = session.apply_intent(affix(1, Some(suffix), false));
        assert!(staged.ok, "{:?}", staged.rejection);
        let view = staged.session.unwrap();
        assert!(!view.items[0].affix_slots[0].missing_options);
        assert_eq!(view.items[0].affix_slots[1].affix_id, Some(suffix));
        assert!(
            view.items[0].affix_slots[1].missing_options,
            "suffix {suffix}"
        );
        let staged_save = session.to_save_bytes().unwrap();
        assert_eq!(stat(&staged_save, &tree, id), before_value);
        let edited = EditorSession::from_bytes(&staged_save, "affix-fill-view.d2s").unwrap();
        assert!(edited.project().items[0].affix_slots[1].missing_options);

        let filled = apply(&staged_save, affix(1, Some(suffix), true));
        assert!(filled == expected);
        let completed = EditorSession::from_bytes(&filled, "affix-fill-view.d2s").unwrap();
        assert!(
            completed.project().items[0]
                .affix_slots
                .iter()
                .all(|slot| !slot.missing_options)
        );
    }
}

#[invariant_test]
fn forge_does_not_mark_an_applied_affix_missing_when_roll_ranges_overlap() {
    let tree = HuffmanTree::new();
    let exact = |id, value| Some(AffixChoice::new(id, AffixRoll::Values(vec![(1, value)])));
    let item = ItemBuilder::with_item(manufacture_ring(Some(52), Some(75)))
        .generated_magic_affixes(exact(52, 1), exact(75, 4))
        .unwrap()
        .build();
    let save = insert(item, &tree);
    assert_eq!(stat(&save, &tree, 9), 5);
    let session = EditorSession::from_bytes(&save, "overlapping-affix-rolls.d2s").unwrap();
    assert!(
        session.project().items[0]
            .affix_slots
            .iter()
            .all(|slot| !slot.missing_options)
    );
}

fn apply(save: &[u8], intent: UiIntent) -> Vec<u8> {
    let mut session = EditorSession::from_bytes(save, "shared-magic-affix.d2s").unwrap();
    let result = session.apply_intent(intent);
    assert!(result.ok, "{:?}", result.rejection);
    session.to_save_bytes().unwrap()
}

#[invariant_test]
fn shared_attack_rating_matches_independent_manufacture_after_each_slot_edit() {
    let tree = HuffmanTree::new();
    let bronze = insert(manufacture_ring(Some(26), None), &tree);
    let light = insert(manufacture_ring(None, Some(310)), &tree);
    let both = insert(manufacture_ring(Some(26), Some(310)), &tree);
    let iron_of_light = insert(manufacture_ring(Some(27), Some(310)), &tree);
    assert_eq!(stat(&bronze, &tree, 19), 20);
    assert_eq!(stat(&light, &tree, 19), 15);
    assert_eq!(stat(&both, &tree, 19), 35);
    assert_eq!(stat(&iron_of_light, &tree, 19), 55);

    let attached = apply(&bronze, affix(1, Some(310), true));
    assert_eq!(stat(&attached, &tree, 19), 35);
    assert!(attached == both);
    let same = apply(&attached, affix(1, Some(310), true));
    assert!(same == both);

    let staged = apply(&bronze, affix(1, Some(310), false));
    assert_eq!(stat(&staged, &tree, 19), 20);
    assert!(apply(&staged, affix(1, Some(310), true)) == both);

    let replaced = apply(&both, affix(0, Some(27), true));
    assert_eq!(stat(&replaced, &tree, 19), 55);
    assert!(replaced == iron_of_light);
    let cleared = apply(&replaced, affix(0, None, true));
    assert_eq!(stat(&cleared, &tree, 19), 15);
    assert!(cleared == light);
}

#[invariant_test]
fn an_ambiguous_shared_mana_split_rejects_clear_atomically() {
    let tree = HuffmanTree::new();
    let with_mana = |prefix_value, suffix_value| {
        let roll = |id, value| Some(AffixChoice::new(id, AffixRoll::Values(vec![(1, value)])));
        let item = ItemBuilder::with_item(manufacture_ring(Some(52), Some(75)))
            .generated_magic_affixes(roll(52, prefix_value), roll(75, suffix_value))
            .unwrap()
            .build();
        insert(item, &tree)
    };
    let source = with_mana(2, 4);
    assert_eq!(stat(&source, &tree, 9), 6);
    assert!(source == with_mana(4, 2));
    let mut session = EditorSession::from_bytes(&source, "ambiguous-magic-affix.d2s").unwrap();
    let rejected = session.apply_intent(affix(0, None, true));
    assert!(!rejected.ok);
    let rejection = rejected.rejection.unwrap();
    assert_eq!(rejection.raw_code, "affix_shared_stat_unresolved");
    assert_eq!(rejection.target_id.as_deref(), Some("affix_slot_0"));
    assert!(
        rejection
            .message
            .contains("the previous contribution cannot be isolated")
    );
    assert!(session.to_save_bytes().unwrap() == source);
}

#[invariant_test]
fn crafted_ring_replacement_keeps_shared_strength_at_its_source_position() {
    let tree = HuffmanTree::new();
    let make = |suffix| {
        insert(
            manufacture_ring_kind(ManufactureKind::ManufactureCrafted {
                recipe_id: 80,
                prefix_ids: vec![214],
                suffix_ids: vec![suffix],
            }),
            &tree,
        )
    };
    let order = |bytes: &[u8]| {
        let stream = PlayerItemStream::read(bytes, &tree).unwrap();
        assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
        stream.items[0]
            .properties
            .iter()
            .map(|property| property.stat_id)
            .collect::<Vec<_>>()
    };
    let source = make(378);
    let expected = make(379);
    assert_eq!(stat(&source, &tree, 0), 7);
    assert_eq!(stat(&expected, &tree, 0), 10);
    assert_eq!(order(&source), [0, 7, 11, 60, 511]);
    let changed = apply(&source, affix(1, Some(379), true));
    assert_eq!(stat(&changed, &tree, 0), 10);
    assert_eq!(order(&changed), order(&source));
    assert!(changed == expected);
    assert!(apply(&changed, affix(1, Some(379), true)) == changed);
    assert!(apply(&changed, affix(1, Some(378), true)) == source);
}

#[invariant_test]
fn single_owner_strength_replacement_matches_independent_magic_and_rare_rings() {
    let tree = HuffmanTree::new();
    for rare in [false, true] {
        let make = |suffix| {
            let item = if rare {
                manufacture_ring_kind(ManufactureKind::ManufactureRare {
                    prefix_ids: vec![26],
                    suffix_ids: vec![suffix],
                })
            } else {
                manufacture_ring(Some(26), Some(suffix))
            };
            insert(item, &tree)
        };
        let source = make(378);
        let target = make(379);
        let changed = apply(&source, affix(1, Some(379), true));
        assert_eq!(stat(&source, &tree, 0), 2);
        assert_eq!(stat(&changed, &tree, 0), 5);
        assert_eq!(stat(&changed, &tree, 19), 20);
        assert!(changed == target, "independent replacement for Rare={rare}");
        assert!(apply(&changed, affix(1, Some(379), true)) == changed);
        assert!(apply(&changed, affix(1, Some(378), true)) == source);
    }
}

#[invariant_test]
fn replacing_an_id_only_strength_suffix_inserts_the_missing_effect_in_order() {
    let tree = HuffmanTree::new();
    let base = insert(manufacture_ring(Some(26), None), &tree);
    let staged = apply(&base, affix(1, Some(378), false));
    let view = EditorSession::from_bytes(&staged, "staged-strength.d2s")
        .unwrap()
        .project();
    assert_eq!(view.items[0].affix_slots[1].affix_id, Some(378));
    assert!(view.items[0].affix_slots[1].missing_options);

    let changed = apply(&staged, affix(1, Some(379), true));
    let target = insert(manufacture_ring(Some(26), Some(379)), &tree);
    assert_eq!(stat(&changed, &tree, 0), 5);
    assert!(changed == target);
}

#[invariant_test]
fn single_owner_strength_replacement_rejects_a_foreign_save_value() {
    let tree = HuffmanTree::new();
    let before = insert(manufacture_ring(Some(26), Some(378)), &tree);
    let mut session = EditorSession::from_bytes(&before, "free-strength.d2s").unwrap();
    assert!(
        session
            .apply_intent(UiIntent::SetAffixRangeStrict {
                item_index: 0,
                stat_id: 0,
                param: 0,
                strict: false,
            })
            .ok
    );
    let edited = session.apply_intent(UiIntent::MutateItemProperty {
        item_index: 0,
        stat_id: 0,
        delta: 5,
    });
    assert!(edited.ok, "{:?}", edited.rejection);
    let foreign = session.to_save_bytes().unwrap();
    assert_eq!(stat(&foreign, &tree, 0), 7);

    let mut session = EditorSession::from_bytes(&foreign, "foreign-strength.d2s").unwrap();
    let rejected = session.apply_intent(affix(1, Some(379), true));
    assert!(!rejected.ok);
    assert_eq!(
        rejected.rejection.unwrap().raw_code,
        "affix_scalar_owner_unresolved"
    );
    assert!(session.to_save_bytes().unwrap() == foreign);
}

#[invariant_test]
fn forge_owned_scalar_transitions_match_independent_magic_and_rare_rings() {
    let tree = HuffmanTree::new();
    let mut failures = Vec::new();
    for rare in [false, true] {
        let make = |suffix: Option<i32>| {
            let item = if rare {
                manufacture_ring_kind(ManufactureKind::ManufactureRare {
                    prefix_ids: vec![26],
                    suffix_ids: suffix.into_iter().collect(),
                })
            } else {
                manufacture_ring(Some(26), suffix)
            };
            insert(item, &tree)
        };
        let prefix_only = make(None);
        let strength = make(Some(378));
        let dexterity = make(Some(52));
        let staged = apply(&prefix_only, affix(1, Some(378), false));
        for (mode, source, suffix, expected) in [
            ("attach", &prefix_only, Some(378), &strength),
            ("clear", &strength, None, &prefix_only),
            ("different key", &strength, Some(52), &dexterity),
            ("fill same ID", &staged, Some(378), &strength),
        ] {
            let mut session = EditorSession::from_bytes(source, "scalar-transition.d2s").unwrap();
            let changed = session.apply_intent(affix(1, suffix, true));
            assert!(changed.ok, "{mode} Rare={rare}: {:?}", changed.rejection);
            let save = session.to_save_bytes().unwrap();
            assert_eq!(stat(&save, &tree, 19), 20);
            let repeated = apply(&save, affix(1, suffix, true));
            let undo = session.apply_intent(UiIntent::Undo);
            assert!(undo.ok, "{mode} Rare={rare}: {:?}", undo.rejection);
            if &save != expected || repeated != save || session.to_save_bytes().unwrap() != *source
            {
                failures.push((rare, mode));
            }
            if mode == "different key" && apply(&save, affix(1, Some(378), true)) != *source {
                failures.push((rare, "reverse different key"));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "non-symmetric transitions: {failures:?}"
    );
}

#[invariant_test]
fn forge_does_not_claim_an_existing_unrelated_key_during_scalar_selection() {
    let tree = HuffmanTree::new();
    let cases = [(None, 0, 7, 378), (Some(378), 2, 4, 52)];
    for (old_suffix, foreign_key, value, new_suffix) in cases {
        let base = insert(manufacture_ring(Some(26), old_suffix), &tree);
        let foreign = apply(
            &base,
            UiIntent::AddItemProperty {
                item_index: 0,
                stat_id: foreign_key,
                value,
                param: 0,
            },
        );
        assert_eq!(stat(&foreign, &tree, foreign_key as u32), value);

        let mut session = EditorSession::from_bytes(&foreign, "occupied-affix-key.d2s").unwrap();
        let rejected = session.apply_intent(affix(1, Some(new_suffix), true));
        assert!(!rejected.ok);
        assert_eq!(
            rejected.rejection.unwrap().raw_code,
            "affix_scalar_owner_unresolved"
        );
        assert!(session.to_save_bytes().unwrap() == foreign);
    }
}
