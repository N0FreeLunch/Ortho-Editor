use super::*;
use crate::domain::item::{ItemHeader, RecordedBit, entity::D2rV3AuxiliaryData};
use d2r_macros::settled_contract_test;

fn base(code: &str) -> ItemBuilder {
    ItemBuilder::new()
        .code(code)
        .header(ItemHeader {
            is_identified: true,
            is_compact: false,
            version: 101,
            flags: 8388624,
            ..Default::default()
        })
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(0),
            ..Default::default()
        })
}

#[settled_contract_test]
fn runeword_template_builds_ordered_children_and_source_class_parameter() {
    let item = base("xrs")
        .identity(21, 49)
        .quality(ItemQuality::Normal)
        .generated_runeword_template(2, 20509, &AffixRoll::Maximum)
        .unwrap()
        .build();
    let ordered: Vec<_> = item
        .socketed_items
        .iter()
        .map(|rune| (rune.body.code.trim(), rune.header.mode, rune.header.x))
        .collect();
    assert_eq!(ordered, [("r15", 6, 0), ("r13", 6, 1), ("r08", 6, 2)]);
    assert_eq!(item.runeword_id, Some(20509));
    assert_eq!(item.sockets, Some(3));
    assert_eq!(item.num_socketed_items, 3);
    assert_eq!(
        item.body.d2r_v3_auxiliary.as_ref().unwrap().filled_sockets,
        3
    );
    assert!(item.properties_complete);
    assert_eq!(
        item.properties
            .iter()
            .map(|p| p.stat_id)
            .collect::<Vec<_>>(),
        [511]
    );
    assert_eq!(item.stats.runeword_attributes, item.runeword_attributes);
    assert_eq!(
        item.runeword_attributes
            .iter()
            .map(|p| (p.stat_id, p.param, p.value))
            .collect::<Vec<_>>(),
        [
            (17, 0, 60),
            (18, 0, 60),
            (83, 7, 2),
            (198, 25551, 10),
            (201, 24778, 2),
            (511, 0, 0)
        ]
    );
}

#[settled_contract_test]
fn runeword_template_checks_id_namespaces_eligibility_and_capacity() {
    let host = || base("xrs").identity(21, 49).quality(ItemQuality::Normal);
    let min = AffixRoll::Minimum;
    failure(
        host().generated_runeword_template(2, 2, &min),
        "runeword_saved_id_mismatch",
    );
    failure(
        host().generated_runeword_template(0, 20509, &min),
        "runeword_saved_id_mismatch",
    );
    failure(
        host().generated_runeword_template(1, 1234, &min),
        "rejected_runeword_template",
    );
    failure(
        base("cap")
            .identity(21, 49)
            .quality(ItemQuality::Normal)
            .generated_runeword_template(2, 20509, &min),
        "ineligible_runeword_host",
    );
    failure(
        host()
            .quality(ItemQuality::Magic)
            .generated_runeword_template(2, 20509, &min),
        "unsupported_runeword_host",
    );
    failure(
        base("xrs")
            .quality(ItemQuality::Normal)
            .generated_runeword_template(2, 20509, &min),
        "runeword_socket_capacity",
    );
    let mut wrong_socket_count = host().build();
    wrong_socket_count.set_sockets(2);
    failure(
        ItemBuilder::with_item(wrong_socket_count).generated_runeword_template(2, 20509, &min),
        "runeword_socket_capacity",
    );
    let invalid_roll = AffixRoll::Values(vec![(1, 10), (2, 10), (3, 2), (4, 60)]);
    failure(
        host().generated_runeword_template(2, 20509, &invalid_roll),
        "roll_out_of_range",
    );
}
fn minimum(id: u16) -> AffixChoice {
    AffixChoice::new(id, AffixRoll::Minimum)
}
fn exact(id: u16, value: i32) -> AffixChoice {
    AffixChoice::new(id, AffixRoll::Values(vec![(1, value)]))
}
fn scalar(builder: ItemBuilder, id: u32) -> i32 {
    builder
        .build()
        .properties
        .into_iter()
        .find(|p| p.stat_id == id)
        .unwrap()
        .value
}
fn failure(result: Result<ItemBuilder, AffixGenerationError>, code: &str) {
    assert_eq!(result.unwrap_err().code, code);
}

