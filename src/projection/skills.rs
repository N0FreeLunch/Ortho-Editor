//! Class skill projection, damage previews and rank edits.

use super::{
    ActionRejection, EditMode, EditorSession, RejectionCode, SkillBonusAggregate, SkillDamageView,
    SkillNodeView, SuggestedRecovery, char_stat_max_value,
};
use crate::domain::character::skills::{SKILL_SECTION_LEN, SkillSection};
use crate::localization::get_loc;
use crate::save::class_skill_base_id;

impl EditorSession {
    pub(super) fn project_skills(&self, bonuses: &SkillBonusAggregate) -> Vec<SkillNodeView> {
        let Some(base_id) = class_skill_base_id(self.char_class_id) else {
            return Vec::new();
        };
        let mut nodes = Vec::with_capacity(SKILL_SECTION_LEN);
        for (slot, links) in class_skill_links(base_id).into_iter().enumerate() {
            let sid = base_id + slot as u32;
            let level = i32::from(self.skill_section.0[slot]);
            let (name_en, name_ko, req_level) = crate::data::skills::SKILLS
                .iter()
                .find(|s| s.id == sid)
                .map(|s| {
                    (
                        get_loc(s.key, "en").to_string(),
                        get_loc(s.key, "ko").to_string(),
                        s.reqlevel as i32,
                    )
                })
                .unwrap_or_else(|| (format!("Skill #{sid}"), format!("Skill #{sid}"), 1));
            let meta = links.meta;
            let single_bonus = bonuses.single_skills.get(&sid).copied().unwrap_or(0);
            let tab_bonus = meta
                .and_then(|m| bonuses.tab_skills.get(usize::from(m.tree_index)).copied())
                .unwrap_or(0);
            let elem_skill_bonus = meta
                .and_then(|m| bonuses.elem_skills.get(m.e_type).copied())
                .unwrap_or(0);
            let is_active = level > 0 || single_bonus > 0;
            let bonus_level = if is_active {
                bonuses.all_skills + tab_bonus + elem_skill_bonus + single_bonus
            } else {
                0
            };
            let item_elem_skill_bonus = if is_active { elem_skill_bonus } else { 0 };
            let (desc_en, desc_ko, prereq_ids, synergy_ids, damage) = match meta {
                Some(m) => (
                    format_skill_desc(get_loc(m.desc_key, "en"), false),
                    format_skill_desc(get_loc(m.desc_key, "ko"), true),
                    m.prereqs.iter().map(|&id| id as i32).collect(),
                    m.synergies.iter().map(|&id| id as i32).collect(),
                    compute_skill_damage(
                        m,
                        level,
                        bonus_level,
                        item_elem_skill_bonus,
                        base_id,
                        &self.skill_section.0,
                        bonuses,
                    ),
                ),
                None => (String::new(), String::new(), Vec::new(), Vec::new(), None),
            };
            let within = (slot % 10) as i32;
            nodes.push(SkillNodeView {
                skill_id: sid as i32,
                slot_index: slot as i32,
                tree_index: meta
                    .map(|m| i32::from(m.tree_index))
                    .unwrap_or((slot / 10) as i32),
                row: meta.map(|m| i32::from(m.row)).unwrap_or((within / 3) + 1),
                col: meta.map(|m| i32::from(m.col)).unwrap_or((within % 3) + 1),
                name_en,
                name_ko,
                req_level,
                level,
                bonus_level,
                desc_en,
                desc_ko,
                prereq_ids,
                synergy_ids,
                unlock_ids: links.unlock_ids,
                damage,
            });
        }
        nodes
    }

