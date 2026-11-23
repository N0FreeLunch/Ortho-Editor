//! Interpret verified source operands before the scalar template range comparison.

use d2r_core::data::affix_construction::{
    AffixCreationModifier, AffixCreationStat, AffixParameter,
};
use d2r_core::data::affix_creation_policy::{
    CHARGED_SKILL_PROPERTY, CLASS_SKILL_PROPERTY, COLD_DAMAGE_CHANNELS, COLD_DAMAGE_PROPERTY_CODE,
    SINGLE_SKILL_PROPERTY, SKILL_TAB_PROPERTY, v3_skill_tab_parameter,
};
use d2r_core::data::generated::unique_construction::UNIQUE_CREATION_TEMPLATES;
use d2r_core::data::item_specs::ItemStatRange;
use d2r_core::domain::stats::{ItemProperty, semantics::PropertySemantics};
use std::collections::HashSet;

const CHARGE_STAT: u32 = 204;

pub(super) struct UniqueOperands {
    cold: Option<[i32; 3]>,
    charge: Option<FixedCharge>,
    skills: Vec<ItemStatRange>,
}

struct FixedCharge {
    skill: u32,
    level: u32,
    capacity: u32,
}

impl UniqueOperands {
    pub(super) fn from_source(id: u32, code: &str) -> Option<Self> {
        let source = UNIQUE_CREATION_TEMPLATES
            .iter()
            .find(|row| row.id == id && row.code == code)?;
        Some(Self {
            cold: fixed_cold(source.primary),
            charge: fixed_charge(source.primary),
            skills: [
                CLASS_SKILL_PROPERTY.1,
                SINGLE_SKILL_PROPERTY.2,
                SKILL_TAB_PROPERTY.2,
            ]
            .into_iter()
            .filter_map(|id| skill_expectations(source.primary, id))
            .flatten()
            .collect(),
        })
    }

    pub(super) fn replace_skill_expectations(&self, expected: &mut Vec<ItemStatRange>) {
        expected.retain(|stat| !self.owns_skill_stat(stat.stat_id));
        expected.extend_from_slice(&self.skills);
    }

    pub(super) fn owns_skill_stat(&self, id: u32) -> bool {
        self.skills.iter().any(|stat| stat.stat_id == id)
    }

    pub(super) fn skill_value(
        expected: &ItemStatRange,
        properties: &[ItemProperty],
    ) -> Option<i32> {
        exactly_one(properties.iter().filter(|property| {
            (property.stat_id, property.param) == (expected.stat_id, expected.param)
        }))
        .filter(|property| {
            property.is_verified() && !property.is_opaque && property.opaque_bits.is_none()
        })
        .map(|property| property.value)
    }

    pub(super) fn value_matches(&self, id: u32, properties: &[ItemProperty]) -> Option<bool> {
        if let Some(values) = self.cold
            && let Some(index) = COLD_DAMAGE_CHANNELS
                .iter()
                .position(|&(_, stat)| stat == id)
        {
            return Some(
                observed(properties, id)
                    .is_some_and(|property| property.param == 0 && property.value == values[index]),
            );
        }
        if id != CHARGE_STAT {
            return None;
        }
        let charge = self.charge.as_ref()?;
        let matches = observed(properties, id).is_some_and(|property| {
            property.raw_value == property.value
                && u16::try_from(property.value).is_ok()
                && matches!(property.semantics(), Some(PropertySemantics::ChargedSkill {
                    skill_id, level, current_charges, max_charges, ..
                }) if (skill_id, level, max_charges) == (charge.skill, charge.level, charge.capacity)
                    && current_charges <= max_charges)
        });
        Some(matches)
    }
}

fn skill_expectations(primary: &[AffixCreationModifier], id: u32) -> Option<Vec<ItemStatRange>> {
    let rows = primary
        .iter()
        .filter(|modifier| modifier.stats.iter().any(|stat| stat.stat_id == id))
        .map(|modifier| skill_expectation(modifier, id))
        .collect::<Option<Vec<_>>>()?;
    let mut keys = HashSet::new();
    rows.iter()
        .all(|row| keys.insert(row.param))
        .then_some(rows)
}

