use super::*;
use crate::data::affix_construction::{
    AFFIX_CREATION_DEFINITIONS, AffixCreationStat, AffixPropertyFunction,
};
use d2r_macros::settled_contract_test;

fn source() -> &'static AffixCreationModifier {
    &crate::data::set_construction::SET_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == 126)
        .unwrap()
        .primary[0]
}
fn stats(
    m: &AffixCreationModifier,
    param: u32,
    value: Option<i32>,
) -> &'static [AffixCreationStat] {
    Box::leak(
        m.stats
            .iter()
            .map(|s| AffixCreationStat {
                stat_id: s.stat_id,
                min: value.unwrap_or(s.min),
                max: value.unwrap_or(s.max),
                param,
                function: s.function,
                set_function: s.set_function,
            })
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    )
}
fn is_ed(m: &AffixCreationModifier) -> bool {
    m.code == policy::ENHANCED_DAMAGE_PROPERTY.0
}

#[settled_contract_test]
fn all_registered_ed_roles_preserve_source_provenance_and_emit_layer_zero() {
    let mut roles: Vec<(bool, &AffixCreationModifier)> = vec![];
    for t in AFFIX_CREATION_DEFINITIONS {
        roles.extend(t.modifiers.iter().filter(|m| is_ed(m)).map(|m| (true, m)));
    }
    for (_, list) in crate::data::automagic_construction::AUTOMAGIC_CREATION_EFFECTS {
        roles.extend(list.iter().filter(|m| is_ed(m)).map(|m| (false, m)));
    }
    for t in crate::data::crafted_construction::CRAFTED_CREATION_TEMPLATES {
        roles.extend(t.effects.iter().filter(|m| is_ed(m)).map(|m| (false, m)));
    }
    for t in crate::data::runeword_construction::RUNEWORD_CREATION_TEMPLATES {
        roles.extend(t.effects.iter().filter(|m| is_ed(m)).map(|m| (false, m)));
    }
    for t in crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES {
        roles.extend(t.primary.iter().filter(|m| is_ed(m)).map(|m| (false, m)));
    }
    for t in crate::data::set_construction::SET_CREATION_TEMPLATES {
        roles.extend(
            t.primary
                .iter()
                .chain(t.bonuses.iter().flat_map(|l| l.iter()))
                .filter(|m| is_ed(m))
                .map(|m| (false, m)),
        );
    }
    assert_eq!(roles.len(), 289);
    assert_eq!(roles.iter().filter(|(selected, _)| *selected).count(), 37);
    let mut nonneutral = 0;
    for (selected, m) in roles {
        let raw = m.source_param;
        let source_params: Vec<_> = m.stats.iter().map(|s| s.param).collect();
        let bounds = enhanced_damage_bounds(m, selected).unwrap();
        assert_eq!(bounds, (m.source_min.unwrap(), m.source_max.unwrap()));
        let mut out = BTreeMap::new();
        add_enhanced_damage(&mut out, m, &AffixRoll::Minimum, selected).unwrap();
        assert_eq!(
            out,
            BTreeMap::from([((17, 0), bounds.0), ((18, 0), bounds.0)])
        );
        assert_eq!(m.source_param, raw);
        assert_eq!(
            m.stats.iter().map(|s| s.param).collect::<Vec<_>>(),
            source_params
        );
        if !matches!(raw, AffixParameter::Missing | AffixParameter::Integer(0)) {
            nonneutral += 1;
            assert_eq!(raw, AffixParameter::Integer(2));
            assert_eq!(source_params, vec![2, 2]);
        }
    }
    assert_eq!(nonneutral, 1);
}

