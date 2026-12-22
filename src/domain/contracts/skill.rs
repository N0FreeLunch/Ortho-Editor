//! Domain contracts, wire DTOs, and boundary validators for character skills and respec.
//!
//! Provides granular skill mutation operators, prerequisite validation,
//! and complete skill/stat respec (reset and refund) capabilities.

use std::collections::HashMap;
use std::str::FromStr;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use schemars::JsonSchema;

use super::character::NumericOp;
use super::validation::{FieldViolation, ValidationErrorResponse};
use crate::domain::character::skills::{SkillSection, SKILL_SECTION_LEN};

/// Class-to-code mapping for Diablo II Resurrected.
pub fn class_id_to_code(class_id: u8) -> &'static str {
    crate::domain::character::skills::class_code(class_id).unwrap_or("unknown")
}

/// Base skill ID for a character class (each class has 30 sequential skills).
pub fn class_base_skill_id(class_id: u8) -> Option<u32> {
    crate::domain::character::skills::base_skill_id_for_class(class_id)
}

/// Operation on an individual skill.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SkillOpWireDto {
    /// Skill ID (e.g. 54 for Teleport) or skill name/code.
    pub skill_id: u32,

    /// Mutation operation (Set, Add, or Sub).
    pub op: NumericOp<u8>,
}

impl SkillOpWireDto {
    pub fn new(skill_id: u32, op: NumericOp<u8>) -> Self {
        Self { skill_id, op }
    }
}

impl FromStr for SkillOpWireDto {
    type Err = String;

    /// Parses string formatted as "skill_id:op" (e.g. "54:=20", "64:+1", "36:=0").
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (id_field, op_field) = s
            .split_once(':')
            .ok_or_else(|| format!("Expected 'skill_id:op' format, found: {}", s))?;

        let skill_id = id_field
            .trim()
            .parse::<u32>()
            .map_err(|_| format!("Invalid skill_id '{}'. Must be an integer ID.", id_field))?;

        let op_str = op_field.trim();
        let op = if let Some(stripped) = op_str.strip_prefix('=') {
            let val = stripped
                .parse::<u8>()
                .map_err(|_| format!("Invalid skill level: {}", stripped))?;
            NumericOp::Set(val)
        } else {
            NumericOp::<u8>::from_str(op_str)?
        };

        Ok(SkillOpWireDto { skill_id, op })
    }
}

/// Inbound wire DTO representing skill mutation requests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default, JsonSchema)]
pub struct SkillWireDto {
    /// Specific skill level modifications.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<SkillOpWireDto>,

    /// Unspent skill points modifier (stat 5).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill_points: Option<NumericOp<u8>>,

    /// Complete skill respec flag: resets all allocated skills to 0 and refunds spent points to unspent pool.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub respec: Option<bool>,
}

/// Errors occurring during skill contract validation.
#[derive(Debug, Error)]
pub enum SkillContractError {
    #[error("Validation failed: {0}")]
    ValidationFailed(String),

    #[error("Field validation violations encountered")]
    FieldViolations(HashMap<String, Vec<FieldViolation>>),
}

impl From<SkillContractError> for ValidationErrorResponse {
    fn from(err: SkillContractError) -> Self {
        match err {
            SkillContractError::ValidationFailed(msg) => Self::single(
                "skills",
                FieldViolation::new(
                    "validation_failed",
                    msg,
                    "Ensure the skill mutation payload matches specification.",
                ),
            ),
            SkillContractError::FieldViolations(errors) => Self {
                status: "validation_error",
                code: 422,
                message: "Validation failed for skill mutation payload.",
                errors,
            },
        }
    }
}

/// Infallible domain contract for validated skill mutations.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SkillMutationContract {
    /// Resolved absolute skill levels (skill_id, new_level).
    pub skills: Vec<(u32, u8)>,

    /// New unspent skill points count (if modified).
    pub skill_points: Option<u8>,

    /// Whether full skill respec and point refund was requested.
    pub respec: bool,
}

