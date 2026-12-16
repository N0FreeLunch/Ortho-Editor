use super::{SaveMutationContract, SaveMutationPipeline};
use crate::domain::contracts::validation::ValidationErrorResponse;
use crate::item::HuffmanTree;

impl SaveMutationPipeline {
    /// Applies all mutations defined in the contract atomically in memory.
    pub fn execute(
        save_bytes: &[u8],
        contract: &SaveMutationContract,
        huffman: &HuffmanTree,
    ) -> Result<Vec<u8>, ValidationErrorResponse> {
        let mut current = save_bytes.to_vec();

        // 1. Character profile & attributes
        if let Some(ref char_c) = contract.character {
            current = crate::save::try_apply_character_mutation(&current, char_c, huffman)
                .map_err(ValidationErrorResponse::from)?;
        }

        // 2. Waypoints
        if let Some(ref wp_c) = contract.waypoints {
            current = crate::save::try_apply_waypoint_mutation(&current, wp_c)
                .map_err(ValidationErrorResponse::from)?;
        }

        // 3. Skills & Respec
        if let Some(ref skill_c) = contract.skills {
            current = crate::save::try_apply_skill_mutation(&current, skill_c, huffman)
                .map_err(ValidationErrorResponse::from)?;
        }

        // 4. Batch Item Operations
        if let Some(ref batch_c) = contract.batch_items {
            current = crate::save::try_apply_batch_item_mutation(&current, batch_c, huffman)
                .map_err(ValidationErrorResponse::from)?;
        }

        // 5. Individual Items
        for item_c in &contract.items {
            current = crate::save::try_apply_item_mutation(&current, item_c, huffman)
                .map_err(ValidationErrorResponse::from)?;
        }

        Ok(current)
    }
}
