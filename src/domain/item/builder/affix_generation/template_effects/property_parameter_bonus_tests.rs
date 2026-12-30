use super::*;
use crate::data::affix_construction::{
    AFFIX_CREATION_DEFINITIONS, AffixCreationStat, AffixPropertyFunction,
};
use crate::data::{
    runeword_construction::RUNEWORD_CREATION_TEMPLATES,
    set_construction::SET_CREATION_TEMPLATES, unique_construction::UNIQUE_CREATION_TEMPLATES,
};
use d2r_macros::settled_contract_test;
fn source() -> AffixCreationModifier {
    let m = UNIQUE_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == 105)
        .unwrap()
        .primary
        .iter()
        .find(|m| m.code == "fireskill")
        .unwrap();
    AffixCreationModifier {
        slot: m.slot,
        code: m.code,
        source_min: m.source_min,
        source_max: m.source_max,
        source_param: m.source_param,
        resolved_parameter: m.resolved_parameter,
        stats: m.stats,
        property_functions: m.property_functions,
    }
}
#[settled_contract_test]
fn property_parameter_bonus_uses_the_registered_target_and_property_parameter() {
    let roles = [
        source(),
        {
            let m = SET_CREATION_TEMPLATES
                .iter()
                .find(|t| t.id == 25)
                .unwrap()
                .primary
                .first()
                .unwrap();
            AffixCreationModifier {
                slot: m.slot,
                code: m.code,
                source_min: m.source_min,
                source_max: m.source_max,
                source_param: m.source_param,
                resolved_parameter: m.resolved_parameter,
                stats: m.stats,
                property_functions: m.property_functions,
            }
        },
        {
            let m = RUNEWORD_CREATION_TEMPLATES
                .iter()
                .find(|t| t.id == 39)
                .unwrap()
                .effects
                .first()
                .unwrap();
            AffixCreationModifier {
                slot: m.slot,
                code: m.code,
                source_min: m.source_min,
                source_max: m.source_max,
                source_param: m.source_param,
                resolved_parameter: m.resolved_parameter,
                stats: m.stats,
                property_functions: m.property_functions,
            }
        },
    ];
    for (m, value) in roles.iter().zip([1, 1, 3]) {
        let p = class_skill_property(m, &AffixRoll::Minimum)
            .unwrap()
            .unwrap();
        assert_eq!(
            (p.stat_id, p.param, p.value, p.raw_value),
            (126, 1, value, value)
        );
    }
    let class = AFFIX_CREATION_DEFINITIONS
        .iter()
        .flat_map(|d| d.modifiers)
        .find(|m| {
            m.property_functions.iter().any(|f| {
                f.function == Some(policy::CLASS_SKILL_PROPERTY.0)
                    && f.value == AffixParameter::Integer(0)
            })
        })
        .unwrap();
    let p = class_skill_property(class, &AffixRoll::Minimum)
        .unwrap()
        .unwrap();
    assert_eq!((p.stat_id, p.param), (83, 0));
}
#[settled_contract_test]
fn property_parameter_bonus_rejects_malformed_roles_and_packed_overflow() {
    for scenario in 0..7 {
        let mut m = source();
        match scenario {
            0 => m.code = "unregistered",
            1 => m.source_param = AffixParameter::Integer(1),
            2 => m.source_min = Some(0),
            3 | 4 => {
                let f = &m.property_functions[0];
                m.property_functions = Box::leak(
                    vec![AffixPropertyFunction {
                        slot: f.slot,
                        function: f.function,
                        set_function: f.set_function,
                        stat_name: if scenario == 3 {
                            Some("wrong")
                        } else {
                            f.stat_name
                        },
                        value: if scenario == 4 {
                            AffixParameter::Integer(8)
                        } else {
                            f.value
                        },
                    }]
                    .into_boxed_slice(),
                );
            }
            5 => {
                let s = &m.stats[0];
                m.stats = Box::leak(
                    vec![AffixCreationStat {
                        stat_id: s.stat_id,
                        min: s.min,
                        max: s.max,
                        param: 1,
                        function: s.function,
                        set_function: s.set_function,
                    }]
                    .into_boxed_slice(),
                );
            }
            6 => {
                m.source_min = Some(8);
                m.source_max = Some(8);
                let s = &m.stats[0];
                m.stats = Box::leak(
                    vec![AffixCreationStat {
                        stat_id: s.stat_id,
                        min: 8,
                        max: 8,
                        param: 0,
                        function: s.function,
                        set_function: s.set_function,
                    }]
                    .into_boxed_slice(),
                );
            }
            _ => unreachable!(),
        }
        assert!(class_skill_property(&m, &AffixRoll::Minimum).is_err());
    }
}
#[settled_contract_test]
fn property_parameter_bonus_keeps_class_and_elemental_keys_separate_and_rejects_overlap() {
    let m = source();
    let mut output = BTreeMap::from([((83, 0), 1)]);
    assert!(apply_class_skill(&mut output, &m, &AffixRoll::Minimum).unwrap());
    assert_eq!(output, BTreeMap::from([((83, 0), 1), ((126, 1), 1)]));
    let before = output.clone();
    assert!(apply_class_skill(&mut output, &m, &AffixRoll::Minimum).is_err());
    assert_eq!(output, before);
}