    pub(super) fn apply_adjust_skill_rank(
        &mut self,
        skill_id: i32,
        delta: i32,
    ) -> Result<(), ActionRejection> {
        if delta == 0 {
            return Ok(());
        }
        let base_id = class_skill_base_id(self.char_class_id).ok_or_else(|| {
            ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "invalid_skill_mutation",
                "Character class does not have a valid skill table.",
            )
        })?;
        let sid = u32::try_from(skill_id).map_err(|_| {
            ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "invalid_skill_mutation",
                format!("Skill ID {skill_id} is invalid."),
            )
        })?;
        if sid < base_id || (sid - base_id) as usize >= SKILL_SECTION_LEN {
            return Err(ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "invalid_skill_mutation",
                format!(
                    "Skill ID {skill_id} does not belong to {}.",
                    self.char_class
                ),
            ));
        }
        let slot = (sid - base_id) as usize;
        let current = i32::from(self.skill_section.0[slot]);
        let max_rank = 20;
        let next = current + delta;
        if next < 0 || next > max_rank {
            return Err(ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "skill_rank_out_of_range",
                format!(
                    "Skill rank must stay within 0..={max_rank} in {:?} mode.",
                    self.skill_mode
                ),
            )
            .with_target(format!("skill_{sid}"))
            .with_recovery(SuggestedRecovery::SuggestAdjustValue));
        }
        let alpha = self.save_version == 105;
        let unspent = self.attributes.actual_value(5, alpha).unwrap_or(0).max(0);
        if self.skill_mode == EditMode::Legit {
            let req_level = crate::data::skills::SKILLS
                .iter()
                .find(|s| s.id == sid)
                .map(|s| s.reqlevel as i32)
                .unwrap_or(1);
            if delta > 0 && i32::from(self.char_level) < req_level {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionSkillPrerequisiteNotMet,
                    "skill_level_requirement",
                    format!(
                        "Requires character level {req_level} (current level {}).",
                        self.char_level
                    ),
                )
                .with_target(format!("skill_{sid}"))
                .with_recovery(SuggestedRecovery::SuggestAdjustValue));
            }
            if delta > 0 && unspent < delta {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionSkillPrerequisiteNotMet,
                    "insufficient_skill_points",
                    "No unspent skill points remaining in Legit mode.",
                )
                .with_target(format!("skill_{sid}"))
                .with_recovery(SuggestedRecovery::SuggestAdjustValue));
            }
            if delta > 0 {
                if let Some(meta) = crate::data::skill_tree_meta::skill_tree_meta(sid) {
                    for &prereq_id in meta.prereqs {
                        if prereq_id >= base_id {
                            let prereq_slot = (prereq_id - base_id) as usize;
                            if prereq_slot < SKILL_SECTION_LEN
                                && self.skill_section.0[prereq_slot] < 1
                            {
                                return Err(ActionRejection::new(
                                    RejectionCode::RejectionSkillPrerequisiteNotMet,
                                    "skill_prereq_not_met",
                                    format!("Requires prerequisite skill ID {prereq_id} to have at least 1 point."),
                                )
                                .with_target(format!("skill_{sid}"))
                                .with_recovery(SuggestedRecovery::SuggestAdjustValue));
                            }
                        }
                    }
                }
            }
            if delta < 0 && next == 0 {
                let links = class_skill_links(base_id);
                if let Some(other_sid) = links[slot]
                    .unlock_ids
                    .iter()
                    .find(|&&id| self.skill_section.get_level(base_id, id as u32) > 0)
                {
                    return Err(ActionRejection::new(
                        RejectionCode::RejectionSkillPrerequisiteNotMet,
                        "skill_prereq_required_by_dependent",
                        format!(
                            "Cannot reduce skill ID {sid} to 0 while dependent skill ID {other_sid} has points invested."
                        ),
                    )
                    .with_target(format!("skill_{sid}"))
                    .with_recovery(SuggestedRecovery::SuggestAdjustValue));
                }
            }
            let max_unspent = char_stat_max_value(5, alpha);
            let raw_next_unspent = unspent - delta;
            if raw_next_unspent > max_unspent {
                return Err(ActionRejection::new(
                    RejectionCode::RejectionStatOutOfRange,
                    "skill_points_overflow",
                    format!(
                        "Refunding {} skill point(s) would exceed the maximum unspent skill points ({max_unspent}).",
                        -delta
                    ),
                )
                .with_target("skill_points")
                .with_recovery(SuggestedRecovery::SuggestAdjustValue));
            }
            let next_unspent = raw_next_unspent.max(0);
            let save_add = crate::domain::stats::attribute::char_stat_save_add(5, alpha);
            self.attributes.set_value(5, next_unspent, save_add);
        }
        self.skill_section.0[slot] = next as u8;
        self.has_skill_edits = true;
        self.dirty = true;
        Ok(())
    }

    pub(super) fn apply_reset_skills(&mut self) -> Result<(), ActionRejection> {
        let Some(base_id) = class_skill_base_id(self.char_class_id) else {
            return Err(ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "invalid_skill_mutation",
                "Character class does not have a valid skill table.",
            ));
        };
        let total_spent: i32 = self
            .skill_section
            .iter_skills(base_id)
            .map(|s| i32::from(s.level))
            .sum();
        let alpha = self.save_version == 105;
        let current_unspent = self.attributes.actual_value(5, alpha).unwrap_or(0).max(0);
        let save_add = crate::domain::stats::attribute::char_stat_save_add(5, alpha);
        let max_unspent = char_stat_max_value(5, alpha);
        let raw_next_unspent = current_unspent + total_spent;
        if self.skill_mode == EditMode::Legit && raw_next_unspent > max_unspent {
            return Err(ActionRejection::new(
                RejectionCode::RejectionStatOutOfRange,
                "skill_points_overflow",
                format!(
                    "Resetting skills would refund {total_spent} skill point(s) and exceed the maximum unspent skill points ({max_unspent})."
                ),
            )
            .with_target("skill_points")
            .with_recovery(SuggestedRecovery::SuggestAdjustValue));
        }
        self.skill_section = SkillSection([0u8; SKILL_SECTION_LEN]);
        self.attributes
            .set_value(5, raw_next_unspent.clamp(0, max_unspent), save_add);
        self.has_skill_edits = true;
        self.dirty = true;
        Ok(())
    }
}

