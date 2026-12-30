use super::*;
use crate::data::affix_construction::{AffixCreationStat, AffixPropertyFunction};
use d2r_macros::settled_contract_test;

fn unique() -> &'static AffixCreationModifier {
    crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == 328)
        .unwrap()
        .primary
        .iter()
        .find(|m| m.code == policy::ELEMENTAL_DAMAGE_PROPERTY_CODE)
        .unwrap()
}
fn runeword() -> &'static AffixCreationModifier {
    crate::data::runeword_construction::RUNEWORD_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == 48)
        .unwrap()
        .effects
        .iter()
        .find(|m| m.code == policy::ELEMENTAL_DAMAGE_PROPERTY_CODE)
        .unwrap()
}
fn stats(
    m: &AffixCreationModifier,
    mut map: impl FnMut(usize, &mut AffixCreationStat),
) -> &'static [AffixCreationStat] {
    Box::leak(
        m.stats
            .iter()
            .enumerate()
            .map(|(index, s)| {
                let mut s = AffixCreationStat {
                    stat_id: s.stat_id,
                    min: s.min,
                    max: s.max,
                    param: s.param,
                    function: s.function,
                    set_function: s.set_function,
                };
                map(index, &mut s);
                s
            })
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    )
}
fn functions(
    m: &AffixCreationModifier,
    mut map: impl FnMut(usize, &mut AffixPropertyFunction),
) -> &'static [AffixPropertyFunction] {
    Box::leak(
        m.property_functions
            .iter()
            .enumerate()
            .map(|(index, f)| {
                let mut f = AffixPropertyFunction {
                    slot: f.slot,
                    function: f.function,
                    set_function: f.set_function,
                    stat_name: f.stat_name,
                    value: f.value,
                };
                map(index, &mut f);
                f
            })
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    )
}
fn rejected(m: &AffixCreationModifier, roll: &AffixRoll, reason: &str) {
    let mut output = BTreeMap::from([((9, 0), 7)]);
    let before = output.clone();
    assert_eq!(apply(&mut output, m, roll).unwrap_err().code, reason);
    assert_eq!(output, before);
}
#[settled_contract_test]
fn actual_composite_sources_keep_fixed_damage_and_distinct_duration_rolls() {
    for source in [unique(), runeword()] {
        assert!(super::super::AffixDamageGroup::for_code(source.code).is_none());
        assert!(super::super::AffixDamageGroup::for_template_code(source.code).is_some());
        for maximum in [false, true] {
            let roll = if maximum {
                AffixRoll::Maximum
            } else {
                AffixRoll::Minimum
            };
            let mut output = BTreeMap::new();
            assert!(apply(&mut output, source, &roll).unwrap());
            assert_eq!(output.len(), 7);
            for stat in source.stats {
                assert_eq!(
                    output[&(stat.stat_id, stat.param)],
                    if maximum { stat.max } else { stat.min }
                );
            }
            let properties =
                super::super::ItemBuilder::template_damage_group_properties(source, &roll)
                    .unwrap();
            assert_eq!(
                properties
                    .iter()
                    .map(|p| ((p.stat_id, p.param), p.value))
                    .collect::<BTreeMap<_, _>>(),
                output
            );
        }
        let selected = if source.source_param == AffixParameter::Missing {
            160
        } else {
            63
        };
        let mut output = BTreeMap::new();
        assert!(
            apply(
                &mut output,
                source,
                &AffixRoll::Values(vec![(source.slot, selected)])
            )
            .unwrap()
        );
        assert_eq!(
            output[&(56, 0)],
            if source.source_param == AffixParameter::Missing {
                160
            } else {
                33
            }
        );
        assert_eq!(output[&(48, 0)], source.source_min.unwrap());
        assert_eq!(output[&(49, 0)], source.source_max.unwrap());
    }
}
#[settled_contract_test]
fn malformed_composite_operands_and_channel_mirrors_fail_atomically() {
    let original = unique();
    for case in 0..15 {
        let mut m = copy_modifier(original);
        match case {
            0 => m.source_min = None,
            1 => m.source_max = Some(0),
            2 => m.source_param = AffixParameter::Integer(0),
            3 => m.resolved_parameter = Some(34),
            4 => m.source_param = AffixParameter::Text("33"),
            5 => m.stats = &original.stats[..6],
            6 => m.property_functions = &original.property_functions[..6],
            7 => {
                m.stats = stats(original, |i, s| {
                    if i == 6 {
                        s.param = 1
                    }
                })
            }
            8 => {
                m.stats = stats(original, |i, s| {
                    if i == 6 {
                        s.max = 34
                    }
                })
            }
            9 => {
                m.stats = stats(original, |i, s| {
                    if i == 6 {
                        s.function = Some(1)
                    }
                })
            }
            10 => {
                m.property_functions = functions(original, |i, f| {
                    if i == 6 {
                        f.slot = 6
                    }
                })
            }
            11 => {
                m.property_functions = functions(original, |i, f| {
                    if i == 6 {
                        f.stat_name = Some("firemindam")
                    }
                })
            }
            12 => {
                m.property_functions = functions(original, |i, f| {
                    if i == 6 {
                        f.value = AffixParameter::Integer(1)
                    }
                })
            }
            13 => {
                m.property_functions = functions(original, |i, f| {
                    if i == 6 {
                        f.set_function = Some(2)
                    }
                })
            }
            14 => {
                m.stats = stats(original, |i, s| {
                    if i == 6 {
                        s.stat_id = 55
                    }
                })
            }
            _ => unreachable!(),
        }
        rejected(&m, &AffixRoll::Minimum, "unsupported_damage_shape");
    }
    let mut missing = copy_modifier(runeword());
    missing.resolved_parameter = Some(55);
    rejected(&missing, &AffixRoll::Maximum, "unsupported_damage_shape");
}
#[settled_contract_test]
fn every_overlap_late_encoding_failure_and_bad_roll_preserve_existing_output() {
    let source = unique();
    for (_, id) in policy::ELEMENTAL_DAMAGE_CHANNELS {
        let mut output = BTreeMap::from([((id, 0), 1), ((9, 0), 7)]);
        let before = output.clone();
        assert_eq!(
            apply(&mut output, source, &AffixRoll::Minimum)
                .unwrap_err()
                .code,
            "overlapping_elemental_damage"
        );
        assert_eq!(output, before);
    }
    let mut bad = copy_modifier(source);
    bad.source_min = Some(64);
    bad.stats = stats(source, |_, s| {
        if s.function == Some(15) {
            s.min = 64;
            s.max = 64
        }
    });
    rejected(&bad, &AffixRoll::Minimum, "encoding_range");
    let mut late = copy_modifier(source);
    late.source_param = AffixParameter::Integer(256);
    late.resolved_parameter = Some(256);
    late.stats = stats(source, |_, s| {
        if s.function == Some(17) {
            s.min = 256;
            s.max = 256
        }
    });
    rejected(&late, &AffixRoll::Minimum, "encoding_range");
    rejected(
        source,
        &AffixRoll::Values(vec![(source.slot, 64)]),
        "roll_out_of_range",
    );
    rejected(
        runeword(),
        &AffixRoll::Values(vec![(2, 161)]),
        "roll_out_of_range",
    );
    rejected(source, &AffixRoll::Values(vec![]), "missing_roll");
    let mut unrelated = copy_modifier(source);
    unrelated.code = "not-a-property";
    let mut output = BTreeMap::from([((9, 0), 7)]);
    let before = output.clone();
    assert!(!apply(&mut output, &unrelated, &AffixRoll::Minimum).unwrap());
    assert_eq!(output, before);
}
mod cold {
    use super::*;
    fn sources() -> Vec<&'static AffixCreationModifier> {
        let mut sources = Vec::new();
        for id in [256, 326] {
            sources.push(
                crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES
                    .iter()
                    .find(|t| t.id == id)
                    .unwrap()
                    .primary
                    .iter()
                    .find(|m| m.code == policy::COLD_DAMAGE_PROPERTY_CODE)
                    .unwrap(),
            );
        }
        for id in [70, 97] {
            sources.push(
                crate::data::runeword_construction::RUNEWORD_CREATION_TEMPLATES
                    .iter()
                    .find(|t| t.id == id)
                    .unwrap()
                    .effects
                    .iter()
                    .find(|m| m.code == policy::COLD_DAMAGE_PROPERTY_CODE)
                    .unwrap(),
            );
        }
        sources
    }
    #[settled_contract_test]
    fn actual_missing_cold_sources_keep_damage_fixed_and_roll_duration() {
        for source in sources() {
            let low = source.source_min.unwrap();
            let high = source.source_max.unwrap();
            for duration in [low, high, high - 1] {
                let roll = AffixRoll::Values(vec![(source.slot, duration)]);
                let mut output = BTreeMap::new();
                assert!(apply(&mut output, source, &roll).unwrap());
                assert_eq!(
                    output,
                    BTreeMap::from([((54, 0), low), ((55, 0), high), ((56, 0), duration)])
                );
                let p = super::super::super::ItemBuilder::template_damage_group_properties(
                    source, &roll,
                )
                .unwrap();
                assert_eq!(p.len(), 3);
                assert_eq!(
                    p.iter()
                        .map(|p| ((p.stat_id, p.param), p.value))
                        .collect::<BTreeMap<_, _>>(),
                    output
                );
            }
        }
    }
    #[settled_contract_test]
    fn malformed_missing_cold_and_late_overlap_leave_output_exact() {
        for source in sources() {
            let mut mismatch = copy_modifier(source);
            mismatch.source_max = Some(source.source_max.unwrap() + 1);
            rejected(&mismatch, &AffixRoll::Minimum, "unsupported_damage_shape");
            let mut alias = copy_modifier(source);
            alias.source_param = AffixParameter::Integer(0);
            alias.resolved_parameter = Some(0);
            rejected(&alias, &AffixRoll::Minimum, "unsupported_damage_shape");
            let mut name = copy_modifier(source);
            name.property_functions = functions(source, |index, f| {
                if index == 2 {
                    f.stat_name = Some("unrelated");
                }
            });
            rejected(&name, &AffixRoll::Minimum, "unsupported_damage_shape");
            let mut output = BTreeMap::from([((9, 0), 7), ((56, 0), 19)]);
            let before = output.clone();
            assert_eq!(
                apply(&mut output, source, &AffixRoll::Maximum)
                    .unwrap_err()
                    .code,
                "overlapping_cold_damage"
            );
            assert_eq!(output, before);
        }
    }
}
