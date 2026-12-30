use super::*;
use crate::data::affix_construction::{AffixCreationStat, AffixPropertyFunction};
use d2r_macros::settled_contract_test;
fn sources() -> Vec<&'static AffixCreationModifier> {
    crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES
        .iter()
        .flat_map(|t| t.primary)
        .filter(|m| {
            policy::SELECTED_KEY_SKILL_PROPERTIES
                .iter()
                .any(|p| p.code == m.code)
        })
        .collect()
}
fn stats(
    m: &AffixCreationModifier,
    update: impl Fn(&mut AffixCreationStat),
) -> &'static [AffixCreationStat] {
    Box::leak(
        m.stats
            .iter()
            .map(|s| {
                let mut s = AffixCreationStat {
                    stat_id: s.stat_id,
                    min: s.min,
                    max: s.max,
                    param: s.param,
                    function: s.function,
                    set_function: s.set_function,
                };
                update(&mut s);
                s
            })
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    )
}
fn functions(
    m: &AffixCreationModifier,
    update: impl Fn(&mut AffixPropertyFunction),
) -> &'static [AffixPropertyFunction] {
    Box::leak(
        m.property_functions
            .iter()
            .map(|f| {
                let mut f = AffixPropertyFunction {
                    slot: f.slot,
                    function: f.function,
                    set_function: f.set_function,
                    stat_name: f.stat_name,
                    value: f.value,
                };
                update(&mut f);
                f
            })
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    )
}
fn rejected(m: &AffixCreationModifier, roll: &AffixRoll, code: &str) {
    let mut output = BTreeMap::from([((9, 0), 7)]);
    let before = output.clone();
    assert_eq!(
        apply_registered_skill_bonus(&mut output, m, roll)
            .unwrap_err()
            .code,
        code
    );
    assert_eq!(output, before);
}
#[settled_contract_test]
fn all_thirty_three_live_keys_keep_fixed_bonus_and_distinct_parameters() {
    let sources = sources();
    assert_eq!(sources.len(), 2);
    let mut count = 0;
    for m in sources {
        let id = m.stats[0].stat_id;
        for key in m.source_min.unwrap()..=m.source_max.unwrap() {
            let roll = AffixRoll::Values(vec![(m.slot, key)]);
            let p = registered_skill_bonus_property(m, &roll).unwrap().unwrap();
            assert_eq!(
                (p.stat_id, p.param, p.value, p.raw_value),
                (id, key as u32, 3, 3)
            );
            let mut output = BTreeMap::new();
            assert!(apply_registered_skill_bonus(&mut output, m, &roll).unwrap());
            assert_eq!(output, BTreeMap::from([((id, key as u32), 3)]));
            count += 1;
        }
    }
    assert_eq!(count, 33);
}
#[settled_contract_test]
fn invalid_sources_encoding_and_late_key_overlap_are_atomic() {
    for source in sources() {
        let mut mismatch = copy_modifier(source);
        mismatch.stats = stats(source, |s| s.param += 1);
        rejected(
            &mismatch,
            &AffixRoll::Minimum,
            "invalid_selected_key_operands",
        );
        let mut name = copy_modifier(source);
        name.property_functions = functions(source, |f| f.stat_name = Some("unrelated"));
        rejected(&name, &AffixRoll::Minimum, "invalid_selected_key_operands");
        let mut opcode = copy_modifier(source);
        opcode.property_functions = functions(source, |f| f.function = Some(0));
        rejected(
            &opcode,
            &AffixRoll::Minimum,
            "invalid_selected_key_operands",
        );
        let role = policy::SELECTED_KEY_SKILL_PROPERTIES
            .iter()
            .find(|p| p.code == source.code)
            .unwrap();
        let mut wide = copy_modifier(source);
        match role.bonus_source {
            policy::SelectedKeyBonusSource::ModifierParameter => {
                wide.source_param = AffixParameter::Integer(8);
                wide.resolved_parameter = Some(8);
                wide.stats = stats(source, |s| s.param = 8);
            }
            policy::SelectedKeyBonusSource::PropertyValue => {
                wide.property_functions =
                    functions(source, |f| f.value = AffixParameter::Integer(8));
            }
        }
        rejected(&wide, &AffixRoll::Minimum, "encoding_range");
        for invalid in [
            source.source_min.unwrap() - 1,
            source.source_max.unwrap() + 1,
        ] {
            rejected(
                source,
                &AffixRoll::Values(vec![(source.slot, invalid)]),
                "roll_out_of_range",
            );
        }
        let key = source.source_min.unwrap() as u32;
        let mut output = BTreeMap::from([((9, 0), 7), ((role.stat_id, key), 6)]);
        let before = output.clone();
        assert_eq!(
            apply_registered_skill_bonus(&mut output, source, &AffixRoll::Minimum)
                .unwrap_err()
                .code,
            "overlapping_skill_effect"
        );
        assert_eq!(output, before);
    }
}