#[settled_contract_test]
fn ordinary_affix_rolls_use_current_source_not_stale_affix_table() {
    assert_eq!(
        scalar(
            base("cap")
                .generated_magic_affixes(Some(minimum(304)), None)
                .unwrap(),
            9
        ),
        3
    );
    assert_eq!(
        scalar(
            base("cap")
                .generated_magic_affixes(Some(AffixChoice::new(304, AffixRoll::Maximum)), None)
                .unwrap(),
            9
        ),
        5
    );
    assert_eq!(
        scalar(
            base("cap")
                .generated_magic_affixes(Some(exact(304, 4)), None)
                .unwrap(),
            9
        ),
        4
    );
    let ring = base("rin")
        .generated_magic_affixes(None, Some(minimum(740)))
        .unwrap()
        .build();
    assert_eq!((ring.magic_prefix, ring.magic_suffix), (Some(0), Some(740)));
    assert_eq!(
        ring.properties
            .iter()
            .map(|p| (p.stat_id, p.value))
            .collect::<Vec<_>>(),
        vec![(1, 1), (511, 0)]
    );
}

#[settled_contract_test]
fn rare_affixes_generate_sorted_complete_properties_and_parameter_bound_repair() {
    let item = base("cap")
        .generated_rare_affixes(
            [168, 61],
            [
                Some(exact(144, 27)),
                Some(minimum(740)),
                Some(minimum(304)),
                Some(minimum(402)),
                None,
                None,
            ],
        )
        .unwrap()
        .build();
    assert_eq!(
        item.properties
            .iter()
            .map(|p| (p.stat_id, p.param, p.value))
            .collect::<Vec<_>>(),
        vec![(1, 0, 1), (9, 0, 3), (16, 0, 27), (252, 0, 3), (511, 0, 0)]
    );
    assert_eq!(item.properties, item.stats.properties);
    assert!(item.properties_complete);
    assert_eq!(
        item.rare_affixes,
        [Some(144), Some(740), Some(304), Some(402), None, None]
    );
}

#[settled_contract_test]
fn jewel_damage_dispatch_has_all_three_channels_and_correlated_roll() {
    let item = base("jew")
        .generated_magic_affixes(Some(exact(415, 13)), Some(exact(232, 3)))
        .unwrap()
        .build();
    assert_eq!(
        item.properties
            .iter()
            .map(|p| (p.stat_id, p.value))
            .collect::<Vec<_>>(),
        vec![(21, 3), (23, 3), (45, 13), (159, 3), (511, 0)]
    );
}

#[settled_contract_test]
fn exact_rolls_reject_missing_extra_duplicate_and_out_of_bounds_values() {
    for roll in [
        AffixRoll::Values(vec![]),
        AffixRoll::Values(vec![(2, 3)]),
        AffixRoll::Values(vec![(1, 3), (1, 4)]),
        AffixRoll::Values(vec![(1, 3), (2, 3)]),
    ] {
        failure(
            base("cap").generated_magic_affixes(Some(AffixChoice::new(304, roll)), None),
            "invalid_roll_slots",
        );
    }
    for value in [2, 6] {
        failure(
            base("cap").generated_magic_affixes(Some(exact(304, value)), None),
            "roll_out_of_range",
        );
    }
}

#[settled_contract_test]
fn unknown_rejected_empty_and_ineligible_selections_are_errors() {
    failure(
        base("rin").generated_magic_affixes(Some(minimum(u16::MAX)), None),
        "unknown_affix",
    );
    failure(
        base("rin").generated_magic_affixes(Some(minimum(0)), None),
        "rejected_definition",
    );
    failure(
        base("rin").generated_magic_affixes(None, None),
        "empty_selection",
    );
    failure(
        base("rin").generated_magic_affixes(Some(minimum(144)), None),
        "ineligible_item_type",
    );
}

#[settled_contract_test]
fn rare_slots_reject_duplicate_groups_and_magic_only_definitions() {
    failure(
        base("cap").generated_rare_affixes(
            [1, 1],
            [
                Some(minimum(144)),
                None,
                Some(minimum(144)),
                None,
                None,
                None,
            ],
        ),
        "duplicate_affix_group",
    );
    let id = AFFIX_CREATION_DEFINITIONS
        .iter()
        .find(|a| a.kind == "prefix" && a.spawnable && !a.rare)
        .unwrap()
        .id as u16;
    failure(
        base("cap")
            .generated_rare_affixes([1, 1], [Some(minimum(id)), None, None, None, None, None]),
        "not_rare_eligible",
    );
}

#[settled_contract_test]
fn unidentified_and_incompatible_owners_cannot_enter_generation() {
    for change in 0..5 {
        let mut item = base("rin").build();
        match change {
            0 => item.header.is_identified = false,
            1 => item.header.is_compact = true,
            2 => item.header.save_is_alpha = true,
            3 => item.body.d2r_v3_auxiliary = None,
            _ => item.header.is_runeword = true,
        }
        failure(
            ItemBuilder::with_item(item).generated_magic_affixes(None, Some(minimum(740))),
            "unsupported_item_context",
        );
    }
    failure(
        base("????").generated_magic_affixes(None, Some(minimum(740))),
        "unknown_item_code",
    );
}