fn skill_expectation(modifier: &AffixCreationModifier, id: u32) -> Option<ItemStatRange> {
    let [func] = modifier.property_functions else {
        return None;
    };
    let [stat] = modifier.stats else { return None };
    let (min, max) = modifier.source_min.zip(modifier.source_max)?;
    let (opcode, param, extracted_param) = if id == CLASS_SKILL_PROPERTY.1 {
        let AffixParameter::Integer(class) = func.value else {
            return None;
        };
        if modifier.resolved_parameter.is_some() {
            return None;
        }
        (CLASS_SKILL_PROPERTY.0, u32::try_from(class).ok()?, 0)
    } else {
        let (code, opcode, _) = if id == SINGLE_SKILL_PROPERTY.2 {
            SINGLE_SKILL_PROPERTY
        } else {
            SKILL_TAB_PROPERTY
        };
        let param = modifier.resolved_parameter?;
        if modifier.code != code
            || func.value != AffixParameter::Missing
            || modifier.source_param != AffixParameter::Integer(i64::from(param))
        {
            return None;
        }
        let saved_param = if id == SKILL_TAB_PROPERTY.2 {
            v3_skill_tab_parameter(param)?
        } else {
            param
        };
        (opcode, saved_param, param)
    };
    if !(1..=max).contains(&min)
        || func.slot != 1
        || func.function != Some(opcode)
        || func.set_function.is_some_and(|set| set != 0)
        || stat.set_function.is_some_and(|set| set != 0)
        || (stat.stat_id, stat.function, stat.min, stat.max, stat.param)
            != (id, Some(opcode), min, max, extracted_param)
    {
        return None;
    }
    Some(ItemStatRange {
        stat_id: id,
        min,
        max,
        param,
    })
}

fn exactly_one<T>(mut values: impl Iterator<Item = T>) -> Option<T> {
    let first = values.next()?;
    values.next().is_none().then_some(first)
}

fn observed(properties: &[ItemProperty], id: u32) -> Option<&ItemProperty> {
    exactly_one(properties.iter().filter(|property| property.stat_id == id)).filter(|property| {
        property.is_verified() && !property.is_opaque && property.opaque_bits.is_none()
    })
}

fn unique_source_stat<'a>(
    primary: &'a [AffixCreationModifier],
    source: &AffixCreationModifier,
    id: u32,
) -> Option<&'a AffixCreationStat> {
    let (owner, stat) = exactly_one(primary.iter().flat_map(|modifier| {
        modifier
            .stats
            .iter()
            .filter(move |stat| stat.stat_id == id)
            .map(move |stat| (modifier, stat))
    }))?;
    std::ptr::eq(owner, source).then_some(stat)
}

fn fixed_cold(primary: &[AffixCreationModifier]) -> Option<[i32; 3]> {
    let source = exactly_one(
        primary
            .iter()
            .filter(|modifier| modifier.code == COLD_DAMAGE_PROPERTY_CODE),
    )?;
    let duration = match source.source_param {
        AffixParameter::Integer(value) => i32::try_from(value).ok()?,
        _ => return None,
    };
    let (min, max) = source.source_min.zip(source.source_max)?;
    let values = [min, max, duration];
    if min < 0
        || max < min
        || duration <= 0
        || source.resolved_parameter != Some(duration as u32)
        || source.stats.len() != COLD_DAMAGE_CHANNELS.len()
    {
        return None;
    }
    for ((opcode, id), value) in COLD_DAMAGE_CHANNELS.into_iter().zip(values) {
        let stat = unique_source_stat(primary, source, id)?;
        if (stat.function, stat.min, stat.max, stat.param) != (Some(opcode), value, value, 0) {
            return None;
        }
    }
    Some(values)
}

fn fixed_charge(primary: &[AffixCreationModifier]) -> Option<FixedCharge> {
    let (code, opcode) = CHARGED_SKILL_PROPERTY;
    let source = exactly_one(primary.iter().filter(|modifier| modifier.code == code))?;
    let stat = unique_source_stat(primary, source, CHARGE_STAT)?;
    let capacity = u8::try_from(source.source_min?)
        .ok()
        .filter(|&value| value > 0)?;
    let level = u32::try_from(source.source_max?)
        .ok()
        .filter(|&value| (1..=63).contains(&value))?;
    let skill = source.resolved_parameter?;
    if skill == 0
        || source.stats.len() != 1
        || (stat.function, stat.min, stat.max, stat.param)
            != (Some(opcode), i32::from(capacity), level as i32, skill)
    {
        return None;
    }
    Some(FixedCharge {
        skill,
        level,
        capacity: u32::from(capacity),
    })
}

