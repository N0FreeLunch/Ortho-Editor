//! Interpret verified source operands before the scalar template range comparison.

use d2r_core::data::affix_construction::{
    AffixCreationModifier, AffixCreationStat, AffixParameter,
};
use d2r_core::data::affix_creation_policy::{
    CHARGED_SKILL_PROPERTY, COLD_DAMAGE_CHANNELS, COLD_DAMAGE_PROPERTY_CODE,
};
use d2r_core::data::generated::unique_construction::UNIQUE_CREATION_TEMPLATES;
use d2r_core::domain::stats::{ItemProperty, semantics::PropertySemantics};

const CHARGE_STAT: u32 = 204;

pub(super) struct UniqueOperands {
    cold: Option<[i32; 3]>,
    charge: Option<FixedCharge>,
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
        })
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
    use d2r_core::item::{HuffmanTree, Item};
    use std::path::Path;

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
