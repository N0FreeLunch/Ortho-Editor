use super::*;
use crate::data::affix_construction::AffixCreationStat;
use crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES;
use d2r_macros::settled_contract_test;

fn source(id: u32, channels: &[u32]) -> Vec<AffixCreationModifier> {
    UNIQUE_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == id)
        .unwrap()
        .primary
        .iter()
        .filter(|m| m.stats.iter().any(|s| channels.contains(&s.stat_id)))
        .map(copy_modifier)
        .collect()
}
fn bounds(m: &mut AffixCreationModifier, min: i32, max: i32) {
    let s = &m.stats[0];
    m.stats = Box::leak(
        vec![AffixCreationStat {
            stat_id: s.stat_id,
            min,
            max,
            param: s.param,
            function: s.function,
            set_function: s.set_function,
        }]
        .into_boxed_slice(),
    );
    m.source_min = Some(min);
    m.source_max = Some(max);
}
fn unchanged_on_error(output: &mut BTreeMap<(u32, u32), i32>, mods: &[AffixCreationModifier]) {
    let before = output.clone();
    assert!(apply_unique_explicit_damage(output, mods, &AffixRoll::Minimum).is_err());
    assert_eq!(*output, before);
}

#[settled_contract_test]
fn complete_cold_sources_keep_three_independent_rolls() {
    for (id, minimum, maximum) in [(12, [4, 8, 75], [4, 8, 75]), (118, [1, 3, 50], [2, 5, 250])]
    {
        let mods = source(id, &[54, 55, 56]);
        assert_eq!(mods.len(), 3);
        for (roll, values) in [(AffixRoll::Minimum, minimum), (AffixRoll::Maximum, maximum)] {
            let mut out = BTreeMap::from([((0, 0), 8)]);
            let slots = apply_unique_explicit_damage(&mut out, &mods, &roll).unwrap();
            assert_eq!(slots, mods.iter().map(|m| m.slot).collect::<Vec<_>>());
            for (id, value) in [54, 55, 56].into_iter().zip(values) {
                assert_eq!(out.get(&(id, 0)), Some(&value));
            }
            assert_eq!(out.len(), 4);
        }
    }
    let mods = source(118, &[54, 55, 56]);
    let mut out = BTreeMap::new();
    apply_unique_explicit_damage(
        &mut out,
        &mods,
        &AffixRoll::Values(vec![(5, 2), (6, 3), (7, 250)]),
    )
    .unwrap();
    assert_eq!(
        out,
        BTreeMap::from([((54, 0), 2), ((55, 0), 3), ((56, 0), 250)])
    );
}

#[settled_contract_test]
fn malformed_cold_sources_and_widths_preserve_output() {
    for scenario in 0..10 {
        let mut mods = source(12, &[54, 55, 56]);
        match scenario {
            0 => {
                mods.pop();
            }
            1 => mods[1] = copy_modifier(&mods[0]),
            2 => mods[1].slot = mods[0].slot,
            3 => mods[0].source_param = AffixParameter::Integer(0),
            4 => mods[0].resolved_parameter = Some(0),
            5 => mods[0].source_min = Some(3),
            6 => bounds(&mut mods[0], -1, -1),
            7 => bounds(&mut mods[0], 9, 9),
            8 => bounds(&mut mods[2], 256, 256),
            _ => {
                let s = &mods[0].stats[0];
                mods[0].stats = Box::leak(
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
        }
        unchanged_on_error(&mut BTreeMap::from([((0, 0), 8)]), &mods);
    }
    unchanged_on_error(
        &mut BTreeMap::from([((54, 0), 4)]),
        &source(12, &[54, 55, 56]),
    );
}

#[settled_contract_test]
fn pending_cold_group_is_atomic_and_grouped_sources_remain_unconsumed() {
    let mut mods = source(12, &[54, 55, 56]);
    let mut poison = source(4, &[57, 58, 59]);
    for modifier in &mut poison {
        modifier.slot += 10;
    }
    bounds(&mut poison[2], 0, 0);
    mods.extend(poison);
    unchanged_on_error(&mut BTreeMap::from([((0, 0), 8)]), &mods);
    for id in [256, 326] {
        let grouped = source(id, &[54, 55, 56]);
        assert_eq!(grouped.len(), 1);
        let mut out = BTreeMap::from([((0, 0), 8)]);
        let before = out.clone();
        assert!(
            apply_unique_explicit_damage(&mut out, &grouped, &AffixRoll::Minimum)
                .unwrap()
                .is_empty()
        );
        assert_eq!(out, before);
    }
}