#[cfg(test)]
mod tests {
    use super::super::{TemplateOracleReport, evaluate_item_against_template};
    use super::{ItemProperty, UniqueOperands};
    use d2r_core::item::{HuffmanTree, Item};
    use std::path::Path;

    #[test]
    fn unique_tab_oracle_matches_packed_parameters_not_source_ordinals() {
        let oracle = UniqueOperands::from_source(141, "9bw").unwrap();
        let tabs: Vec<_> = oracle
            .skills
            .iter()
            .filter(|stat| stat.stat_id == 188)
            .collect();
        let [first, second] = tabs.as_slice() else {
            panic!("Expected two Leoric tab effects")
        };
        assert_eq!((first.param, second.param), (18, 17));
        let property = |param| {
            ItemProperty::new(
                188,
                "item_addskill_tab".into(),
                param,
                2,
                2,
                Default::default(),
            )
        };
        assert_eq!(
            UniqueOperands::skill_value(first, &[property(18), property(17)]),
            Some(2)
        );
        assert_eq!(
            UniqueOperands::skill_value(second, &[property(18), property(17)]),
            Some(2)
        );
        assert_eq!(
            UniqueOperands::skill_value(first, &[property(8), property(7)]),
            None
        );
        assert_eq!(
            UniqueOperands::skill_value(first, &[property(18), property(18)]),
            None
        );
    }

    #[test]
    fn unique_skill_expectations_check_every_parameter_once() {
        let native = include_bytes!(
            "../../../../tests/fixtures/savegames/gameplay/items/verified_passed/NEC_ITEM_Unique_TheIronJangBong_wst.d2s"
        );
        let item = Item::read_player_items_d2r_v3(native, &HuffmanTree::new())
            .unwrap()
            .remove(0);
        let check = |item: &Item| {
            let mut report = TemplateOracleReport::default();
            let mut semantic_view = item.clone();
            semantic_view.properties.retain(|p| p.stat_id != 511);
            evaluate_item_against_template(
                &mut report,
                Path::new("iron-jang-bong.d2s"),
                0,
                &semantic_view,
                false,
            );
            assert_eq!(report.total_expected_stats, 8);
            (
                report.matched_expected_stats,
                report.value_in_range_stats,
                report.extra_unmatched_stats,
            )
        };
        assert_eq!(check(&item), (8, 8, 0));

        let index = item
            .properties
            .iter()
            .position(|p| (p.stat_id, p.param) == (107, 46))
            .unwrap();
        let mut edited = item.clone();
        edited.properties[index].value = 3;
        edited.properties[index].raw_value = 3;
        assert_eq!(check(&edited), (8, 7, 0));
        edited.properties[index].param = 44;
        assert_eq!(check(&edited), (6, 6, 0));
        edited.properties[index].param = 45;
        assert_eq!(check(&edited), (7, 7, 1));
        edited.properties.remove(index);
        assert_eq!(check(&edited), (7, 7, 0));

        let mut wrong_class = item;
        wrong_class
            .properties
            .iter_mut()
            .find(|p| p.stat_id == 83)
            .unwrap()
            .param = 0;
        assert_eq!(check(&wrong_class), (7, 7, 1));
    }

    #[test]
    fn nord_fixed_operands_admit_native_and_reject_conflicting_values() {
        let native = include_bytes!(
            "../../../../tests/fixtures/savegames/gameplay/items/NEC_ITEM_Unique_NordsTenderizer_7cl.d2s"
        );
        let item = Item::read_player_items_d2r_v3(native, &HuffmanTree::new())
            .unwrap()
            .remove(0);
        let check = |item: &Item| {
            let mut report = TemplateOracleReport::default();
            evaluate_item_against_template(&mut report, Path::new("nord.d2s"), 0, item, false);
            assert_eq!(report.total_expected_stats, 9);
            assert_eq!(report.matched_expected_stats, 9);
            report.value_in_range_stats
        };
        assert_eq!(check(&item), 9);
        for (id, param, value) in [
            (56, 0, 205),
            (204, 3793, 3078),
            (204, 3856, 3078),
            (204, 3792, 3085),
            (204, 3792, 3334),
        ] {
            let mut edited = item.clone();
            let property = edited
                .properties
                .iter_mut()
                .find(|p| p.stat_id == id)
                .unwrap();
            property.param = param;
            property.value = value;
            property.raw_value = value;
            assert_eq!(check(&edited), 8);
        }
    }
}