/// Boundary validator applying game rules and invariants to skill mutations.
pub struct SkillBoundaryValidator;

impl SkillBoundaryValidator {
    pub const MIN_SKILL_LEVEL: u8 = 0;
    pub const MAX_SKILL_LEVEL: u8 = 20;

    pub const MIN_SKILL_POINTS: u8 = 0;
    pub const MAX_SKILL_POINTS: u8 = 255;

    /// Refund the original hard points before applying explicit post-respec edits.
    pub(crate) fn refunded_skill_points(current: u32, skills: Option<&SkillSection>) -> u8 {
        let spent = skills.map_or(0, |section| {
            section.as_slice().iter().copied().map(u32::from).sum()
        });
        current
            .saturating_add(spent)
            .min(u32::from(Self::MAX_SKILL_POINTS)) as u8
    }

    /// Validates an inbound skill wire DTO against class restrictions and current skills state.
    pub fn validate(
        dto: &SkillWireDto,
        class_id: u8,
        current_skills: Option<&SkillSection>,
        current_skill_points: u8,
    ) -> Result<SkillMutationContract, SkillContractError> {
        let mut errors: HashMap<String, Vec<FieldViolation>> = HashMap::new();

        let base_id = match class_base_skill_id(class_id) {
            Some(id) => id,
            None => {
                errors.entry("skills.class".to_string()).or_default().push(
                    FieldViolation::new(
                        "invalid_class",
                        format!("Unknown character class ID {}.", class_id),
                        "Valid class IDs are 0 (Amazon) through 7 (Warlock).",
                    )
                    .with_rejected_value(class_id),
                );
                return Err(SkillContractError::FieldViolations(errors));
            }
        };

        let max_class_skill_id = base_id + (SKILL_SECTION_LEN as u32) - 1;
        let class_code = class_id_to_code(class_id);
        let respec = dto.respec.unwrap_or(false);

        let mut evaluated_skills = Vec::new();
        let mut running_levels: HashMap<u32, u8> = HashMap::new();

        for (idx, op_dto) in dto.skills.iter().enumerate() {
            let field_name = format!("skills.skills[{}].level", idx);

            // 1. Verify skill belongs to character class
            if op_dto.skill_id < base_id || op_dto.skill_id > max_class_skill_id {
                errors.entry(format!("skills.skills[{}].skill_id", idx)).or_default().push(
                    FieldViolation::new(
                        "invalid_skill",
                        format!(
                            "Skill ID {} does not belong to character class '{}'.",
                            op_dto.skill_id, class_code
                        ),
                        format!(
                            "Allowed skill IDs for '{}' are between {} and {}.",
                            class_code, base_id, max_class_skill_id
                        ),
                    )
                    .with_rejected_value(op_dto.skill_id)
                    .with_constraint(base_id as u64, max_class_skill_id as u64),
                );
                continue;
            }

            // 2. Evaluate skill level operation (respec zeroes skills before applying ops,
            //    and sequential ops on the same skill_id build on the prior evaluated level).
            let current_lvl = running_levels.get(&op_dto.skill_id).copied().unwrap_or_else(|| {
                if respec {
                    0
                } else {
                    current_skills
                        .map(|s| s.get_level(base_id, op_dto.skill_id))
                        .unwrap_or(0)
                }
            });

            let evaluated_level = match op_dto.op {
                NumericOp::Set(target) => {
                    if target > Self::MAX_SKILL_LEVEL {
                        Err(FieldViolation::new(
                            "invalid_range",
                            format!(
                                "Skill level {} exceeds maximum allowable hard points of {}.",
                                target, Self::MAX_SKILL_LEVEL
                            ),
                            format!(
                                "Skill hard points must be an integer between {} and {}.",
                                Self::MIN_SKILL_LEVEL, Self::MAX_SKILL_LEVEL
                            ),
                        ).with_rejected_value(target))
                    } else {
                        Ok(target)
                    }
                }
                NumericOp::Add(delta) => {
                    let resulting = u16::from(current_lvl) + u16::from(delta);
                    if resulting > u16::from(Self::MAX_SKILL_LEVEL) {
                        Err(FieldViolation::new(
                            "overflow",
                            format!(
                                "Skill level {} (current {} + delta {}) exceeds maximum allowable of {}.",
                                resulting, current_lvl, delta, Self::MAX_SKILL_LEVEL
                            ),
                            format!("Max allowable increment is {}.", Self::MAX_SKILL_LEVEL.saturating_sub(current_lvl)),
                        ).with_rejected_value(delta))
                    } else {
                        Ok(resulting as u8)
                    }
                }
                NumericOp::Sub(delta) => {
                    if delta > current_lvl {
                        Err(FieldViolation::new(
                            "underflow",
                            format!(
                                "Skill level decrement {} exceeds current level {}.",
                                delta, current_lvl
                            ),
                            format!("Max allowable decrement is {}.", current_lvl),
                        ).with_rejected_value(delta))
                    } else {
                        Ok(current_lvl - delta)
                    }
                }
            };
            match evaluated_level {
                Ok(level) => {
                    running_levels.insert(op_dto.skill_id, level);
                    evaluated_skills.push((op_dto.skill_id, level));
                }
                Err(violation) => errors.entry(field_name).or_default().push(
                    violation.with_constraint(Self::MIN_SKILL_LEVEL as u64, Self::MAX_SKILL_LEVEL as u64),
                ),
            }
        }

        // 3. Unspent skill points evaluation against post-respec pool (8-bit wire cap = 255)
        let effective_skill_points: u8 = if respec {
            Self::refunded_skill_points(u32::from(current_skill_points), current_skills)
        } else {
            current_skill_points
        };
        let evaluated_skill_points = if let Some(ref op) = dto.skill_points {
            match op {
                NumericOp::Set(target) => Some(*target),
                NumericOp::Add(delta) => {
                    let resulting = u16::from(effective_skill_points) + u16::from(*delta);
                    if resulting > u16::from(Self::MAX_SKILL_POINTS) {
                        errors.entry("skills.skill_points".to_string()).or_default().push(
                            FieldViolation::new(
                                "overflow",
                                format!(
                                    "Skill points {} (effective {} + delta {}) exceeds maximum allowable of {}.",
                                    resulting, effective_skill_points, delta, Self::MAX_SKILL_POINTS
                                ),
                                format!(
                                    "Max allowable increment is {}.",
                                    Self::MAX_SKILL_POINTS.saturating_sub(effective_skill_points)
                                ),
                            )
                            .with_rejected_value(*delta)
                            .with_constraint(
                                Self::MIN_SKILL_POINTS as u64,
                                Self::MAX_SKILL_POINTS as u64,
                            ),
                        );
                        None
                    } else {
                        Some(resulting as u8)
                    }
                }
                NumericOp::Sub(delta) => {
                    if *delta > effective_skill_points {
                        errors.entry("skills.skill_points".to_string()).or_default().push(
                            FieldViolation::new(
                                "underflow",
                                format!(
                                    "Skill points decrement {} exceeds current unspent points {}.",
                                    delta, effective_skill_points
                                ),
                                format!("Max allowable decrement is {}.", effective_skill_points),
                            )
                            .with_rejected_value(*delta)
                            .with_constraint(
                                Self::MIN_SKILL_POINTS as u64,
                                Self::MAX_SKILL_POINTS as u64,
                            ),
                        );
                        None
                    } else {
                        Some(effective_skill_points - delta)
                    }
                }
            }
        } else {
            None
        };

        if !errors.is_empty() {
            return Err(SkillContractError::FieldViolations(errors));
        }

        Ok(SkillMutationContract {
            skills: evaluated_skills,
            skill_points: evaluated_skill_points,
            respec,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skill_points_add_and_sub_enforce_wire_bounds() {
        let overflow_dto = SkillWireDto {
            skill_points: Some(NumericOp::Add(50)),
            ..Default::default()
        };
        let err = SkillBoundaryValidator::validate(&overflow_dto, 5, None, 220).unwrap_err();
        match err {
            SkillContractError::FieldViolations(map) => {
                let v = &map["skills.skill_points"][0];
                assert_eq!(v.code, "overflow");
            }
            other => panic!("expected field violations, got {other:?}"),
        }

        let boundary_dto = SkillWireDto {
            skill_points: Some(NumericOp::Add(35)),
            ..Default::default()
        };
        let ok = SkillBoundaryValidator::validate(&boundary_dto, 5, None, 220).unwrap();
        assert_eq!(ok.skill_points, Some(255));

        let underflow_dto = SkillWireDto {
            skill_points: Some(NumericOp::Sub(11)),
            ..Default::default()
        };
        let err = SkillBoundaryValidator::validate(&underflow_dto, 5, None, 10).unwrap_err();
        match err {
            SkillContractError::FieldViolations(map) => {
                assert_eq!(map["skills.skill_points"][0].code, "underflow");
            }
            other => panic!("expected field violations, got {other:?}"),
        }
    }

    #[test]
    fn sequential_ops_on_same_skill_track_running_level() {
        let base = class_base_skill_id(5).unwrap();
        let overflow_dto = SkillWireDto {
            skills: vec![
                SkillOpWireDto::new(base, NumericOp::Add(10)),
                SkillOpWireDto::new(base, NumericOp::Add(15)),
            ],
            ..Default::default()
        };
        let err = SkillBoundaryValidator::validate(&overflow_dto, 5, None, 0).unwrap_err();
        match err {
            SkillContractError::FieldViolations(map) => {
                assert_eq!(map["skills.skills[1].level"][0].code, "overflow");
            }
            other => panic!("expected field violations, got {other:?}"),
        }

        let valid_dto = SkillWireDto {
            skills: vec![
                SkillOpWireDto::new(base, NumericOp::Add(10)),
                SkillOpWireDto::new(base, NumericOp::Sub(3)),
            ],
            ..Default::default()
        };
        let ok = SkillBoundaryValidator::validate(&valid_dto, 5, None, 0).unwrap();
        assert_eq!(ok.skills, vec![(base, 10), (base, 7)]);
    }

    #[test]
    fn respec_evaluates_combined_skills_and_refunded_pool_symmetrically() {
        let base = class_base_skill_id(5).unwrap();
        let mut sec = SkillSection([0u8; SKILL_SECTION_LEN]);
        sec.set_level(base, base, 18);
        sec.set_level(base, base + 1, 10);

        // Even though skill 0 starts at 18 and current unspent is 2, respec zeroes skills to 0
        // and refunds 28 points into the unspent pool (total 30), so Add(5) and Sub(5) are valid.
        let combined_dto = SkillWireDto {
            skills: vec![SkillOpWireDto::new(base, NumericOp::Add(5))],
            skill_points: Some(NumericOp::Sub(5)),
            respec: Some(true),
        };
        let contract = SkillBoundaryValidator::validate(&combined_dto, 5, Some(&sec), 2).unwrap();
        assert!(contract.respec);
        assert_eq!(contract.skills, vec![(base, 5)]);
        assert_eq!(contract.skill_points, Some(25));

        // Capped pool (250 + 28 -> 255) rejects Add(1) after respec instead of saturating silently.
        let cap_add_dto = SkillWireDto {
            skill_points: Some(NumericOp::Add(1)),
            respec: Some(true),
            ..Default::default()
        };
        assert!(SkillBoundaryValidator::validate(&cap_add_dto, 5, Some(&sec), 250).is_err());
    }
}
