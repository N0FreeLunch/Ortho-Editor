use super::*;
use d2r_macros::settled_contract_test;
fn source(id: u32) -> &'static AffixCreationModifier {
    SET_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == id)
        .unwrap()
        .primary
        .iter()
        .find(|m| m.code == policy::UNIQUE_SOCKET_PROPERTY.0)
        .unwrap()
}
#[settled_contract_test]
fn set_socket_source_routes_every_actual_range_and_fixed_parameter_without_stat194() {
    let mut count = 0;
    for t in SET_CREATION_TEMPLATES {
        for m in t
            .primary
            .iter()
            .chain(t.bonuses.iter().flat_map(|s| s.iter()))
            .filter(|m| m.code == policy::UNIQUE_SOCKET_PROPERTY.0)
        {
            count += 1;
            for roll in [AffixRoll::Minimum, AffixRoll::Maximum] {
                let (fields, capacity) = generate_set_list(
                    std::slice::from_ref(m),
                    "set-socket",
                    &roll,
                    &[],
                    t.code,
                    true,
                )
                .unwrap();
                let expected = (if roll == AffixRoll::Minimum {
                    m.source_min
                } else {
                    m.source_max
                })
                .unwrap_or(m.resolved_parameter.unwrap_or(0) as i32);
                assert_eq!(capacity, Some(expected as u8));
                assert!(fields.iter().all(|p| p.stat_id != 194));
            }
        }
    }
    assert_eq!(count, 9);
    assert_eq!(
        template_effects::socket_capacity(
            source(84),
            &AffixRoll::Minimum,
            CreationFamily::Unique
        )
        .unwrap(),
        3
    );
}
#[settled_contract_test]
fn set_socket_source_rejects_malformed_duplicate_unknown_and_conditional_roles() {
    for case in 0..7 {
        let mut m = copy_modifier(source(if case == 6 { 84 } else { 66 }));
        match case {
            0 => m.source_min = None,
            1 => {
                m.source_param = AffixParameter::Integer(1);
                m.resolved_parameter = Some(1);
            }
            2 => {
                let f = &m.property_functions[0];
                m.property_functions = Box::leak(
                    vec![crate::data::affix_construction::AffixPropertyFunction {
                        slot: f.slot,
                        function: f.function,
                        set_function: f.set_function,
                        stat_name: Some("wrong"),
                        value: f.value,
                    }]
                    .into_boxed_slice(),
                );
            }
            3 | 4 | 5 => {
                let s = &m.stats[0];
                let value = if case == 5 { 16 } else { s.min };
                if case == 5 {
                    m.source_min = Some(16);
                    m.source_max = Some(16);
                }
                m.stats = Box::leak(
                    vec![AffixCreationStat {
                        stat_id: s.stat_id,
                        min: value,
                        max: if case == 5 { 16 } else { s.max },
                        param: if case == 4 { 1 } else { s.param },
                        function: if case == 3 { Some(1) } else { s.function },
                        set_function: s.set_function,
                    }]
                    .into_boxed_slice(),
                );
            }
            6 => m.resolved_parameter = Some(4),
            _ => unreachable!(),
        };
        let mut out = BTreeMap::from([((39, 0), 40)]);
        let before = out.clone();
        assert!(
            add_effects(
                &mut out,
                std::slice::from_ref(&m),
                "set-socket-invalid",
                &AffixRoll::Minimum,
                &[],
                CreationFamily::Set
            )
            .is_err(),
            "case{case}"
        );
        assert_eq!(out, before);
    }
    let first = copy_modifier(source(66));
    let mut second = copy_modifier(&first);
    second.slot += 100;
    let mut out = BTreeMap::from([((39, 0), 40)]);
    let before = out.clone();
    assert_eq!(
        add_effects(
            &mut out,
            &[copy_modifier(&first), second],
            "duplicate",
            &AffixRoll::Minimum,
            &[],
            CreationFamily::Set
        )
        .err()
        .unwrap()
        .code,
        "overlapping_socket_effects"
    );
    assert_eq!(out, before);
    assert_eq!(
        generate_set_list(
            std::slice::from_ref(&first),
            "conditional",
            &AffixRoll::Minimum,
            &[],
            "dr8",
            false
        )
        .unwrap_err()
        .code,
        "unsupported_set_bonus_socket_effect"
    );
    let mut unknown = copy_modifier(&first);
    unknown.code = "unknown-socket";
    assert!(
        add_effects(
            &mut out,
            &[unknown],
            "unknown",
            &AffixRoll::Minimum,
            &[],
            CreationFamily::Set
        )
        .is_err()
    );
    assert_eq!(out, before);
}
#[settled_contract_test]
fn set_socket_source_requires_coherent_empty_physical_context_and_retains_equal_capacity() {
    use crate::projection::manufacture::{
        ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy, manufacture_v3_item,
    };
    let normal = manufacture_v3_item(
        &ManufactureItemSpec {
            code: "9mt".into(),
            kind: ManufactureKind::ManufactureNormal,
            roll: ManufactureRollPolicy::RollMinimum,
            item_level: Some(85),
            quantity: None,
            ethereal: false,
            sockets: None,
            staffmods: vec![],
            automagic_row_id: None,
            graphics: None,
        },
        0xA1310001,
    )
    .unwrap();
    let rolls = SetTemplateRoll {
        primary: AffixRoll::Maximum,
        bonuses: [const { AffixRoll::Maximum }; 5],
    };
    for case in 0..5 {
        let mut item = normal.clone();
        match case {
            0 => item.header.level = None,
            1 => item.sockets = Some(3),
            2 => {
                item.edit().set_sockets(2).commit();
            }
            3 => item.num_socketed_items = 1,
            4 => item.body.d2r_v3_auxiliary.as_mut().unwrap().filled_sockets = 1,
            _ => unreachable!(),
        };
        assert_eq!(
            ItemBuilder::with_item(item)
                .generated_set_template(68, &rolls)
                .unwrap_err()
                .code,
            "set_socket_capacity",
            "case{case}"
        );
    }
    let mut preallocated = normal.clone();
    preallocated.edit().set_sockets(3).commit();
    let item = ItemBuilder::with_item(preallocated)
        .generated_set_template(68, &rolls)
        .unwrap()
        .build();
    assert_eq!(item.sockets, Some(3));
    assert!(item.socketed_items.is_empty());
    assert!(item.properties.iter().all(|p| p.stat_id != 194));
}