#[derive(Default)]
struct SkillLinks {
    meta: Option<&'static crate::data::skill_tree_meta::SkillTreeMeta>,
    unlock_ids: Vec<i32>,
}

fn class_skill_links(base_id: u32) -> [SkillLinks; SKILL_SECTION_LEN] {
    let mut links = std::array::from_fn(|_| SkillLinks::default());
    for slot in 0..SKILL_SECTION_LEN {
        let sid = base_id + slot as u32;
        let Some(meta) = crate::data::skill_tree_meta::skill_tree_meta(sid) else {
            continue;
        };
        links[slot].meta = Some(meta);
        for &prereq in meta.prereqs {
            let Some(parent) = prereq
                .checked_sub(base_id)
                .and_then(|index| links.get_mut(index as usize))
            else {
                continue;
            };
            // Each dependent appears once, in class slot order, even for repeated prerequisites.
            if parent.unlock_ids.last() != Some(&(sid as i32)) {
                parent.unlock_ids.push(sid as i32);
            }
        }
    }
    links
}

fn format_skill_desc(raw: &str, reverse_lines: bool) -> String {
    let lines: Vec<&str> = raw
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if reverse_lines {
        lines.into_iter().rev().collect::<Vec<_>>().join(" ")
    } else {
        lines.join(" ")
    }
}

fn d2_bracket_raw(base: i32, lev: &[i32; 5], lvl: i32) -> i32 {
    if lvl <= 0 || (base == 0 && lev.iter().all(|&x| x == 0)) {
        return 0;
    }
    let mut acc = base;
    let rem = lvl - 1;
    if rem > 0 {
        acc += rem.min(7) * lev[0];
    }
    if rem > 7 {
        acc += (rem - 7).min(8) * lev[1];
    }
    if rem > 15 {
        acc += (rem - 15).min(6) * lev[2];
    }
    if rem > 21 {
        acc += (rem - 21).min(6) * lev[3];
    }
    if rem > 27 {
        acc += (rem - 27) * lev[4];
    }
    acc
}

fn scale_hit_shift(raw: i32, hit_shift: u8) -> i32 {
    ((raw as f64) * 2.0_f64.powi(i32::from(hit_shift) - 8)).round() as i32
}

fn sorceress_mastery_pct(
    base_id: u32,
    e_type: &str,
    skill_bytes: &[u8; SKILL_SECTION_LEN],
    bonuses: &SkillBonusAggregate,
) -> i32 {
    if base_id != crate::data::skill_tree_meta::SORCERESS_CLASS_BASE_SKILL_ID {
        return 0;
    }
    let Some((mastery_id, elem_key, base_pct, per_lvl_pct)) =
        crate::data::skill_tree_meta::sorceress_mastery_scaling(e_type)
    else {
        return 0;
    };
    let slot = (mastery_id - base_id) as usize;
    let base_lvl = i32::from(skill_bytes.get(slot).copied().unwrap_or(0));
    let single_bonus = bonuses.single_skills.get(&mastery_id).copied().unwrap_or(0);
    if base_lvl == 0 && single_bonus == 0 {
        return 0;
    }
    let meta = crate::data::skill_tree_meta::skill_tree_meta(mastery_id);
    let tab_bonus = meta
        .and_then(|m| bonuses.tab_skills.get(usize::from(m.tree_index)).copied())
        .unwrap_or(0);
    let elem_bonus = bonuses.elem_skills.get(elem_key).copied().unwrap_or(0);
    let eff_lvl = (base_lvl + bonuses.all_skills + tab_bonus + elem_bonus + single_bonus).max(1);
    base_pct + per_lvl_pct * eff_lvl
}