#[settled_contract_test]
fn charged_suffix_supports_fixed_and_item_level_derived_operands() {
    let lightning = base("ssd")
        .identity(21, 99)
        .generated_magic_affixes(None, Some(minimum(438)))
        .unwrap()
        .build();
    let charges = lightning
        .properties
        .iter()
        .find(|p| p.stat_id == 204)
        .unwrap();
    assert!(matches!(
        charges.semantics(),
        Some(
            crate::domain::stats::semantics::PropertySemantics::ChargedSkill {
                skill_id: 49,
                level: 1,
                current_charges: 50,
                max_charges: 50,
                ..
            }
        )
    ));
    let item = base("sbw")
        .identity(21, 99)
        .generated_magic_affixes(None, Some(minimum(458)))
        .unwrap()
        .build();
    let charges = item.properties.iter().find(|p| p.stat_id == 204).unwrap();
    assert_eq!((charges.param, charges.value), (394, 67 * 256 + 9));

    for (ilvl, level, capacity) in [(41, 1, 22), (42, 2, 25)] {
        let generated = base("rin")
            .identity(21, ilvl)
            .generated_magic_affixes(None, Some(AffixChoice::new(515, AffixRoll::Maximum)))
            .unwrap()
            .build();
        let charges = generated
            .properties
            .iter()
            .find(|p| p.stat_id == 204)
            .unwrap();
        assert_eq!(
            (charges.param, charges.value),
            (45 * 64 + level, capacity * 257)
        );
    }
    failure(
        base("rin")
            .identity(21, 0)
            .generated_magic_affixes(None, Some(minimum(515))),
        "invalid_charged_skill_operands",
    );
    failure(
        base("rin")
            .identity(21, 28)
            .generated_magic_affixes(None, Some(exact(515, 2))),
        "roll_out_of_range",
    );
    failure(
        base("rin")
            .identity(21, 28)
            .generated_magic_affixes(None, Some(exact(515, 23))),
        "roll_out_of_range",
    );
}

#[settled_contract_test]
fn skill_tabs_pack_source_slots_before_identifying_property_owners() {
    let packed = [
        0, 1, 2, 8, 9, 10, 16, 17, 18, 24, 25, 26, 32, 33, 34, 40, 41, 42, 48, 49, 50, 56, 57, 58,
    ];
    for (source, saved) in packed.into_iter().enumerate() {
        assert_eq!(policy::v3_skill_tab_parameter(source as u32), Some(saved));
    }
    assert_eq!(policy::v3_skill_tab_parameter(24), None);
    assert_eq!(policy::v3_skill_tab_parameter(u32::MAX), None);

    let leoric = UNIQUE_CREATION_TEMPLATES
        .iter()
        .find(|row| row.id == 141)
        .unwrap();
    let mut tabs = leoric
        .primary
        .iter()
        .filter(|modifier| modifier.code == "skilltab");
    let summoning = tabs.next().unwrap();
    let poison_and_bone = tabs.next().unwrap();
    let mut actual = BTreeMap::new();
    for modifier in [summoning, poison_and_bone] {
        assert!(
            template_effects::apply_parameterized_skill(
                &mut actual,
                modifier,
                &AffixRoll::Minimum,
                CreationFamily::Unique
            )
            .unwrap()
        );
    }
    assert_eq!(actual, BTreeMap::from([((188, 17), 2), ((188, 18), 2)]));
    assert_eq!(
        template_effects::apply_parameterized_skill(
            &mut actual,
            summoning,
            &AffixRoll::Minimum,
            CreationFamily::Unique
        )
        .unwrap_err()
        .code,
        "overlapping_skill_effect"
    );
}

#[settled_contract_test]
fn unique_template_keeps_correlated_damage_and_packs_trigger_operands() {
    use crate::domain::stats::semantics::decode_skill_param;

    for (roll, expected) in [(AffixRoll::Minimum, 150), (AffixRoll::Maximum, 190)] {
        let item = base("")
            .generated_unique_template(129, &roll)
            .unwrap()
            .build();
        let prop = |id| item.properties.iter().find(|p| p.stat_id == id).unwrap();
        assert_eq!(item.code, "9ha ");
        assert_eq!(item.header.quality, Some(ItemQuality::Unique));
        assert_eq!(item.unique_id, Some(129));
        assert_eq!((prop(17).value, prop(18).value), (expected, expected));
        assert_eq!(
            (prop(54).value, prop(55).value, prop(56).value),
            (40, 40, 50)
        );
        assert_eq!(
            (prop(198).value, decode_skill_param(prop(198).param)),
            (10, (45, 10))
        );
        assert_eq!(
            (prop(201).value, decode_skill_param(prop(201).param)),
            (10, (44, 5))
        );
        assert_eq!(item.stats.properties, item.properties);
    }
}

