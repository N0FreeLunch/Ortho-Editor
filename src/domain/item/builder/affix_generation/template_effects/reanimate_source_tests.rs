use super::*;
use crate::data::affix_construction::{AffixCreationStat, AffixPropertyFunction};
use d2r_macros::settled_contract_test;
fn sources() -> Vec<&'static AffixCreationModifier> {
    let mut sources = crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES
        .iter()
        .flat_map(|t| t.primary)
        .filter(|m| m.code == policy::REANIMATE_PROPERTY.0)
        .collect::<Vec<_>>();
    sources.extend(
        crate::data::runeword_construction::RUNEWORD_CREATION_TEMPLATES
            .iter()
            .flat_map(|t| t.effects)
            .filter(|m| m.code == policy::REANIMATE_PROPERTY.0),
    );
    sources
}
fn stat(m: &AffixCreationModifier, param: u32, value: i32) -> &'static [AffixCreationStat] {
    let s = &m.stats[0];
    Box::leak(
        vec![AffixCreationStat {
            stat_id: s.stat_id,
            min: value,
            max: value,
            param,
            function: s.function,
            set_function: s.set_function,
        }]
        .into_boxed_slice(),
    )
}
#[settled_contract_test]
fn actual_unique_and_runeword_sources_keep_monster_parameter_and_selected_chance() {
    let sources = sources();
    assert_eq!(sources.len(), 2);
    for m in sources {
        for roll in [
            AffixRoll::Minimum,
            AffixRoll::Maximum,
            AffixRoll::Values(vec![(m.slot, 10)]),
        ] {
            let mut output = BTreeMap::from([((39, 0), 30)]);
            assert!(apply_reanimate(&mut output, m, &roll).unwrap());
            assert_eq!(output, BTreeMap::from([((39, 0), 30), ((155, 1), 10)]));
            encoded_property(155, 1, 10).unwrap();
        }
    }
}
#[settled_contract_test]
fn malformed_reanimate_roles_widths_and_overlaps_preserve_output_atomically() {
    let m = sources()[0];
    let width = crate::domain::stats::stat_cost(155)
        .unwrap()
        .save_param_bits;
    let unknown = (0..1_u32 << width)
        .rev()
        .find(|id| !crate::data::monsters::MONSTERS.iter().any(|m| m.id == *id))
        .unwrap();
    for case in 0..12 {
        let mut m = copy_modifier(m);
        match case {
            0 => m.source_min = None,
            1 => m.source_param = AffixParameter::Integer(2),
            2 => m.resolved_parameter = None,
            3 => m.stats = stat(&m, 2, 10),
            4 | 5 | 10 | 11 => {
                let f = &m.property_functions[0];
                let function = AffixPropertyFunction {
                    slot: f.slot,
                    function: if case == 4 { Some(1) } else { f.function },
                    set_function: f.set_function,
                    stat_name: if case == 5 {
                        Some("wrong")
                    } else {
                        f.stat_name
                    },
                    value: if case == 10 {
                        AffixParameter::Integer(0)
                    } else {
                        f.value
                    },
                };
                let mut fields = vec![function];
                if case == 11 {
                    fields.push(AffixPropertyFunction {
                        slot: f.slot,
                        function: f.function,
                        set_function: f.set_function,
                        stat_name: f.stat_name,
                        value: f.value,
                    });
                }
                m.property_functions = Box::leak(fields.into_boxed_slice());
            }
            6 => m.source_param = AffixParameter::Text("Returned"),
            7 => {
                m.source_param = AffixParameter::Integer(i64::from(unknown));
                m.resolved_parameter = Some(unknown);
                m.stats = stat(&m, unknown, 10);
            }
            8 | 9 => {
                let value = if case == 8 { 128 } else { 0 };
                m.source_min = Some(value);
                m.source_max = Some(value);
                m.stats = stat(&m, 1, value);
            }
            _ => unreachable!(),
        }
        let mut output = BTreeMap::from([((39, 0), 30)]);
        let before = output.clone();
        assert_eq!(
            apply_reanimate(&mut output, &m, &AffixRoll::Minimum)
                .unwrap_err()
                .code,
            if case == 8 {
                "encoding_range"
            } else {
                "invalid_reanimate_operands"
            },
            "case{case}"
        );
        assert_eq!(output, before);
    }
    let mut output = BTreeMap::from([((155, 1), 10), ((39, 0), 30)]);
    let before = output.clone();
    assert_eq!(
        apply_reanimate(&mut output, m, &AffixRoll::Minimum)
            .unwrap_err()
            .code,
        "overlapping_reanimate"
    );
    assert_eq!(output, before);
    let mut output = BTreeMap::new();
    assert_eq!(
        apply_reanimate(&mut output, m, &AffixRoll::Values(vec![(m.slot, 11)]))
            .unwrap_err()
            .code,
        "roll_out_of_range"
    );
    assert!(output.is_empty());
}
#[settled_contract_test]
fn zero_and_high_monster_keys_are_not_skill_ids_and_unrelated_codes_are_not_consumed() {
    for key in [0, 529] {
        assert!(crate::data::monsters::MONSTERS.iter().any(|m| m.id == key));
        let mut m = copy_modifier(sources()[0]);
        m.source_param = AffixParameter::Integer(i64::from(key));
        m.resolved_parameter = Some(key);
        m.stats = stat(&m, key, 10);
        let mut output = BTreeMap::new();
        assert!(apply_reanimate(&mut output, &m, &AffixRoll::Minimum).unwrap());
        assert_eq!(output, BTreeMap::from([((155, key), 10)]));
    }
    let mut m = copy_modifier(sources()[0]);
    m.code = "unregistered-reanimate";
    let mut output = BTreeMap::from([((39, 0), 30)]);
    let before = output.clone();
    assert!(!apply_reanimate(&mut output, &m, &AffixRoll::Minimum).unwrap());
    assert_eq!(output, before);
}
