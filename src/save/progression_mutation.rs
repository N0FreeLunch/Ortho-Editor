// This software is licensed under the PolyForm Noncommercial License 1.0.0.
// Required Notice: Copyright 2026 N0FreeLunch (https://github.com/N0FreeLunch/d2r-core)

use std::io;

use crate::domain::character::skills::SKILL_SECTION_LEN;
use crate::domain::header::axiom::{read_save_version, try_read_save_class};
use crate::domain::stats::AttributeSection;
use crate::item::HuffmanTree;

use super::item_mutation::resolve_item_alpha_mode;
use super::status_assembler::{StatusEdits, rebuild_status_and_player_items_with_item_mode};
use super::{finalize_save_bytes, map_core_sections, read_mutation_player_items};

/// Result of attempting to apply a waypoint mutation.
/// Either the modified save bytes or a structured domain ProgressionContractError.
pub fn try_apply_waypoint_mutation(
    bytes: &[u8],
    contract: &crate::domain::contracts::WaypointMutationContract,
) -> Result<Vec<u8>, crate::domain::contracts::ProgressionContractError> {
    let is_expansion = crate::domain::header::axiom::is_expansion_save(bytes);
    contract.validate_for_save(is_expansion)?;

    let map = map_core_sections(bytes).map_err(|e| {
        crate::domain::contracts::ProgressionContractError::ValidationFailed(format!("Failed to map sections: {}", e))
    })?;
    let ws_pos = map.ws_pos.ok_or_else(|| {
        crate::domain::contracts::ProgressionContractError::ValidationFailed("WS (Waypoint Section) marker not found".to_string())
    })?;

    let w4_pos = map.w4_pos.ok_or_else(|| {
        crate::domain::contracts::ProgressionContractError::ValidationFailed("w4 marker not found after WS section".to_string())
    })?;

    if w4_pos <= ws_pos || w4_pos > bytes.len() {
        return Err(crate::domain::contracts::ProgressionContractError::ValidationFailed(
            "Invalid waypoint section boundaries".to_string(),
        ));
    }

    let mut working = bytes.to_vec();

    let difficulties: Vec<u8> = match contract.target_difficulty {
        Some(diff) => vec![diff.to_u8()],
        None => vec![0, 1, 2], // Normal, Nightmare, Hell
    };

    for &diff in &difficulties {
        let mut wp_set = crate::domain::progression::WaypointSet::from_section_bytes(
            &working[ws_pos..w4_pos],
            diff,
            is_expansion,
        );

        if contract.unlock_all {
            for wp in wp_set.waypoints_mut() {
                wp.set_active(true);
            }
        }

        for target_name in &contract.activate_waypoints {
            let mut activated_act = None;
            if let Some(wp) = wp_set.waypoints_mut().iter_mut().find(|w| w.name() == target_name) {
                wp.set_active(true);
                if wp.index() != 0 {
                    activated_act = Some(wp.act());
                }
            }
            if let Some(act) = activated_act
                && let Some(town_wp) = wp_set
                    .waypoints_mut()
                    .iter_mut()
                    .find(|w| w.act() == act && w.index() == 0)
            {
                town_wp.set_active(true);
            }
        }

        wp_set.sync_to_section_bytes(&mut working[ws_pos..w4_pos]);
    }

    finalize_save_bytes(&mut working, false).map_err(|e| {
        crate::domain::contracts::ProgressionContractError::ValidationFailed(format!("Failed to finalize checksum: {}", e))
    })?;
    Ok(working)
}

/// Applies waypoint mutations to a character save file based on a verified contract.
pub fn apply_waypoint_mutation(
    bytes: &[u8],
    contract: &crate::domain::contracts::WaypointMutationContract,
) -> io::Result<Vec<u8>> {
    try_apply_waypoint_mutation(bytes, contract)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))
}

/// Result of attempting to apply a skill mutation.
/// Either the modified save bytes or a structured domain SkillContractError.
pub fn try_apply_skill_mutation(
    bytes: &[u8],
    contract: &crate::domain::contracts::SkillMutationContract,
    huffman: &HuffmanTree,
) -> Result<Vec<u8>, crate::domain::contracts::SkillContractError> {
    let map = map_core_sections(bytes).map_err(|e| {
        crate::domain::contracts::SkillContractError::ValidationFailed(format!("Failed to map sections: {}", e))
    })?;
    let version = read_save_version(bytes);
    let is_alpha = version == 105;
    let char_class = try_read_save_class(bytes).unwrap_or_default();
    let base_skill_id = crate::domain::contracts::class_base_skill_id(char_class).unwrap_or(0);

    let mut attrs = AttributeSection::parse(bytes, map.gf_pos, map.if_pos).map_err(|e| {
        crate::domain::contracts::SkillContractError::ValidationFailed(format!("Failed to parse attributes: {}", e))
    })?;

    let mut skills_section = crate::domain::character::skills::parse_skill_section(
        bytes,
        map.if_pos,
        map.jm_positions.first().copied(),
    )
    .map_err(|e| {
        crate::domain::contracts::SkillContractError::ValidationFailed(format!("Failed to parse skills: {}", e))
    })?;

    if contract.respec {
        // Sum all allocated hard points across 30 class skills
        let total_spent: u32 = skills_section
            .iter_skills(base_skill_id)
            .map(|sl| sl.level as u32)
            .sum();

        // Zero out 30 skills in SkillSection
        for idx in 0..SKILL_SECTION_LEN {
            skills_section.0[idx] = 0;
        }

        // Refund points to stat 5 (newskills), clamped to the 8-bit wire cap (255).
        let current_unspent = attrs.actual_value(5, is_alpha).unwrap_or(0).max(0) as u32;
        let refunded_unspent = (current_unspent + total_spent)
            .min(u32::from(crate::domain::contracts::SkillBoundaryValidator::MAX_SKILL_POINTS));
        attrs.set_actual_value(5, refunded_unspent as i32, is_alpha);
    }

    // Apply explicit skill level assignments
    for &(skill_id, level) in &contract.skills {
        skills_section.set_level(base_skill_id, skill_id, level);
    }

    // Apply explicit skill points
    if let Some(pts) = contract.skill_points {
        attrs.set_actual_value(5, pts as i32, is_alpha);
    }

    let (items, dialect) = read_mutation_player_items(bytes, huffman, is_alpha).map_err(|e| {
        crate::domain::contracts::SkillContractError::ValidationFailed(format!("Failed to read player items: {}", e))
    })?;
    let item_alpha_mode = resolve_item_alpha_mode(dialect, is_alpha);

    rebuild_status_and_player_items_with_item_mode(
        bytes,
        StatusEdits {
            attributes: Some(&attrs),
            skills: Some(&skills_section),
            ..Default::default()
        },
        &items,
        huffman,
        item_alpha_mode,
    ).map_err(|e| {
        crate::domain::contracts::SkillContractError::ValidationFailed(format!("Failed to rebuild save: {}", e))
    })
}
