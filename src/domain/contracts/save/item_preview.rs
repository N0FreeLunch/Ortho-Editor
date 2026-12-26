use std::borrow::Cow;
use std::collections::HashMap;

use super::{SaveMutationDto, append_field_violations};
use crate::domain::contracts::batch_item::BatchItemContract;
use crate::domain::contracts::item::{
    ItemBoundaryValidator, ItemContractError, ItemMutationContract,
};
use crate::domain::contracts::validation::{FieldViolation, ValidationErrorResponse};
use crate::item::HuffmanTree;
use crate::save::{PlayerItemEdit, try_apply_batch_item_mutation};

fn append_item_violations(
    errors: &mut HashMap<String, Vec<FieldViolation>>,
    prefix: &str,
    error: ItemContractError,
) {
    append_field_violations(
        errors,
        ValidationErrorResponse::from(error)
            .errors
            .into_iter()
            .map(|(field, violations)| {
                let field = if field == "item" {
                    prefix.to_string()
                } else {
                    format!("{prefix}.{}", field.strip_prefix("item.").unwrap_or(&field))
                };
                (field, violations)
            }),
    );
}

pub(super) fn validate(
    dto: &SaveMutationDto,
    save_bytes: &[u8],
    huffman: &HuffmanTree,
    errors: &mut HashMap<String, Vec<FieldViolation>>,
) -> (Option<BatchItemContract>, Vec<ItemMutationContract>) {
    // Batch edits precede individual edits in the execution pipeline.
    let validated_batch_items = if let Some(ref batch_dto) = dto.batch_items {
        match BatchItemContract::validate(batch_dto) {
            Ok(contract) => Some(contract),
            Err(violation) => {
                errors
                    .entry("batch_items.socket_all".to_string())
                    .or_default()
                    .push(violation);
                None
            }
        }
    } else {
        None
    };
    let mut preview = Cow::Borrowed(save_bytes);
    if !dto.items.is_empty()
        && let Some(batch) = &validated_batch_items
    {
        match try_apply_batch_item_mutation(save_bytes, batch, huffman) {
            Ok(bytes) => preview = Cow::Owned(bytes),
            Err(error) => append_item_violations(errors, "batch_items", error),
        }
    }

    let mut validated_items = Vec::new();
    for (item_idx, item_dto) in dto.items.iter().enumerate() {
        let field_prefix = format!("items[{}]", item_idx);
        let edit = PlayerItemEdit::read(&preview, huffman);
        let target = edit.as_ref().ok().and_then(|state| state.target(&item_dto.target));
        let target_item = match target {
            Some(item) => item,
            None => {
                errors
                    .entry(format!("{}.target", field_prefix))
                    .or_default()
                    .push(FieldViolation::new(
                        "item_not_found",
                        format!(
                            "No item found matching criteria (index={:?}, code={:?}, slot={:?}).",
                            item_dto.target.index, item_dto.target.code, item_dto.target.slot
                        ),
                        "Check target index, 3-letter item code, or equipment slot name.",
                    ));
                continue;
            }
        };

        let validation =
            ItemBoundaryValidator::validate(item_dto, Some(target_item)).and_then(|contract| {
                // Only materialize an intermediate save when a later request needs it.
                let next = if item_idx + 1 < dto.items.len() {
                    Some(edit?.apply(&contract)?)
                } else {
                    None
                };
                Ok((contract, next))
            });
        match validation {
            Ok((contract, next)) => {
                if let Some(bytes) = next {
                    preview = Cow::Owned(bytes);
                }
                validated_items.push(contract);
            }
            Err(error) => {
                append_item_violations(errors, &field_prefix, error);
            }
        }
    }

    (validated_batch_items, validated_items)
}
