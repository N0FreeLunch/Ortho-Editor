//! Domain contracts, wire DTOs, and operations for batch item modifications.
//!
//! Provides mass-convenience capabilities such as full inventory repair,
//! bulk item identification, and mass socket unlocking.

use serde::{Deserialize, Serialize};
use schemars::JsonSchema;

/// Inbound wire DTO representing batch item mutation requests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default, JsonSchema)]
pub struct BatchItemWireDto {
    /// Restore all damaged items in inventory, body, and stash to maximum durability.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repair_all: Option<bool>,

    /// Identify all unidentified items across all character inventory containers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub identify_all: Option<bool>,

    /// Add sockets to all unsocketed eligible items up to their base max (or capped at count).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub socket_all: Option<u8>,
}

/// Infallible domain contract for validated batch item operations.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BatchItemContract {
    pub repair_all: bool,
    pub identify_all: bool,
    pub socket_all: Option<u8>,
}

impl From<BatchItemWireDto> for BatchItemContract {
    fn from(dto: BatchItemWireDto) -> Self {
        Self {
            repair_all: dto.repair_all.unwrap_or(false),
            identify_all: dto.identify_all.unwrap_or(false),
            socket_all: dto.socket_all,
        }
    }
}

impl BatchItemContract {
    pub const MAX_SOCKETS: u8 = super::item::ItemBoundaryValidator::MAX_SOCKETS;

    /// Validates an inbound batch item wire DTO against socket bounds (0..=6).
    pub fn validate(dto: &BatchItemWireDto) -> Result<Self, super::validation::FieldViolation> {
        Self::validate_socket_all(dto.socket_all)?;
        Ok(Self::from(dto.clone()))
    }

    pub(crate) fn validate_socket_all(
        socket_all: Option<u8>,
    ) -> Result<(), super::validation::FieldViolation> {
        if let Some(count) = socket_all
            && count > Self::MAX_SOCKETS
        {
            return Err(super::validation::FieldViolation::new(
                "invalid_range",
                format!(
                    "Batch socket count {} exceeds maximum allowable of {}.",
                    count,
                    Self::MAX_SOCKETS
                ),
                format!(
                    "Batch socket count must be an integer between 0 and {}.",
                    Self::MAX_SOCKETS
                ),
            )
            .with_rejected_value(count)
            .with_constraint(0, Self::MAX_SOCKETS as u64));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_item_socket_all_bounds_match_max_sockets() {
        for valid in [None, Some(0), Some(BatchItemContract::MAX_SOCKETS)] {
            let dto = BatchItemWireDto {
                socket_all: valid,
                ..Default::default()
            };
            let contract = BatchItemContract::validate(&dto).expect("valid socket_all bound");
            assert_eq!(contract.socket_all, valid);
        }

        for invalid in [BatchItemContract::MAX_SOCKETS + 1, u8::MAX] {
            let dto = BatchItemWireDto {
                socket_all: Some(invalid),
                ..Default::default()
            };
            let err = BatchItemContract::validate(&dto).expect_err("out-of-range socket_all must fail");
            assert_eq!(err.code, "invalid_range");
        }
    }
}