pub(super) fn compute_skill_damage(
    meta: &crate::data::skill_tree_meta::SkillTreeMeta,
    pure_level: i32,
    bonus_level: i32,
    item_elem_skill_bonus: i32,
    base_id: u32,
    skill_bytes: &[u8; SKILL_SECTION_LEN],
    bonuses: &SkillBonusAggregate,
) -> Option<SkillDamageView> {
    if meta.max_dam == 0 && meta.e_max == 0 {
        return None;
    }
    let preview_only = pure_level <= 0;
    let calc_level = pure_level.max(1);
    let eff_level = if pure_level > 0 {
        (pure_level + bonus_level).max(1)
    } else {
        1
    };

    let phys_at = |lvl: i32| -> (i32, i32) {
        (
            scale_hit_shift(
                d2_bracket_raw(meta.min_dam, &meta.min_lev_dam, lvl),
                meta.hit_shift,
            ),
            scale_hit_shift(
                d2_bracket_raw(meta.max_dam, &meta.max_lev_dam, lvl),
                meta.hit_shift,
            ),
        )
    };
    let elem_at = |lvl: i32| -> (i32, i32) {
        (
            scale_hit_shift(
                d2_bracket_raw(meta.e_min, &meta.e_min_lev, lvl),
                meta.hit_shift,
            ),
            scale_hit_shift(
                d2_bracket_raw(meta.e_max, &meta.e_max_lev, lvl),
                meta.hit_shift,
            ),
        )
    };

    let (pure_phys_min, pure_phys_max) = phys_at(calc_level);
    let (pure_elem_min, pure_elem_max) = elem_at(calc_level);
    let pure_min = pure_phys_min + pure_elem_min;
    let pure_max = pure_phys_max + pure_elem_max;

    let (eff_phys_min, eff_phys_max) = phys_at(eff_level);
    let (eff_elem_min, eff_elem_max) = elem_at(eff_level);
    let eff_base_min = eff_phys_min + eff_elem_min;
    let eff_base_max = eff_phys_max + eff_elem_max;

    let synergy_pct: i32 = meta
        .synergy_bonuses
        .iter()
        .map(|&(syn_id, pct)| {
            if syn_id >= base_id {
                let slot = (syn_id - base_id) as usize;
                if slot < SKILL_SECTION_LEN {
                    return i32::from(skill_bytes[slot]) * pct;
                }
            }
            0
        })
        .sum();

    let synergy_bonus_min = (pure_min * synergy_pct) / 100;
    let synergy_bonus_max = (pure_max * synergy_pct) / 100;
    let gear_bonus_min = ((eff_base_min - pure_min) * (100 + synergy_pct)) / 100;
    let gear_bonus_max = ((eff_base_max - pure_max) * (100 + synergy_pct)) / 100;
    let eff_after_syn_min = (eff_base_min * (100 + synergy_pct)) / 100;
    let eff_after_syn_max = (eff_base_max * (100 + synergy_pct)) / 100;
    let elem_after_syn_min = (eff_elem_min * (100 + synergy_pct)) / 100;
    let elem_after_syn_max = (eff_elem_max * (100 + synergy_pct)) / 100;

    let mastery_pct = if meta.e_max > 0 {
        sorceress_mastery_pct(base_id, meta.e_type, skill_bytes, bonuses)
    } else {
        0
    };
    let mastery_bonus_min = (elem_after_syn_min * mastery_pct) / 100;
    let mastery_bonus_max = (elem_after_syn_max * mastery_pct) / 100;

    let item_elem_dmg_pct = if meta.e_max > 0 && !meta.e_type.is_empty() {
        bonuses.elem_dmg_pct.get(meta.e_type).copied().unwrap_or(0)
    } else {
        0
    };
    let item_elem_dmg_bonus_min = (elem_after_syn_min * item_elem_dmg_pct) / 100;
    let item_elem_dmg_bonus_max = (elem_after_syn_max * item_elem_dmg_pct) / 100;

    let total_min = eff_after_syn_min + mastery_bonus_min + item_elem_dmg_bonus_min;
    let total_max = eff_after_syn_max + mastery_bonus_max + item_elem_dmg_bonus_max;

    let elem_label = match meta.e_type {
        "fire" => "Fire",
        "cold" => "Cold",
        "ltng" => "Lightning",
        "pois" => "Poison",
        "mag" => "Magic",
        _ => "Physical",
    };
    let elem_type = if meta.max_dam > 0 && meta.e_max > 0 && !meta.e_type.is_empty() {
        format!("Phys + {elem_label}")
    } else {
        elem_label.to_string()
    };

    Some(SkillDamageView {
        elem_type,
        pure_min,
        pure_max,
        synergy_pct,
        synergy_bonus_min,
        synergy_bonus_max,
        gear_bonus_min,
        gear_bonus_max,
        mastery_pct,
        mastery_bonus_min,
        mastery_bonus_max,
        item_elem_skill_bonus,
        item_elem_dmg_pct,
        item_elem_dmg_bonus_min,
        item_elem_dmg_bonus_max,
        total_min,
        total_max,
        preview_only,
    })
}
