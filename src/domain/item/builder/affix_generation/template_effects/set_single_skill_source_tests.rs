use super::*;
use crate::data::affix_construction::{AffixCreationStat, AffixPropertyFunction};
use crate::data::set_construction::SET_CREATION_TEMPLATES;
use d2r_macros::settled_contract_test;
fn stat(s: &AffixCreationStat) -> AffixCreationStat {
    AffixCreationStat {
        stat_id: s.stat_id,
        min: s.min,
        max: s.max,
        param: s.param,
        function: s.function,
        set_function: s.set_function,
    }
}
fn function(f: &AffixPropertyFunction) -> AffixPropertyFunction {
    AffixPropertyFunction {
        slot: f.slot,
        function: f.function,
        set_function: f.set_function,
        stat_name: f.stat_name,
        value: f.value,
    }
}
fn sources() -> impl Iterator<Item = &'static AffixCreationModifier> {
    SET_CREATION_TEMPLATES
        .iter()
        .flat_map(|t| t.primary.iter())
        .filter(|m| m.code == policy::SINGLE_SKILL_PROPERTY.0)
}
#[settled_contract_test]
fn set_single_skill_source_preserves_three_resolved_keys_and_source_rolls() {
    let all: Vec<_> = sources().collect();
    assert_eq!(all.len(), 3);
    for m in all {
        for integer in [false, true] {
            let mut m = copy_modifier(m);
            if integer {
                m.source_param =
                    AffixParameter::Integer(i64::from(m.resolved_parameter.unwrap()));
            }
            let mut output = BTreeMap::from([((39, 0), 40)]);
            assert!(
                apply_parameterized_skill(
                    &mut output,
                    &m,
                    &AffixRoll::Maximum,
                    CreationFamily::Set
                )
                .unwrap()
            );
            assert_eq!(output.get(&(107, m.resolved_parameter.unwrap())), Some(&2));
            assert_eq!(output.get(&(39, 0)), Some(&40));
            let mut output = BTreeMap::new();
            assert!(
                apply_parameterized_skill(
                    &mut output,
                    &m,
                    &AffixRoll::Minimum,
                    CreationFamily::Set
                )
                .unwrap()
            );
            assert_eq!(output.values().copied().collect::<Vec<_>>(), vec![1]);
        }
    }
}
#[settled_contract_test]
fn set_single_skill_source_rejects_malformed_shapes_and_width_without_partial_output() {
    for case in 0..24 {
        let mut m = copy_modifier(sources().next().unwrap());
        let mut s = stat(&m.stats[0]);
        let mut f = function(&m.property_functions[0]);
        match case {
            0 => m.source_min = None,
            1 => m.source_max = None,
            2 => m.source_param = AffixParameter::Missing,
            3 => m.source_param = AffixParameter::Text(" "),
            4 => m.source_param = AffixParameter::Integer(62),
            5 => m.resolved_parameter = None,
            6 => {
                m.resolved_parameter = Some(512);
                m.source_param = AffixParameter::Integer(512);
                s.param = 512;
            }
            7 => s.param = 62,
            8 => s.stat_id = 151,
            9 => s.function = Some(1),
            10 => s.set_function = Some(1),
            11 => f.function = Some(1),
            12 => f.slot = 2,
            13 => f.set_function = Some(1),
            14 => f.stat_name = Some("wrong"),
            15 => f.value = AffixParameter::Integer(1),
            16 => m.source_min = Some(3),
            17 => s.min = 0,
            18 => s.max = 3,
            19 | 20 => {}
            21 => {
                m.source_min = Some(8);
                m.source_max = Some(8);
                s.min = 8;
                s.max = 8;
            }
            22 => {
                let key = SKILLS
                    .iter()
                    .find(|s| s.charclass.is_empty() && s.id < 512)
                    .unwrap()
                    .id;
                m.resolved_parameter = Some(key);
                m.source_param = AffixParameter::Integer(i64::from(key));
                s.param = key;
            }
            23 => {
                m.source_min = Some(0);
                s.min = 0;
            }
            _ => unreachable!(),
        }
        m.stats = Box::leak(
            if case == 19 {
                vec![stat(&s), s]
            } else {
                vec![s]
            }
            .into_boxed_slice(),
        );
        m.property_functions = Box::leak(
            if case == 20 {
                vec![function(&f), f]
            } else {
                vec![f]
            }
            .into_boxed_slice(),
        );
        let mut out = BTreeMap::from([((39, 0), 40)]);
        let before = out.clone();
        assert!(
            apply_parameterized_skill(&mut out, &m, &AffixRoll::Minimum, CreationFamily::Set)
                .is_err(),
            "case{case}"
        );
        assert_eq!(out, before, "case{case}");
    }
}
#[settled_contract_test]
fn set_single_skill_source_keeps_saved_key_ownership_and_other_family_guards() {
    let m = sources().next().unwrap();
    let mut out = BTreeMap::from([((39, 0), 40), ((107, m.resolved_parameter.unwrap()), 1)]);
    let before = out.clone();
    assert_eq!(
        apply_parameterized_skill(&mut out, m, &AffixRoll::Maximum, CreationFamily::Set)
            .unwrap_err()
            .code,
        "overlapping_skill_effect"
    );
    assert_eq!(out, before);
    assert_eq!(
        apply_parameterized_skill(&mut out, m, &AffixRoll::Minimum, CreationFamily::Unique)
            .unwrap_err()
            .code,
        "overlapping_skill_effect"
    );
    assert_eq!(out, before);
    let mut text_unique = BTreeMap::new();
    assert!(
        apply_parameterized_skill(
            &mut text_unique,
            m,
            &AffixRoll::Maximum,
            CreationFamily::Unique
        )
        .unwrap()
    );
    assert_eq!(
        text_unique.get(&(107, m.resolved_parameter.unwrap())),
        Some(&2)
    );
    for family in [
        CreationFamily::Affix {
            item_level: Some(85),
            item_code: "oba",
        },
        CreationFamily::Runeword,
        CreationFamily::Crafted,
        CreationFamily::AutoMagic,
    ] {
        assert!(!apply_parameterized_skill(&mut out, m, &AffixRoll::Minimum, family).unwrap());
        assert_eq!(out, before);
    }
    let mut integer = copy_modifier(m);
    integer.source_param =
        AffixParameter::Integer(i64::from(integer.resolved_parameter.unwrap()));
    let mut unique = BTreeMap::new();
    assert!(
        apply_parameterized_skill(
            &mut unique,
            &integer,
            &AffixRoll::Maximum,
            CreationFamily::Unique
        )
        .unwrap()
    );
    assert_eq!(
        unique.get(&(107, integer.resolved_parameter.unwrap())),
        Some(&2)
    );
    let tab = SET_CREATION_TEMPLATES
        .iter()
        .flat_map(|t| t.primary.iter())
        .find(|m| {
            m.code == policy::SKILL_TAB_PROPERTY.0
                && matches!(m.source_param, AffixParameter::Integer(_))
        })
        .unwrap();
    for family in [CreationFamily::Set, CreationFamily::Unique] {
        let mut output = BTreeMap::new();
        assert!(
            apply_parameterized_skill(&mut output, tab, &AffixRoll::Minimum, family).unwrap()
        );
        assert_eq!(
            output.get(&(
                188,
                policy::v3_skill_tab_parameter(tab.resolved_parameter.unwrap()).unwrap()
            )),
            tab.source_min.as_ref()
        );
    }
}
