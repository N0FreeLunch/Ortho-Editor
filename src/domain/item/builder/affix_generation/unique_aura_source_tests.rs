use super::*;
use crate::data::affix_construction::AffixCreationStat;
use crate::data::runeword_construction::RUNEWORD_CREATION_TEMPLATES;
use crate::data::unique_construction::UNIQUE_CREATION_TEMPLATES;
use d2r_macros::settled_contract_test;

fn source() -> &'static AffixCreationModifier {
    UNIQUE_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == 301)
        .unwrap()
        .primary
        .iter()
        .find(|m| m.code == "aura")
        .unwrap()
}

#[settled_contract_test]
fn unique_aura_source_routes_with_native_mapped_rune_shapes_and_retains_family_guards() {
    let mut sources = vec![(CreationFamily::Unique, source())];
    for id in [170, 176] {
        let modifier = RUNEWORD_CREATION_TEMPLATES
            .iter()
            .find(|t| t.id == id)
            .unwrap()
            .effects
            .iter()
            .find(|m| m.code == "aura")
            .unwrap();
        sources.push((CreationFamily::Runeword, modifier));
    }
    for (family, modifier) in sources {
        for (roll, value) in [
            (AffixRoll::Minimum, modifier.source_min.unwrap()),
            (AffixRoll::Maximum, modifier.source_max.unwrap()),
        ] {
            let mut out = BTreeMap::new();
            add_effects(
                &mut out,
                std::slice::from_ref(modifier),
                "aura-contract",
                &roll,
                &["weap"],
                family,
            )
            .unwrap();
            assert_eq!(
                out,
                BTreeMap::from([((151, modifier.resolved_parameter.unwrap()), value)])
            );
        }
    }
    for family in [
        CreationFamily::Set,
        CreationFamily::AutoMagic,
        CreationFamily::Crafted,
        CreationFamily::Affix {
            item_level: Some(85),
            item_code: "7cr",
        },
    ] {
        let mut out = BTreeMap::from([((0, 0), 8)]);
        let before = out.clone();
        assert!(
            add_effects(
                &mut out,
                std::slice::from_ref(source()),
                "aura-excluded",
                &AffixRoll::Minimum,
                &["weap"],
                family
            )
            .is_err()
        );
        assert_eq!(out, before);
    }
}

#[settled_contract_test]
fn unique_aura_source_rejects_bad_mirrors_widths_and_existing_keys_without_writing() {
    for scenario in 0..8 {
        let mut m = copy_modifier(source());
        let s = &m.stats[0];
        let (mut min, mut max, mut param, mut function) = (s.min, s.max, s.param, s.function);
        match scenario {
            0 => {
                min = 0;
                m.source_min = Some(min);
            }
            1 => {
                max = 9;
                m.source_max = Some(max);
            }
            2 => param = 118,
            3 => {
                param = 0;
                m.resolved_parameter = Some(param);
            }
            4 => {
                param = 512;
                m.resolved_parameter = Some(param);
            }
            5 => {
                min = 32;
                max = 32;
                m.source_min = Some(min);
                m.source_max = Some(max);
            }
            6 => function = Some(1),
            _ => m.source_min = None,
        }
        m.stats = Box::leak(
            vec![AffixCreationStat {
                stat_id: s.stat_id,
                min,
                max,
                param,
                function,
                set_function: s.set_function,
            }]
            .into_boxed_slice(),
        );
        let mut out = BTreeMap::from([((0, 0), 8)]);
        let before = out.clone();
        assert!(
            add_effects(
                &mut out,
                &[m],
                "aura-invalid",
                &AffixRoll::Minimum,
                &["weap"],
                CreationFamily::Unique
            )
            .is_err()
        );
        assert_eq!(out, before);
    }
    for (initial, roll) in [
        (BTreeMap::from([((151, 119), 7)]), AffixRoll::Minimum),
        (
            BTreeMap::from([((0, 0), 8)]),
            AffixRoll::Values(vec![(3, 14)]),
        ),
    ] {
        let mut out = initial.clone();
        assert!(
            add_effects(
                &mut out,
                std::slice::from_ref(source()),
                "aura-collision",
                &roll,
                &["weap"],
                CreationFamily::Unique
            )
            .is_err()
        );
        assert_eq!(out, initial);
    }
}
