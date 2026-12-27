use super::*;
use d2r_macros::invariant_test;

#[invariant_test]
fn template_groups_preserve_selected_affix_and_unused_layer_rules() {
    assert_eq!(AffixDamageGroup::GROUPS.len(), 5);
    for code in [
        policy::NORMAL_DAMAGE_PROPERTY_CODE,
        policy::AUTOMAGIC_MAGIC_DAMAGE.0,
    ] {
        assert!(AffixDamageGroup::for_code(code).is_none());
        assert!(AffixDamageGroup::for_template_code(code).is_some());
    }
    let set = SET_CREATION_TEMPLATES.iter().find(|t| t.id == 126).unwrap();
    let source = set
        .primary
        .iter()
        .find(|s| s.code == policy::ENHANCED_DAMAGE_PROPERTY.0)
        .unwrap();
    assert_eq!(source.source_param, AffixParameter::Integer(2));
    for roll in [AffixRoll::Minimum, AffixRoll::Maximum] {
        let output = ItemBuilder::template_damage_group_properties(source, &roll).unwrap();
        assert_eq!(
            output
                .iter()
                .map(|p| (p.stat_id, p.param, p.value))
                .collect::<Vec<_>>(),
            [(17, 0, 75), (18, 0, 75)]
        );
        assert!(ItemBuilder::selected_damage_group_properties(source, &roll).is_err());
    }
}

#[invariant_test]
fn template_decoder_rejects_incomplete_and_inconsistent_operands() {
    let unique = UNIQUE_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == 301)
        .unwrap();
    let magic = unique
        .primary
        .iter()
        .find(|s| s.code == policy::AUTOMAGIC_MAGIC_DAMAGE.0)
        .unwrap();
    for source in [
        AffixCreationModifier {
            source_min: None,
            ..*magic
        },
        AffixCreationModifier {
            source_min: Some(249),
            ..*magic
        },
        AffixCreationModifier {
            source_max: Some(249),
            ..*magic
        },
        AffixCreationModifier {
            source_param: AffixParameter::Integer(1),
            resolved_parameter: Some(1),
            ..*magic
        },
        AffixCreationModifier {
            code: "str",
            ..*magic
        },
    ] {
        assert!(
            ItemBuilder::template_damage_group_properties(&source, &AffixRoll::Minimum)
                .is_err()
        );
    }
    let cold = unique
        .primary
        .iter()
        .find(|s| s.code == policy::COLD_DAMAGE_PROPERTY_CODE)
        .unwrap();
    let missing = AffixCreationModifier {
        source_param: AffixParameter::Missing,
        resolved_parameter: None,
        ..*cold
    };
    assert!(
        ItemBuilder::template_damage_group_properties(&missing, &AffixRoll::Minimum).is_err()
    );
    let set = SET_CREATION_TEMPLATES.iter().find(|t| t.id == 126).unwrap();
    let ed = set
        .primary
        .iter()
        .find(|s| s.code == policy::ENHANCED_DAMAGE_PROPERTY.0)
        .unwrap();
    let inconsistent = AffixCreationModifier {
        resolved_parameter: Some(0),
        ..*ed
    };
    assert!(
        ItemBuilder::template_damage_group_properties(&inconsistent, &AffixRoll::Maximum)
            .is_err()
    );
}
