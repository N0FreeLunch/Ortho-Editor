use super::*;
use d2r_macros::settled_contract_test;
fn source(id: u32) -> &'static AffixCreationModifier {
    crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == id)
        .unwrap()
        .primary
        .iter()
        .find(|m| m.code == policy::UNIQUE_SOCKET_PROPERTY.0)
        .unwrap()
}
fn stat(
    m: &AffixCreationModifier,
    param: u32,
) -> &'static [crate::data::affix_construction::AffixCreationStat] {
    let s = &m.stats[0];
    Box::leak(
        vec![crate::data::affix_construction::AffixCreationStat {
            stat_id: s.stat_id,
            min: 0,
            max: 0,
            param,
            function: s.function,
            set_function: s.set_function,
        }]
        .into_boxed_slice(),
    )
}
#[settled_contract_test]
fn unique_socket_all_actual_sources_decode_both_endpoints_before_host_bounding() {
    let mut count = 0;
    for t in crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES {
        for m in t
            .primary
            .iter()
            .filter(|m| m.code == policy::UNIQUE_SOCKET_PROPERTY.0)
        {
            count += 1;
            for (roll, bound) in [
                (AffixRoll::Minimum, m.source_min),
                (AffixRoll::Maximum, m.source_max),
            ] {
                let expected = bound.unwrap_or(m.resolved_parameter.unwrap_or(0) as i32) as u8;
                assert_eq!(
                    socket_capacity(m, &roll, CreationFamily::Unique).unwrap(),
                    expected,
                    "source{}",
                    t.id
                );
            }
        }
    }
    assert_eq!(count, 16);
    assert_eq!(
        socket_capacity(source(157), &AffixRoll::Minimum, CreationFamily::Unique).unwrap(),
        3
    );
    assert_eq!(
        socket_capacity(source(371), &AffixRoll::Maximum, CreationFamily::Unique).unwrap(),
        3
    );
}
#[settled_contract_test]
fn unique_socket_malformed_mirrors_width_and_named_function_are_rejected() {
    for case in 0..8 {
        let mut m = copy_modifier(source(157));
        match case {
            0 => m.source_min = Some(0),
            1 => m.source_param = AffixParameter::Integer(2),
            2 => m.resolved_parameter = None,
            3 => m.stats = stat(&m, 2),
            4 | 5 => {
                let f = &m.property_functions[0];
                m.property_functions = Box::leak(
                    vec![crate::data::affix_construction::AffixPropertyFunction {
                        slot: f.slot,
                        function: if case == 4 { Some(1) } else { f.function },
                        set_function: f.set_function,
                        stat_name: if case == 5 {
                            Some("wrong")
                        } else {
                            f.stat_name
                        },
                        value: f.value,
                    }]
                    .into_boxed_slice(),
                );
            }
            6 | 7 => {
                let param = if case == 6 { 16 } else { 0 };
                m.source_param = AffixParameter::Integer(i64::from(param));
                m.resolved_parameter = Some(param);
                m.stats = stat(&m, param);
            }
            _ => unreachable!(),
        }
        assert_eq!(
            socket_capacity(&m, &AffixRoll::Minimum, CreationFamily::Unique)
                .unwrap_err()
                .code,
            "unsupported_socket_operands",
            "case{case}"
        );
    }
    assert_eq!(
        socket_capacity(
            source(371),
            &AffixRoll::Values(vec![(7, 4)]),
            CreationFamily::Unique
        )
        .unwrap_err()
        .code,
        "roll_out_of_range"
    );
    assert_eq!(
        socket_capacity(
            source(157),
            &AffixRoll::Values(vec![]),
            CreationFamily::Unique
        )
        .unwrap_err()
        .code,
        "missing_roll"
    );
}
#[settled_contract_test]
fn unique_socket_parameter_form_does_not_expand_excluded_creation_families() {
    let m = source(157);
    for family in [
        CreationFamily::Runeword,
        CreationFamily::Crafted,
        CreationFamily::AutoMagic,
    ] {
        assert_eq!(
            socket_capacity(m, &AffixRoll::Minimum, family)
                .unwrap_err()
                .code,
            "unsupported_socket_operands"
        );
    }
    for family in [
        CreationFamily::Unique,
        CreationFamily::Set,
        CreationFamily::Affix {
            item_level: Some(99),
            item_code: "9fc",
        },
    ] {
        assert_eq!(socket_capacity(m, &AffixRoll::Minimum, family).unwrap(), 3);
    }
}
