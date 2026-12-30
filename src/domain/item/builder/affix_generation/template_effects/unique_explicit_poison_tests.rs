use super::*;
use crate::data::affix_construction::{AffixCreationStat, AffixPropertyFunction};
use crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES;
use d2r_macros::settled_contract_test;
fn source() -> Vec<AffixCreationModifier> {
    UNIQUE_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == 4)
        .unwrap()
        .primary
        .iter()
        .take(3)
        .map(copy_modifier)
        .collect()
}
fn bounds(m: &mut AffixCreationModifier, min: i32, max: i32) {
    let s = &m.stats[0];
    m.stats = Box::leak(
        vec![AffixCreationStat {
            stat_id: s.stat_id,
            min,
            max,
            param: s.param,
            function: s.function,
            set_function: s.set_function,
        }]
        .into_boxed_slice(),
    );
    m.source_min = Some(min);
    m.source_max = Some(max);
}
fn reject(mods: &[AffixCreationModifier], output: &mut BTreeMap<(u32, u32), i32>) {
    let before = output.clone();
    assert!(apply_unique_explicit_damage(output, mods, &AffixRoll::Minimum).is_err());
    assert_eq!(*output, before);
}
#[settled_contract_test]
fn unique_explicit_poison_requires_complete_matching_scalar_sources() {
    for case in 0..8 {
        let mut s = source();
        match case {
            0 => {
                s.pop();
            }
            1 => {
                s[1] = copy_modifier(&source()[0]);
            }
            2 => s[1].slot = s[0].slot,
            3 => s[0].source_param = AffixParameter::Integer(0),
            4 => s[0].resolved_parameter = Some(0),
            5 | 6 => {
                let f = &s[0].property_functions[0];
                s[0].property_functions = Box::leak(
                    vec![AffixPropertyFunction {
                        slot: f.slot,
                        function: if case == 5 { Some(2) } else { f.function },
                        set_function: f.set_function,
                        stat_name: if case == 6 {
                            Some("wrong")
                        } else {
                            f.stat_name
                        },
                        value: f.value,
                    }]
                    .into_boxed_slice(),
                );
            }
            7 => s[0].source_min = Some(1),
            _ => unreachable!(),
        };
        reject(&s, &mut BTreeMap::from([((39, 0), 40)]));
    }
}
#[settled_contract_test]
fn unique_explicit_poison_rejects_invalid_relation_duration_width_and_cross_group_output_atomically()
 {
    for case in 0..4 {
        let mut s = source();
        match case {
            0 => {
                bounds(&mut s[0], 129, 129);
            }
            1 => bounds(&mut s[2], 0, 0),
            2 => {
                bounds(&mut s[0], 1024, 1024);
                bounds(&mut s[1], 1024, 1024);
            }
            3 => bounds(&mut s[2], 512, 512),
            _ => unreachable!(),
        };
        let fire = UNIQUE_CREATION_TEMPLATES
            .iter()
            .find(|t| t.id == 126)
            .unwrap()
            .primary
            .iter()
            .filter(|m| m.code == "fire-min" || m.code == "fire-max");
        let mut combined: Vec<_> = fire.map(copy_modifier).collect();
        assert_eq!(combined.len(), 2);
        for (n, m) in combined.iter_mut().enumerate() {
            m.slot = 100 + n as u32;
        }
        combined.extend(s);
        reject(&combined, &mut BTreeMap::from([((39, 0), 40)]));
    }
    reject(&source(), &mut BTreeMap::from([((58, 0), 1)]));
}
#[settled_contract_test]
fn unique_explicit_poison_retains_other_output_and_ignores_grouped_sources() {
    let mut output = BTreeMap::from([((39, 0), 40)]);
    let slots =
        apply_unique_explicit_damage(&mut output, &source(), &AffixRoll::Maximum).unwrap();
    assert_eq!(slots, vec![1, 2, 3]);
    assert_eq!(
        output,
        BTreeMap::from([((39, 0), 40), ((57, 0), 128), ((58, 0), 128), ((59, 0), 75)])
    );
    let grouped = UNIQUE_CREATION_TEMPLATES
        .iter()
        .flat_map(|t| t.primary)
        .find(|m| m.code == policy::POISON_DAMAGE_PROPERTY_CODE)
        .unwrap();
    let before = output.clone();
    assert!(
        apply_unique_explicit_damage(
            &mut output,
            std::slice::from_ref(grouped),
            &AffixRoll::Minimum
        )
        .unwrap()
        .is_empty()
    );
    assert_eq!(output, before);
}
