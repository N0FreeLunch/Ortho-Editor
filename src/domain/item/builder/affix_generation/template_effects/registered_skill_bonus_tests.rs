use super::*;
use crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES;
use d2r_macros::settled_contract_test;
fn source(id: u32) -> AffixCreationModifier {
    let m = UNIQUE_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == id)
        .unwrap()
        .primary
        .iter()
        .find(|m| m.code == "oskill")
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
fn registered_skill_bonus_uses_resolved_keys_and_target_widths() {
    for (id, skill, value) in [(353, 41, 18), (365, 230, 14), (415, 411, 1)] {
        let mut m = source(id);
        for integer in [false, true] {
            if integer {
                m.source_param = AffixParameter::Integer(i64::from(skill));
            }
            let p = registered_skill_bonus_property(&m, &AffixRoll::Maximum)
                .unwrap()
                .unwrap();
            assert_eq!(
                (p.stat_id, p.param, p.value, p.raw_value),
                (97, skill, value, value)
            );
        }
    }
}
#[settled_contract_test]
fn registered_skill_bonus_rejects_unresolved_malformed_and_overflow_operands() {
    for case in 0..11 {
        let mut m = source(353);
        match case {
            0 => m.source_param = AffixParameter::Missing,
            1 => m.source_param = AffixParameter::Text(" "),
            2 => m.source_param = AffixParameter::Integer(42),
            3 => m.resolved_parameter = None,
            4 => m.resolved_parameter = Some(99999),
            5 => m.source_min = Some(0),
            6..=8 => {
                let original = &m.property_functions[0];
                let mut f = crate::data::affix_construction::AffixPropertyFunction {
                    slot: original.slot,
                    function: original.function,
                    set_function: original.set_function,
                    stat_name: original.stat_name,
                    value: original.value,
                };
                if case == 6 {
                    f.stat_name = Some("wrong");
                }
                if case == 7 {
                    f.slot = 2;
                }
                if case == 8 {
                    f.value = AffixParameter::Integer(41);
                }
                m.property_functions = Box::leak(vec![f].into_boxed_slice());
            }
            9 | 10 => {
                let original = &m.stats[0];
                let mut s = crate::data::affix_construction::AffixCreationStat {
                    stat_id: original.stat_id,
                    min: original.min,
                    max: original.max,
                    param: original.param,
                    function: original.function,
                    set_function: original.set_function,
                };
                if case == 9 {
                    s.param = 42;
                } else {
                    s.min = 64;
                    s.max = 64;
                    m.source_min = Some(64);
                    m.source_max = Some(64);
                }
                m.stats = Box::leak(vec![s].into_boxed_slice());
            }
            _ => unreachable!(),
        }
        assert!(
            registered_skill_bonus_property(&m, &AffixRoll::Minimum).is_err(),
            "case {case}"
        );
    }
}
#[settled_contract_test]
fn registered_skill_bonus_preserves_peer_keys_and_dedicated_roles() {
    let m = source(355);
    let mut output = BTreeMap::from([((97, 224), 6), ((107, 223), 1), ((151, 223), 2)]);
    assert!(apply_registered_skill_bonus(&mut output, &m, &AffixRoll::Maximum).unwrap());
    assert_eq!(
        output,
        BTreeMap::from([
            ((97, 223), 6),
            ((97, 224), 6),
            ((107, 223), 1),
            ((151, 223), 2)
        ])
    );
    let before = output.clone();
    assert!(apply_registered_skill_bonus(&mut output, &m, &AffixRoll::Minimum).is_err());
    assert_eq!(output, before);
    for code in [
        policy::SINGLE_SKILL_PROPERTY.0,
        policy::RUNEWORD_AURA_PROPERTY.0,
        policy::SKILL_TAB_PROPERTY.0,
    ] {
        let mut dedicated = source(353);
        dedicated.code = code;
        assert!(
            registered_skill_bonus_property(&dedicated, &AffixRoll::Minimum)
                .unwrap()
                .is_none()
        );
    }
}
