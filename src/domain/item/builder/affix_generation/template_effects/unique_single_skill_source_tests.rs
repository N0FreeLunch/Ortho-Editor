use super::*;
use crate::data::affix_construction::{AffixCreationStat, AffixPropertyFunction};
use crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES;
use d2r_macros::invariant_test;

fn source() -> &'static AffixCreationModifier {
    UNIQUE_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == 310)
        .unwrap()
        .primary
        .iter()
        .find(|s| s.code == policy::SINGLE_SKILL_PROPERTY.0)
        .unwrap()
}
fn check_rejected(source: &AffixCreationModifier) {
    let mut out = BTreeMap::from([((39, 0), 45)]);
    let before = out.clone();
    assert!(
        apply_parameterized_skill(
            &mut out,
            source,
            &AffixRoll::Maximum,
            CreationFamily::Unique
        )
        .is_err()
    );
    assert_eq!(out, before);
}
#[invariant_test]
fn unique_single_skill_all_source_keys_keep_text_integer_and_endpoint_parity() {
    let sources: Vec<_> = UNIQUE_CREATION_TEMPLATES
        .iter()
        .flat_map(|t| t.primary.iter())
        .filter(|s| s.code == policy::SINGLE_SKILL_PROPERTY.0)
        .collect();
    assert_eq!(sources.len(), 91);
    assert_eq!(
        sources
            .iter()
            .filter(|s| matches!(s.source_param, AffixParameter::Text(_)))
            .count(),
        27
    );
    for source in sources {
        for (roll, value) in [
            (AffixRoll::Minimum, source.source_min.unwrap()),
            (AffixRoll::Maximum, source.source_max.unwrap()),
        ] {
            let key = (107, source.resolved_parameter.unwrap());
            let mut out = BTreeMap::from([((39, 0), 45)]);
            assert!(
                apply_parameterized_skill(&mut out, source, &roll, CreationFamily::Unique)
                    .unwrap()
            );
            assert_eq!(out, BTreeMap::from([((39, 0), 45), (key, value)]));
            let mut integer = copy_modifier(source);
            integer.source_param = AffixParameter::Integer(i64::from(key.1));
            let mut counterpart = BTreeMap::from([((39, 0), 45)]);
            assert!(
                apply_parameterized_skill(
                    &mut counterpart,
                    &integer,
                    &roll,
                    CreationFamily::Unique
                )
                .unwrap()
            );
            assert_eq!(counterpart, out);
        }
    }
}
#[invariant_test]
fn unique_single_skill_malformed_operands_reject_without_partial_output() {
    let original = source();
    for source in [
        AffixCreationModifier {
            source_param: AffixParameter::Missing,
            ..copy_modifier(original)
        },
        AffixCreationModifier {
            source_param: AffixParameter::Text(" \t"),
            ..copy_modifier(original)
        },
        AffixCreationModifier {
            resolved_parameter: None,
            ..copy_modifier(original)
        },
        AffixCreationModifier {
            source_min: Some(0),
            ..copy_modifier(original)
        },
        AffixCreationModifier {
            source_min: Some(3),
            ..copy_modifier(original)
        },
        AffixCreationModifier {
            source_param: AffixParameter::Integer(233),
            ..copy_modifier(original)
        },
    ] {
        check_rejected(&source);
    }
    for stat in [
        AffixCreationStat {
            stat_id: 108,
            ..original.stats[0]
        },
        AffixCreationStat {
            param: 233,
            ..original.stats[0]
        },
        AffixCreationStat {
            min: 2,
            ..original.stats[0]
        },
    ] {
        let stats = Box::leak(Box::new([stat]));
        check_rejected(&AffixCreationModifier {
            stats,
            ..copy_modifier(original)
        });
    }
    for function in [
        AffixPropertyFunction {
            function: Some(19),
            ..original.property_functions[0]
        },
        AffixPropertyFunction {
            stat_name: Some("wrong_stat_name"),
            ..original.property_functions[0]
        },
        AffixPropertyFunction {
            stat_name: None,
            ..original.property_functions[0]
        },
    ] {
        let property_functions = Box::leak(Box::new([function]));
        check_rejected(&AffixCreationModifier {
            property_functions,
            ..copy_modifier(original)
        });
    }
    let too_wide = Box::leak(Box::new([AffixCreationStat {
        max: 8,
        ..original.stats[0]
    }]));
    check_rejected(&AffixCreationModifier {
        source_max: Some(8),
        stats: too_wide,
        ..copy_modifier(original)
    });
    for skill in [0, 512] {
        let stats = Box::leak(Box::new([AffixCreationStat {
            param: skill,
            ..original.stats[0]
        }]));
        check_rejected(&AffixCreationModifier {
            source_param: AffixParameter::Integer(i64::from(skill)),
            resolved_parameter: Some(skill),
            stats,
            ..copy_modifier(original)
        });
    }
}
#[invariant_test]
fn unique_single_skill_ownership_and_unrelated_family_guards_remain_explicit() {
    let source = source();
    let key = (107, source.resolved_parameter.unwrap());
    let mut out = BTreeMap::from([((39, 0), 45), (key, 1)]);
    let before = out.clone();
    assert_eq!(
        apply_parameterized_skill(
            &mut out,
            source,
            &AffixRoll::Minimum,
            CreationFamily::Unique
        )
        .unwrap_err()
        .code,
        "overlapping_skill_effect"
    );
    assert_eq!(out, before);
    for family in [CreationFamily::Unique, CreationFamily::Set] {
        let mut out = BTreeMap::new();
        assert!(
            apply_parameterized_skill(&mut out, source, &AffixRoll::Minimum, family).unwrap()
        );
        assert_eq!(out, BTreeMap::from([(key, 1)]));
    }
    for family in [
        CreationFamily::Affix {
            item_level: Some(99),
            item_code: "drb",
        },
        CreationFamily::Runeword,
        CreationFamily::Crafted,
        CreationFamily::AutoMagic,
    ] {
        let mut out = before.clone();
        assert!(
            !apply_parameterized_skill(&mut out, source, &AffixRoll::Minimum, family).unwrap()
        );
        assert_eq!(out, before);
    }
    let template = UNIQUE_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == 310)
        .unwrap();
    let tab = template
        .primary
        .iter()
        .find(|s| s.code == policy::SKILL_TAB_PROPERTY.0)
        .unwrap();
    let text = AffixCreationModifier {
        source_param: AffixParameter::Text("tab-text-control"),
        ..copy_modifier(tab)
    };
    for family in [CreationFamily::Unique, CreationFamily::Set] {
        let mut out = before.clone();
        assert!(
            apply_parameterized_skill(&mut out, &text, &AffixRoll::Minimum, family).is_err()
        );
        assert_eq!(out, before);
    }
}