#[settled_contract_test]
fn unique_template_rejects_mismatched_base_and_unresolved_input() {
    let min = AffixRoll::Minimum;
    failure(
        base("cap").generated_unique_template(129, &min),
        "template_base_mismatch",
    );
    failure(
        base("").generated_unique_template(4096, &min),
        "template_id_width",
    );
    failure(
        base("").generated_unique_template(4000, &min),
        "unknown_unique_template",
    );
    let (id, _) = UNIQUE_CREATION_REJECTIONS[0];
    failure(
        base("").generated_unique_template(id as u16, &min),
        "rejected_unique_template",
    );
    let mut unidentified = base("").build();
    unidentified.header.is_identified = false;
    failure(
        ItemBuilder::with_item(unidentified).generated_unique_template(129, &min),
        "unsupported_item_context",
    );
}

#[settled_contract_test]
fn unique_composite_effects_reject_invalid_rolls_operands_and_overlap() {
    let source = UNIQUE_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == 129)
        .unwrap();
    let hit = &source.primary[4];
    let bad_level = AffixCreationModifier {
        source_max: Some(64),
        ..*hit
    };
    let mut props = BTreeMap::new();
    assert_eq!(
        template_effects::apply(&mut props, &bad_level, &AffixRoll::Minimum)
            .unwrap_err()
            .code,
        "invalid_trigger_operands"
    );
    assert!(props.is_empty());
    assert_eq!(
        template_effects::apply(&mut props, hit, &AffixRoll::Values(vec![(5, 5)]))
            .unwrap_err()
            .code,
        "roll_out_of_range"
    );
    for (index, error) in [
        (0, "overlapping_cold_damage"),
        (4, "overlapping_trigger"),
        (6, "overlapping_enhanced_damage"),
    ] {
        let modifier = &source.primary[index];
        assert!(template_effects::apply(&mut props, modifier, &AffixRoll::Minimum).unwrap());
        let before = props.clone();
        assert_eq!(
            template_effects::apply(&mut props, modifier, &AffixRoll::Maximum)
                .unwrap_err()
                .code,
            error
        );
        assert_eq!(props, before);
    }
}

#[settled_contract_test]
fn set_template_constructs_base_primary_and_numbered_bonuses() {
    let rolls = SetTemplateRoll {
        primary: AffixRoll::Values(vec![(1, 20), (2, 10)]),
        bonuses: [
            AffixRoll::Values(vec![(1, 50)]),
            AffixRoll::Values(vec![(1, 10)]),
            AffixRoll::Minimum,
            AffixRoll::Minimum,
            AffixRoll::Minimum,
        ],
    };
    let item = base("").generated_set_template(57, &rolls).unwrap().build();
    let values = |list: &[ItemProperty]| {
        list.iter()
            .map(|p| (p.stat_id, p.value))
            .collect::<Vec<_>>()
    };
    assert_eq!(item.code, "tgl ");
    assert_eq!(item.header.quality, Some(ItemQuality::Set));
    assert_eq!(item.unique_id, Some(57));
    assert_eq!(values(&item.properties), [(7, 20), (93, 10), (511, 0)]);
    assert_eq!(item.stats.properties, item.properties);
    assert_eq!(item.stats.set_attributes, item.set_attributes);
    assert_eq!(item.set_list_count, 2);
    assert_eq!(values(&item.set_attributes[0]), [(19, 50), (511, 0)]);
    assert_eq!(values(&item.set_attributes[1]), [(2, 10), (511, 0)]);
    assert_eq!(
        item.body.d2r_v3_auxiliary.unwrap().set_property_flags,
        Some([true, true, false, false, false])
    );
}

#[settled_contract_test]
fn set_template_rejects_unrelated_bases_activation_modes_and_unknown_effects() {
    let rolls = SetTemplateRoll::default();
    failure(
        base("cap").generated_set_template(57, &rolls),
        "template_base_mismatch",
    );
    failure(
        base("").generated_set_template(4000, &rolls),
        "unknown_set_template",
    );
    failure(
        base("").generated_set_template(4096, &rolls),
        "template_id_width",
    );
    for id in [0, 2, 88] {
        failure(
            base("").generated_set_template(id, &rolls),
            "unsupported_set_activation",
        );
    }
    failure(
        base("").generated_set_template(134, &rolls),
        "unsupported_property_function",
    );
    let mut item = base("").build();
    item.header.is_identified = false;
    failure(
        ItemBuilder::with_item(item).generated_set_template(57, &rolls),
        "unsupported_item_context",
    );
}

