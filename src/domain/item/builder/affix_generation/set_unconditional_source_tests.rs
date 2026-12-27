use super::*;
use crate::data::generated::set_construction::SetCreationTemplate;
use d2r_macros::settled_contract_test;

fn source(id: u32) -> &'static SetCreationTemplate {
    SET_CREATION_TEMPLATES.iter().find(|t| t.id == id).unwrap()
}
fn mode(t: &SetCreationTemplate, add_func: Option<u32>) -> SetCreationTemplate {
    SetCreationTemplate {
        id: t.id,
        code: t.code,
        spawnable: t.spawnable,
        add_func,
        primary: t.primary,
        bonuses: t.bonuses,
    }
}
fn rows(properties: &[ItemProperty]) -> Vec<(u32, u32, i32, i32)> {
    properties
        .iter()
        .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
        .collect()
}

#[settled_contract_test]
fn all_unconditional_sources_preserve_default_zero_equivalence_and_conditional_controls() {
    let actual: Vec<_> = SET_CREATION_TEMPLATES
        .iter()
        .filter(|t| {
            matches!(t.add_func, None | Some(0)) && t.bonuses.iter().any(|l| !l.is_empty())
        })
        .collect();
    assert_eq!(actual.iter().map(|t| t.id).collect::<Vec<_>>(), vec![2, 88]);
    for t in actual {
        let a =
            generate_set_template_effects(t, &SetTemplateRoll::default(), &[], t.code).unwrap();
        let b = generate_set_template_effects(
            &mode(t, Some(0)),
            &SetTemplateRoll::default(),
            &[],
            t.code,
        )
        .unwrap();
        assert_eq!(rows(&a.primary), rows(&b.primary));
        assert_eq!(a.flags, [false; 5]);
        assert_eq!(b.flags, [false; 5]);
        assert!(a.bonuses.is_empty() && b.bonuses.is_empty());
        assert_eq!(a.socket_capacity, None);
        let id = if t.id == 2 { 218 } else { 332 };
        assert_eq!(a.primary.iter().filter(|p| p.stat_id == id).count(), 1);
    }
    for id in [12, 22, 43, 57] {
        let t = source(id);
        let a =
            generate_set_template_effects(t, &SetTemplateRoll::default(), &[], t.code).unwrap();
        let (primary, capacity) =
            generate_set_list(t.primary, "control", &AffixRoll::Minimum, &[], t.code, true)
                .unwrap();
        assert_eq!(rows(&a.primary), rows(&primary));
        assert_eq!(a.socket_capacity, capacity);
        assert_eq!(a.flags, t.bonuses.map(|l| !l.is_empty()));
        assert_eq!(a.bonuses.len(), a.flags.into_iter().filter(|v| *v).count());
    }
}

#[settled_contract_test]
fn original_auxiliary_roll_slots_and_unknown_activation_remain_explicit() {
    for (id, ordinal, value) in [(2, 0, 8), (88, 2, 25)] {
        let t = source(id);
        let mut rolls = SetTemplateRoll::default();
        rolls.bonuses[ordinal] = AffixRoll::Values(vec![(1, value)]);
        assert!(generate_set_template_effects(t, &rolls, &[], t.code).is_ok());
        rolls.bonuses[ordinal] = AffixRoll::Values(vec![(1, value + 1)]);
        assert_eq!(
            generate_set_template_effects(t, &rolls, &[], t.code)
                .unwrap_err()
                .code,
            "roll_out_of_range"
        );
        rolls.bonuses[ordinal] = AffixRoll::Values(vec![(2, value)]);
        assert_eq!(
            generate_set_template_effects(t, &rolls, &[], t.code)
                .unwrap_err()
                .code,
            "invalid_roll_slots"
        );
        rolls = SetTemplateRoll::default();
        rolls.bonuses[4] = AffixRoll::Values(vec![(1, 1)]);
        assert_eq!(
            generate_set_template_effects(t, &rolls, &[], t.code)
                .unwrap_err()
                .code,
            "invalid_roll_slots"
        );
        for function in [1, 3, 42] {
            assert_eq!(
                generate_set_template_effects(
                    &mode(t, Some(function)),
                    &SetTemplateRoll::default(),
                    &[],
                    t.code
                )
                .unwrap_err()
                .code,
                "unsupported_set_activation"
            );
        }
    }
    let t = source(0);
    let member = generate_set_template_effects(t, &SetTemplateRoll::default(), &[], t.code)
        .unwrap();
    assert_eq!(member.flags, [true, true, false, false, false]);
    assert_eq!(member.bonuses.len(), 2);
    assert!(member.primary.iter().all(|p| !matches!(p.stat_id, 9 | 45)));
}

#[settled_contract_test]
fn unconditional_structural_capacity_is_escrowed_and_never_silently_discarded() {
    let t = SET_CREATION_TEMPLATES
        .iter()
        .find(|t| {
            t.primary
                .iter()
                .any(|m| m.code == policy::UNIQUE_SOCKET_PROPERTY.0)
        })
        .unwrap();
    let socket = t
        .primary
        .iter()
        .find(|m| m.code == policy::UNIQUE_SOCKET_PROPERTY.0)
        .unwrap();
    let sockets = std::slice::from_ref(socket);
    let mut synthetic = SetCreationTemplate {
        id: t.id,
        code: t.code,
        spawnable: true,
        add_func: None,
        primary: &[],
        bonuses: [sockets, &[], &[], &[], &[]],
    };
    let a = generate_set_template_effects(&synthetic, &SetTemplateRoll::default(), &[], t.code)
        .unwrap();
    let expected =
        template_effects::socket_capacity(socket, &AffixRoll::Minimum, CreationFamily::Set)
            .unwrap();
    assert_eq!(a.socket_capacity, Some(expected));
    assert_eq!(rows(&a.primary), vec![(511, 0, 0, 0)]);
    assert_eq!(a.flags, [false; 5]);
    assert!(a.bonuses.is_empty());
    synthetic.primary = sockets;
    assert_eq!(
        generate_set_template_effects(&synthetic, &SetTemplateRoll::default(), &[], t.code)
            .unwrap_err()
            .code,
        "overlapping_socket_effects"
    );
    synthetic.primary = &[];
    synthetic.add_func = Some(policy::SET_ITEM_BONUS_ADD_FUNCTION);
    assert_eq!(
        generate_set_template_effects(&synthetic, &SetTemplateRoll::default(), &[], t.code)
            .unwrap_err()
            .code,
        "unsupported_set_bonus_socket_effect"
    );
}
