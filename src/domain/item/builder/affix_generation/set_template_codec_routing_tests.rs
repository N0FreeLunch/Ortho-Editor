use super::*;
use d2r_macros::settled_contract_test;
fn source(id: u32) -> &'static crate::data::set_construction::SetCreationTemplate {
    SET_CREATION_TEMPLATES.iter().find(|t| t.id == id).unwrap()
}
fn run(
    output: &mut BTreeMap<(u32, u32), i32>,
    mods: &[AffixCreationModifier],
    roll: &AffixRoll,
) -> Result<AppliedEffects, AffixGenerationError> {
    add_effects(
        output,
        mods,
        "set-route",
        roll,
        &type_hierarchy::get_all_item_types("wsp"),
        CreationFamily::Set,
    )
}
#[settled_contract_test]
fn set_template_codec_routing_keeps_complete_primary_and_conditional_roles() {
    let mut out = BTreeMap::new();
    run(&mut out, source(22).primary, &AffixRoll::Minimum).unwrap();
    assert_eq!(out.get(&(17, 0)), Some(&50));
    assert_eq!(out.get(&(18, 0)), Some(&50));
    assert_eq!(out.get(&(83, 3)), Some(&1));
    let mut bonus = BTreeMap::new();
    run(&mut bonus, source(46).bonuses[0], &AffixRoll::Maximum).unwrap();
    assert_eq!(bonus, BTreeMap::from([((17, 0), 50), ((18, 0), 50)]));
    let mut cold = BTreeMap::new();
    run(&mut cold, source(49).bonuses[0], &AffixRoll::Minimum).unwrap();
    assert_eq!(
        cold,
        BTreeMap::from([((54, 0), 25), ((55, 0), 75), ((56, 0), 75)])
    );
}
#[settled_contract_test]
fn set_template_codec_routing_validates_variable_ed_without_claiming_full_template_support() {
    let m = source(83)
        .primary
        .iter()
        .find(|m| m.code == policy::ENHANCED_DAMAGE_PROPERTY.0)
        .unwrap();
    for (roll, value) in [(AffixRoll::Minimum, 200), (AffixRoll::Maximum, 240)] {
        let mut out = BTreeMap::from([((39, 0), 40)]);
        run(&mut out, std::slice::from_ref(m), &roll).unwrap();
        assert_eq!(
            out,
            BTreeMap::from([((17, 0), value), ((18, 0), value), ((39, 0), 40)])
        );
    }
    let mut out = BTreeMap::from([((39, 0), 40)]);
    let before = out.clone();
    assert!(
        run(
            &mut out,
            std::slice::from_ref(m),
            &AffixRoll::Values(vec![(m.slot, 241)])
        )
        .is_err()
    );
    assert_eq!(out, before);
}
#[settled_contract_test]
fn set_template_codec_routing_retains_shape_overlap_and_width_guards() {
    let original = source(22)
        .primary
        .iter()
        .find(|m| m.code == policy::ENHANCED_DAMAGE_PROPERTY.0)
        .unwrap();
    for case in 0..3 {
        let mut m = copy_modifier(original);
        if case == 0 {
            m.stats = &m.stats[..1];
        } else if case == 1 {
            m.resolved_parameter = Some(1);
        } else {
            m.source_min = Some(512);
            m.source_max = Some(512);
            m.stats = Box::leak(
                m.stats
                    .iter()
                    .map(|s| AffixCreationStat {
                        stat_id: s.stat_id,
                        min: 512,
                        max: 512,
                        param: s.param,
                        function: s.function,
                        set_function: s.set_function,
                    })
                    .collect::<Vec<_>>()
                    .into_boxed_slice(),
            );
        }
        let mut out = BTreeMap::from([((39, 0), 40)]);
        let before = out.clone();
        assert!(run(&mut out, &[m], &AffixRoll::Minimum).is_err());
        assert_eq!(out, before);
    }
    let mut out = BTreeMap::from([((18, 0), 1)]);
    let before = out.clone();
    assert!(
        run(
            &mut out,
            std::slice::from_ref(original),
            &AffixRoll::Minimum
        )
        .is_err()
    );
    assert_eq!(out, before);
}
