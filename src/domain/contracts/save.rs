//! Top-level Save Mutation DTO, unified validator, and atomic execution pipeline.
//!
//! Provides a single unified entrypoint (Unit of Work) that aggregates all sub-domain
//! mutations (character, skills, waypoints, items, batch operations), executes
//! simultaneous multi-field validation, and applies changes in a single atomic memory transaction.

mod item_preview;
mod pipeline;

use std::collections::HashMap;
use serde::{Deserialize, Serialize};

use super::batch_item::{BatchItemContract, BatchItemWireDto};
use super::character::{
    CharacterBoundaryValidator, CharacterMutationContract, CharacterSnapshot, CharacterWireDto,
};
use super::item::{ItemMutationContract, ItemWireDto};
use super::progression::{
    WaypointMutationContract, WaypointWireDto,
};
use super::skill::{
    SkillBoundaryValidator, SkillContractError, SkillMutationContract, SkillWireDto,
};
use super::validation::{FieldViolation, ValidationErrorResponse};
use schemars::JsonSchema;
use crate::domain::character::skills::parse_skill_section;
use crate::domain::stats::AttributeSection;
use crate::item::HuffmanTree;
use crate::domain::header::axiom::try_read_save_class;
use crate::save::map_core_sections;

/// Root wire DTO representing an integrated save mutation request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default, JsonSchema)]
pub struct SaveMutationDto {
    /// Character attributes, level, and stats.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub character: Option<CharacterWireDto>,

    /// Waypoint activation across difficulties.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waypoints: Option<WaypointWireDto>,

    /// Character skills and respec.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skills: Option<SkillWireDto>,

    /// Granular single-item mutations.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<ItemWireDto>,

    /// Mass/bulk item operations (repair all, identify all, socket all).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub batch_items: Option<BatchItemWireDto>,
}

/// Infallible top-level domain contract for atomic save mutation.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SaveMutationContract {
    pub character: Option<CharacterMutationContract>,
    pub waypoints: Option<WaypointMutationContract>,
    pub skills: Option<SkillMutationContract>,
    pub items: Vec<ItemMutationContract>,
    pub batch_items: Option<BatchItemContract>,
}

fn append_field_violations(
    errors: &mut HashMap<String, Vec<FieldViolation>>,
    incoming: impl IntoIterator<Item = (String, Vec<FieldViolation>)>,
) {
    for (field, violations) in incoming {
        errors.entry(field).or_default().extend(violations);
    }
}

/// Unified multi-domain boundary validator.
pub struct SaveMutationValidator;

impl SaveMutationValidator {
    /// Validates all requested mutations, staging item edits in execution order.
    ///
    /// If ANY field fails validation across any section, all violations are aggregated
    /// and returned as a single RFC 7807 422 `ValidationErrorResponse`.
    pub fn validate(
        dto: &SaveMutationDto,
        save_bytes: &[u8],
        huffman: &HuffmanTree,
    ) -> Result<SaveMutationContract, ValidationErrorResponse> {
        let mut errors: HashMap<String, Vec<FieldViolation>> = HashMap::new();

        let map = map_core_sections(save_bytes).map_err(|e| {
            ValidationErrorResponse::single(
                "save",
                FieldViolation::new(
                    "corrupted_save",
                    format!("Failed to parse save sections: {}", e),
                    "Ensure the input savefile is valid and uncorrupted.",
                ),
            )
        })?;

        let version = crate::domain::header::axiom::read_save_version(save_bytes);
        let is_alpha = version == 105;
        let char_class = try_read_save_class(save_bytes).unwrap_or_default();

        let attrs = AttributeSection::parse(save_bytes, map.gf_pos, map.if_pos).ok();
        let current_skill_points = attrs
            .as_ref()
            .and_then(|a| a.actual_value(5, is_alpha))
            .map(|v| v.max(0) as u8)
            .unwrap_or(0);

        let skills_section = parse_skill_section(
            save_bytes,
            map.if_pos,
            map.jm_positions.first().copied(),
        )
        .ok();

        // 1. Character Boundary Validation
        let validated_character = if let Some(ref char_dto) = dto.character {
            match CharacterMutationContract::try_from(char_dto.clone()) {
                Ok(char_contract) => {
                    let snapshot = CharacterSnapshot::from_attributes(attrs.as_ref(), is_alpha);

                    match CharacterBoundaryValidator::validate_mutation(&snapshot, &char_contract) {
                        Ok(_) => Some(char_contract),
                        Err(err) => {
                            let resp = ValidationErrorResponse::from(err);
                            append_field_violations(&mut errors, resp.errors);
                            None
                        }
                    }
                }
                Err(err) => {
                    let resp = ValidationErrorResponse::from(err);
                    append_field_violations(&mut errors, resp.errors);
                    None
                }
            }
        } else {
            None
        };

        // 2. Waypoint Validation
        let is_expansion = crate::domain::header::axiom::is_expansion_save(save_bytes);
        let validated_waypoints = if let Some(ref wp_dto) = dto.waypoints {
            match WaypointMutationContract::try_from(wp_dto.clone())
                .and_then(|c| c.validate_for_save(is_expansion).map(|()| c))
            {
                Ok(contract) => Some(contract),
                Err(err) => {
                    let resp = ValidationErrorResponse::from(err);
                    append_field_violations(&mut errors, resp.errors);
                    None
                }
            }
        } else {
            None
        };

        // 3. Skills Validation
        let validated_skills = if let Some(ref skill_dto) = dto.skills {
            match SkillBoundaryValidator::validate(
                skill_dto,
                char_class,
                skills_section.as_ref(),
                current_skill_points,
            ) {
                Ok(contract) => Some(contract),
                Err(SkillContractError::FieldViolations(errs)) => {
                    append_field_violations(&mut errors, errs);
                    None
                }
                Err(err) => {
                    let resp = ValidationErrorResponse::from(err);
                    append_field_violations(&mut errors, resp.errors);
                    None
                }
            }
        } else {
            None
        };

        let (validated_batch_items, validated_items) =
            item_preview::validate(dto, save_bytes, huffman, is_alpha, &mut errors);

        if !errors.is_empty() {
            return Err(ValidationErrorResponse {
                status: "validation_error",
                code: 422,
                message: "Validation failed for save mutation payload.",
                errors,
            });
        }

        Ok(SaveMutationContract {
            character: validated_character,
            waypoints: validated_waypoints,
            skills: validated_skills,
            items: validated_items,
            batch_items: validated_batch_items,
        })
    }
}

/// Atomic execution pipeline for validated save contracts.
pub struct SaveMutationPipeline;
