use super::*;
use crate::data::affix_construction::AffixPropertyFunction;
use d2r_macros::settled_contract_test;
fn source(id: u32) -> &'static AffixCreationModifier {
    SET_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == id)
        .unwrap()
        .primary
        .iter()
        .find(|m| m.code == "dmg-min")
        .unwrap()
}
#[settled_contract_test]
fn set_minimum_host_selects_all_actual_source_channels_for_either_list_owner() {
    let mut count = 0;
    for t in SET_CREATION_TEMPLATES {
        for m in t
            .primary
            .iter()
            .chain(t.bonuses.iter().flat_map(|s| s.iter()))
            .filter(|m| m.code == "dmg-min")
        {
            count += 1;
            for primary in [false, true] {
                for roll in [AffixRoll::Minimum, AffixRoll::Maximum] {
                    let (properties, capacity) = generate_set_list(
                        std::slice::from_ref(m),
                        "minimum-source",
                        &roll,
                        &[],
                        t.code,
                        primary,
                    )
                    .unwrap();
                    assert!(capacity.is_none());
                    let expected = if t.id == 12 {
                        vec![21, 23, 159]
                    } else {
                        vec![21]
                    };
                    assert_eq!(
                        properties
                            .iter()
                            .filter(|p| p.stat_id != 511)
                            .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
                            .collect::<Vec<_>>(),
                        expected
                            .iter()
                            .map(|&id| (id, 0, m.source_min.unwrap(), m.source_min.unwrap()))
                            .collect::<Vec<_>>()
                    );
                }
            }
        }
    }
    assert_eq!(count, 3);
}
#[settled_contract_test]
fn set_minimum_host_preserves_source_shape_and_first_field_width_rejections() {
    for case in 0..14 {
        let mut m = copy_modifier(source(12));
        let old = &m.stats[0];
        let mut s = AffixCreationStat {
            stat_id: old.stat_id,
            min: old.min,
            max: old.max,
            param: old.param,
            function: old.function,
            set_function: old.set_function,
        };
        let old = &m.property_functions[0];
        let mut f = AffixPropertyFunction {
            slot: old.slot,
            function: old.function,
            set_function: old.set_function,
            stat_name: old.stat_name,
            value: old.value,
        };
        match case {
            0 => m.source_min = None,
            1 => m.source_max = None,
            2 => m.source_param = AffixParameter::Integer(1),
            3 => m.resolved_parameter = Some(1),
            4 => s.param = 1,
            5 => s.stat_id = 22,
            6 => s.function = Some(1),
            7 => f.slot = 2,
            8 => f.stat_name = Some("mindamage"),
            9 => f.value = AffixParameter::Integer(1),
            10 => s.set_function = Some(1),
            11 => f.set_function = Some(1),
            12 => {
                m.source_min = Some(64);
                m.source_max = Some(64);
                s.min = 64;
                s.max = 64;
            }
            13 => {}
            _ => unreachable!(),
        }
        m.stats = Box::leak(if case == 13 { vec![] } else { vec![s] }.into_boxed_slice());
        m.property_functions = Box::leak(vec![f].into_boxed_slice());
        let mut output = BTreeMap::from([((39, 0), 40)]);
        let before = output.clone();
        assert!(
            add_effects_with_flat_damage_host(
                &mut output,
                std::slice::from_ref(&m),
                "invalid-minimum",
                &AffixRoll::Minimum,
                &[],
                CreationFamily::Set,
                Some("tbl")
            )
            .is_err(),
            "case{case}"
        );
        assert_eq!(output, before, "case{case}");
    }
    assert!(
        generate_set_list(
            std::slice::from_ref(source(12)),
            "unknown-host",
            &AffixRoll::Minimum,
            &[],
            "not-a-game-code",
            true
        )
        .is_err()
    );
}
#[settled_contract_test]
fn set_minimum_host_reuses_registered_host_solver_and_keeps_missing_context_explicit() {
    let m = source(13);
    for (host, expected) in [
        ("dgr", vec![21]),
        ("gax", vec![23]),
        ("flb", vec![21, 23]),
        ("tax", vec![21, 159]),
        ("rin", vec![21, 23, 159]),
    ] {
        let mut set = BTreeMap::new();
        let mut unique = BTreeMap::new();
        add_effects_with_flat_damage_host(
            &mut set,
            std::slice::from_ref(m),
            "set-host",
            &AffixRoll::Minimum,
            &[],
            CreationFamily::Set,
            Some(host),
        )
        .unwrap();
        add_effects_with_flat_damage_host(
            &mut unique,
            std::slice::from_ref(m),
            "unique-host",
            &AffixRoll::Minimum,
            &[],
            CreationFamily::Unique,
            Some(host),
        )
        .unwrap();
        assert_eq!(set, unique);
        assert_eq!(
            set.keys()
                .map(|&(id, param)| {
                    assert_eq!(param, 0);
                    id
                })
                .collect::<Vec<_>>(),
            expected
        );
    }
    let mut output = BTreeMap::from([((39, 0), 40)]);
    let before = output.clone();
    assert_eq!(
        add_effects(
            &mut output,
            std::slice::from_ref(m),
            "missing-host",
            &AffixRoll::Minimum,
            &[],
            CreationFamily::Set
        )
        .err()
        .unwrap()
        .code,
        "unsupported_property_function"
    );
    assert_eq!(output, before);
}
