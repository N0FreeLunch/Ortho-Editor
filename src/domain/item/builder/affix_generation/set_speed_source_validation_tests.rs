use super::*;
use d2r_macros::settled_contract_test;
fn registered(m: &AffixCreationModifier) -> bool {
    policy::AFFIX_SPEED_PROPERTIES
        .iter()
        .chain(policy::UNIQUE_EXTRA_SPEED_PROPERTIES.iter())
        .any(|&(code, _, _)| m.code == code)
}
fn run(
    output: &mut BTreeMap<(u32, u32), i32>,
    m: &AffixCreationModifier,
) -> Result<AppliedEffects, AffixGenerationError> {
    add_effects(
        output,
        std::slice::from_ref(m),
        "set-speed",
        &AffixRoll::Minimum,
        &[],
        CreationFamily::Set,
    )
}
fn source() -> AffixCreationModifier {
    copy_modifier(
        &SET_CREATION_TEMPLATES
            .iter()
            .find(|t| t.id == 137)
            .unwrap()
            .bonuses[0][0],
    )
}
#[settled_contract_test]
fn set_speed_source_validation_routes_every_observed_alias_and_retains_logical_raw_offset() {
    let mut codes = HashSet::new();
    for m in SET_CREATION_TEMPLATES
        .iter()
        .flat_map(|t| {
            t.primary
                .iter()
                .chain(t.bonuses.iter().flat_map(|s| s.iter()))
        })
        .filter(|m| registered(m))
    {
        codes.insert(m.code);
        for roll in [AffixRoll::Minimum, AffixRoll::Maximum] {
            let mut out = BTreeMap::new();
            add_effects(
                &mut out,
                std::slice::from_ref(m),
                "set-speed",
                &roll,
                &[],
                CreationFamily::Set,
            )
            .unwrap();
            let fields = finish_properties(out).unwrap();
            let p = fields
                .iter()
                .find(|p| p.stat_id == m.stats[0].stat_id)
                .unwrap();
            let value = if roll == AffixRoll::Minimum {
                m.source_min.unwrap()
            } else {
                m.source_max.unwrap()
            };
            assert_eq!((p.param, p.value, p.raw_value), (0, value, value + 20));
        }
    }
    assert_eq!(codes.len(), 14);
}
#[settled_contract_test]
fn set_speed_source_validation_rejects_malformed_operand_name_bounds_and_shape() {
    for case in 0..8 {
        let mut m = source();
        match case {
            0 => m.source_param = AffixParameter::Integer(1),
            1 => m.resolved_parameter = Some(1),
            2 => m.source_min = None,
            3 => m.source_min = Some(29),
            4 => {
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
            5 | 6 => {
                let f = &m.property_functions[0];
                m.property_functions = Box::leak(
                    vec![crate::data::affix_construction::AffixPropertyFunction {
                        slot: if case == 5 { 2 } else { f.slot },
                        function: f.function,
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
            7 => {
                m.source_min = Some(0);
                let s = &m.stats[0];
                m.stats = Box::leak(
                    vec![AffixCreationStat {
                        stat_id: s.stat_id,
                        min: 0,
                        max: s.max,
                        param: 0,
                        function: s.function,
                        set_function: s.set_function,
                    }]
                    .into_boxed_slice(),
                );
            }
            _ => unreachable!(),
        };
        let mut out = BTreeMap::from([((39, 0), 40)]);
        let before = out.clone();
        assert!(run(&mut out, &m).is_err(), "case {case}");
        assert_eq!(out, before);
    }
}
#[settled_contract_test]
fn set_speed_source_validation_keeps_unknown_alias_and_width_guards() {
    for unknown in [false, true] {
        let mut m = source();
        if unknown {
            m.code = "unregistered-speed";
        } else {
            m.source_min = Some(108);
            m.source_max = Some(108);
            let s = &m.stats[0];
            m.stats = Box::leak(
                vec![AffixCreationStat {
                    stat_id: s.stat_id,
                    min: 108,
                    max: 108,
                    param: 0,
                    function: s.function,
                    set_function: s.set_function,
                }]
                .into_boxed_slice(),
            );
        }
        let mut out = BTreeMap::from([((39, 0), 40)]);
        let before = out.clone();
        assert!(run(&mut out, &m).is_err());
        assert_eq!(out, before);
    }
}