#[settled_contract_test]
fn set_template_validates_rolls_in_each_list() {
    let mut rolls = SetTemplateRoll::default();
    rolls.bonuses[0] = AffixRoll::Values(vec![(1, 49)]);
    failure(
        base("").generated_set_template(57, &rolls),
        "roll_out_of_range",
    );
    rolls.bonuses[0] = AffixRoll::Minimum;
    rolls.bonuses[2] = AffixRoll::Values(vec![(1, 10)]);
    failure(
        base("").generated_set_template(57, &rolls),
        "invalid_roll_slots",
    );
}

#[settled_contract_test]
fn set_template_retains_sparse_source_slots_and_rejects_defaulted_effects() {
    let rolls = SetTemplateRoll::default();
    let sparse = base("").generated_set_template(89, &rolls).unwrap().build();
    assert_eq!(sparse.set_list_count, 1);
    assert_eq!(
        sparse.body.d2r_v3_auxiliary.unwrap().set_property_flags,
        Some([false, true, false, false, false])
    );
    // This source row provides an attack-rating parameter for a scalar function, with no bounds.
    failure(
        base("").generated_set_template(128, &rolls),
        "missing_source_value",
    );
}

#[settled_contract_test]
fn poison_affix_keeps_rate_and_duration_separate() {
    for roll in [
        AffixRoll::Minimum,
        AffixRoll::Maximum,
        AffixRoll::Values(vec![(1, 103)]),
    ] {
        let item = base("jew")
            .generated_magic_affixes(None, Some(AffixChoice::new(239, roll)))
            .unwrap()
            .build();
        assert_eq!(
            item.properties
                .iter()
                .map(|p| (p.stat_id, p.value))
                .collect::<Vec<_>>(),
            vec![(57, 103), (58, 103), (59, 50), (511, 0)]
        );
    }
    failure(
        base("jew").generated_magic_affixes(None, Some(exact(239, 50))),
        "roll_out_of_range",
    );
}

#[settled_contract_test]
fn poison_tuple_validation_refuses_incomplete_channels_and_stacking() {
    let modifier = &definition("suffix", 239).unwrap().modifiers[0];
    let incomplete = AffixCreationModifier {
        stats: &modifier.stats[..2],
        ..*modifier
    };
    let mut result = BTreeMap::new();
    assert_eq!(
        add_poison_damage(&mut result, &incomplete, &AffixRoll::Minimum)
            .unwrap_err()
            .code,
        "unsupported_damage_shape"
    );
    assert!(result.is_empty());
    add_poison_damage(&mut result, modifier, &AffixRoll::Minimum).unwrap();
    let original = result.clone();
    assert_eq!(
        add_poison_damage(&mut result, modifier, &AffixRoll::Maximum)
            .unwrap_err()
            .code,
        "overlapping_poison_damage"
    );
    assert_eq!(result, original);
}

#[settled_contract_test]
fn encoded_values_and_parameters_cannot_overflow_or_be_truncated() {
    assert_eq!(
        encoded_property(1, 1, 1).unwrap_err().code,
        "encoding_range"
    );
    assert_eq!(
        encoded_property(1, 0, i32::MAX).unwrap_err().code,
        "encoding_range"
    );
    assert_eq!(
        encoded_property(u32::MAX, 0, 0).unwrap_err().code,
        "unknown_stat"
    );
    assert_eq!(encoded_property(1, 0, 1).unwrap().raw_value, 33);
}

#[settled_contract_test]
fn generation_clears_replay_and_synchronizes_aliases_with_repeatable_output() {
    let mut old = base("rin").identity(123, 4).build();
    old.bits.push(RecordedBit {
        bit: true,
        offset: 0,
    });
    let item = ItemBuilder::with_item(old)
        .generated_magic_affixes(None, Some(minimum(740)))
        .unwrap()
        .build();
    assert!(item.bits.is_empty());
    assert_eq!((item.id, item.level), (Some(123), Some(4)));
    assert_eq!(item.properties, item.stats.properties);
    let again = ItemBuilder::with_item(item.clone())
        .generated_magic_affixes(None, Some(minimum(740)))
        .unwrap()
        .build();
    assert_eq!(again.properties, item.properties);
    assert_eq!(again.header, item.header);
}