#[settled_contract_test]
fn malformed_source_layers_shapes_widths_and_overlaps_preserve_output() {
    let original = source();
    for case in 0..15 {
        let mut m = copy_modifier(original);
        match case {
            0 => m.resolved_parameter = Some(3),
            1 => m.source_param = AffixParameter::Missing,
            2 => m.source_param = AffixParameter::Text("2"),
            3 => {
                m.source_param = AffixParameter::Text("ignored");
                m.resolved_parameter = None;
                m.stats = stats(original, 0, None);
            }
            4 => {
                m.resolved_parameter = None;
                m.stats = stats(original, 0, None);
            }
            5 => {
                m.source_param = AffixParameter::Integer(-1);
                m.resolved_parameter = None;
                m.stats = stats(original, 0, None);
            }
            6 => {
                m.source_param = AffixParameter::Integer(i64::from(u32::MAX) + 1);
                m.resolved_parameter = None;
                m.stats = stats(original, 0, None);
            }
            7 => m.stats = stats(original, 0, None),
            8 => {
                m.stats = Box::leak(
                    original
                        .stats
                        .iter()
                        .rev()
                        .map(|s| AffixCreationStat {
                            stat_id: s.stat_id,
                            min: s.min,
                            max: s.max,
                            param: s.param,
                            function: s.function,
                            set_function: s.set_function,
                        })
                        .collect::<Vec<_>>()
                        .into_boxed_slice(),
                )
            }
            9 => m.stats = &original.stats[..1],
            10 => {
                let f = &original.property_functions[0];
                m.property_functions = Box::leak(
                    vec![AffixPropertyFunction {
                        slot: f.slot,
                        function: Some(8),
                        set_function: f.set_function,
                        stat_name: f.stat_name,
                        value: f.value,
                    }]
                    .into_boxed_slice(),
                );
            }
            11 => m.source_min = Some(76),
            12 => {
                m.source_min = Some(512);
                m.source_max = Some(512);
                m.stats = stats(original, 2, Some(512));
            }
            13 => {
                let f = &original.property_functions[0];
                m.property_functions = Box::leak(
                    (0..2)
                        .map(|_| AffixPropertyFunction {
                            slot: f.slot,
                            function: f.function,
                            set_function: f.set_function,
                            stat_name: f.stat_name,
                            value: f.value,
                        })
                        .collect::<Vec<_>>()
                        .into_boxed_slice(),
                );
            }
            14 => {
                m.stats = Box::leak(
                    original
                        .stats
                        .iter()
                        .map(|s| AffixCreationStat {
                            stat_id: s.stat_id,
                            min: s.min,
                            max: s.max,
                            param: s.param,
                            function: Some(7),
                            set_function: s.set_function,
                        })
                        .collect::<Vec<_>>()
                        .into_boxed_slice(),
                )
            }
            _ => unreachable!(),
        }
        let mut out = BTreeMap::from([((39, 0), 40)]);
        let before = out.clone();
        assert!(
            add_enhanced_damage(&mut out, &m, &AffixRoll::Minimum, false).is_err(),
            "case{case}"
        );
        assert_eq!(out, before, "case{case}");
    }
    let mut out = BTreeMap::from([((18, 0), 1)]);
    let before = out.clone();
    assert!(add_enhanced_damage(&mut out, original, &AffixRoll::Minimum, false).is_err());
    assert_eq!(out, before);
}

#[settled_contract_test]
fn unused_template_layers_do_not_relax_selected_affixes_or_consumed_duration() {
    let mut m = copy_modifier(source());
    m.source_param = AffixParameter::Integer(7);
    m.resolved_parameter = Some(7);
    m.stats = stats(source(), 7, None);
    let mut out = BTreeMap::new();
    add_enhanced_damage(&mut out, &m, &AffixRoll::Minimum, false).unwrap();
    assert_eq!(out, BTreeMap::from([((17, 0), 75), ((18, 0), 75)]));
    let before = out.clone();
    assert!(enhanced_damage_bounds(&m, true).is_err());
    assert_eq!(out, before);
    m.source_param = AffixParameter::Integer(0);
    m.resolved_parameter = Some(0);
    m.stats = stats(source(), 0, None);
    assert_eq!(enhanced_damage_bounds(&m, true).unwrap(), (75, 75));
    let cold = crate::data::set_construction::SET_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == 126)
        .unwrap()
        .primary
        .iter()
        .find(|m| m.code == policy::COLD_DAMAGE_PROPERTY_CODE)
        .unwrap();
    let mut out = BTreeMap::new();
    assert!(apply(&mut out, cold, &AffixRoll::Minimum).unwrap());
    assert_eq!(
        out,
        BTreeMap::from([((54, 0), 25), ((55, 0), 75), ((56, 0), 50)])
    );
    let mut bad = copy_modifier(cold);
    bad.source_param = AffixParameter::Integer(51);
    bad.resolved_parameter = Some(51);
    let mut out = BTreeMap::from([((39, 0), 40)]);
    let before = out.clone();
    assert!(apply(&mut out, &bad, &AffixRoll::Minimum).is_err());
    assert_eq!(out, before);
}
