use super::*;
use crate::data::affix_construction::{AffixCreationStat, AffixPropertyFunction};
use crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES;
use d2r_macros::settled_contract_test;

fn source_pair() -> Vec<AffixCreationModifier> {
    UNIQUE_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == 126)
        .unwrap()
        .primary[..2]
        .iter()
        .map(|m| AffixCreationModifier {
            slot: m.slot,
            code: m.code,
            source_min: m.source_min,
            source_max: m.source_max,
            source_param: m.source_param,
            resolved_parameter: m.resolved_parameter,
            stats: m.stats,
            property_functions: m.property_functions,
        })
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
fn assert_rejected(
    output: &mut BTreeMap<(u32, u32), i32>,
    source: &[AffixCreationModifier],
    roll: &AffixRoll,
) {
    let before = output.clone();
    assert!(apply_unique_explicit_damage(output, source, roll).is_err());
    assert_eq!(*output, before);
}

#[settled_contract_test]
fn unique_explicit_damage_requires_complete_unique_typed_source_pairs() {
    for scenario in 0..8 {
        let mut source = source_pair();
        match scenario {
            0 => {
                source.pop();
            }
            1 => {
                let first = source_pair().remove(0);
                source[1] = first;
            }
            2 => {
                source[1].slot = source[0].slot;
            }
            3 => {
                source[0].source_param = AffixParameter::Integer(0);
            }
            4 => {
                source[0].resolved_parameter = Some(0);
            }
            5 | 6 => {
                let f = &source[0].property_functions[0];
                source[0].property_functions = Box::leak(
                    vec![AffixPropertyFunction {
                        slot: f.slot,
                        function: if scenario == 5 { Some(2) } else { f.function },
                        set_function: f.set_function,
                        stat_name: if scenario == 6 {
                            Some("wrong")
                        } else {
                            f.stat_name
                        },
                        value: f.value,
                    }]
                    .into_boxed_slice(),
                );
            }
            7 => {
                source[0].source_min = Some(4);
            }
            _ => unreachable!(),
        }
        assert_rejected(
            &mut BTreeMap::from([((39, 0), 40)]),
            &source,
            &AffixRoll::Minimum,
        );
    }
}

#[settled_contract_test]
fn unique_explicit_damage_checks_selected_ranges_and_existing_output_atomically() {
    let mut source = source_pair();
    bounds(&mut source[0], 1, 30);
    bounds(&mut source[1], 1, 30);
    let mut output = BTreeMap::from([((39, 0), 40)]);
    assert_rejected(
        &mut output,
        &source,
        &AffixRoll::Values(vec![(1, 20), (2, 10)]),
    );
    assert_rejected(
        &mut output,
        &source,
        &AffixRoll::Values(vec![(1, 0), (2, 20)]),
    );
    let first = source[0].stats[0].stat_id;
    output.insert((first, 0), 1);
    assert_rejected(&mut output, &source, &AffixRoll::Minimum);
}

#[settled_contract_test]
fn unique_explicit_damage_retains_unrelated_output_and_skips_grouped_sources() {
    let source = source_pair();
    let mut output = BTreeMap::from([((39, 0), 40)]);
    let slots =
        apply_unique_explicit_damage(&mut output, &source, &AffixRoll::Minimum).unwrap();
    assert_eq!(slots, vec![1, 2]);
    assert_eq!(output.get(&(39, 0)), Some(&40));
    let grouped = UNIQUE_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == 8)
        .unwrap()
        .primary
        .iter()
        .find(|m| m.code == policy::FIRE_DAMAGE_PROPERTY_CODE)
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
