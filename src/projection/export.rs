//! Ordered writeback of an editor session to a checksummed save.

use std::borrow::Cow;
use std::cell::LazyCell;

use super::{ContainerKind, EditorSession, export_unsupported_reason};
use crate::domain::contracts::skill::SkillMutationContract;
use crate::domain::progression::axiom::{PROG_START_FILE, V105_WAYPOINT_OFFSET, V105WaypointAxiom};
use crate::item::{HuffmanTree, Item};
use crate::save::{
    class_skill_base_id, map_core_sections, try_apply_character_mutation, try_apply_skill_mutation,
};

impl EditorSession {
    /// Serializes save-persisted edits back into a checksum-valid `.d2s` byte vector.
    pub fn to_save_bytes(&self) -> Result<Vec<u8>, String> {
        if let Some(reason) = self.staged_item_export_reason() {
            return Err(reason.to_owned());
        }
        if let Some(reason) = export_unsupported_reason(self.save_version) {
            return Err(reason);
        }
        if self.source_bytes.len() <= V105_WAYPOINT_OFFSET {
            return Err("Source save buffer is too small for progression writeback".to_string());
        }

        let huffman: LazyCell<HuffmanTree> = LazyCell::new(HuffmanTree::new);
        let mut working = self.export_character_and_skills(&huffman)?;
        self.write_progression(&mut working);
        working = self.write_item_sections(working, &huffman)?;
        crate::save::finalize_save_bytes(&mut working, false)
            .map_err(|e| format!("Failed to finalize exported save checksum: {e}"))?;
        Ok(working)
    }

    fn export_character_and_skills(
        &self,
        huffman: &LazyCell<HuffmanTree>,
    ) -> Result<Vec<u8>, String> {
        let input = if self.has_char_edits {
            Cow::Owned(
                try_apply_character_mutation(&self.source_bytes, &self.char_edits, huffman)
                    .map_err(|e| format!("Failed to write character mutations: {e}"))?,
            )
        } else {
            Cow::Borrowed(self.source_bytes.as_slice())
        };
        if self.has_skill_edits
            && let Some(base_id) = class_skill_base_id(self.char_class_id)
        {
            let alpha = self.save_version == 105;
            let unspent = self
                .attributes
                .actual_value(5, alpha)
                .unwrap_or(0)
                .clamp(0, 255) as u8;
            let skills: Vec<(u32, u8)> = self
                .skill_section
                .iter_skills(base_id)
                .map(|s| (s.skill_id, s.level))
                .collect();
            let contract = SkillMutationContract {
                skills,
                skill_points: Some(unspent),
                respec: false,
            };
            return try_apply_skill_mutation(&input, &contract, huffman)
                .map_err(|e| format!("Failed to write skill mutations: {e}"));
        }
        Ok(input.into_owned())
    }

    fn write_progression(&self, working: &mut [u8]) {
        // Sync quests first; `Progression::sync_to_bytes` also writes `self.progression.waypoints`,
        // so per-difficulty `waypoints_by_diff` are written immediately afterward.
        self.progression.sync_to_bytes(working, true);
        if let Ok(map) = map_core_sections(working)
            && let (Some(ws), Some(w4)) = (map.ws_pos, map.w4_pos)
            && ws < w4
            && w4 <= working.len()
        {
            for wp_set in &self.waypoints_by_diff {
                wp_set.sync_to_section_bytes(&mut working[ws..w4]);
            }
        } else {
            let wp_anchor = PROG_START_FILE + V105WaypointAxiom::start_offset();
            for wp_set in &self.waypoints_by_diff {
                wp_set.sync_to_bytes(&mut working[V105_WAYPOINT_OFFSET..], wp_anchor);
            }
        }
    }

    fn export_items(&self, include: impl Fn(ContainerKind) -> bool) -> Vec<&Item> {
        self.player_items_with_container
            .iter()
            .enumerate()
            .filter(|(i, _)| include(self.item_cards[*i].container))
            .map(|(_, (item, _))| item)
            .collect()
    }

    fn write_item_sections(
        &self,
        mut working: Vec<u8>,
        huffman: &LazyCell<HuffmanTree>,
    ) -> Result<Vec<u8>, String> {
        if self.has_item_edits {
            let items = self.export_items(|container| {
                !matches!(
                    container,
                    ContainerKind::MercEquipment
                        | ContainerKind::MercReplaced
                        | ContainerKind::TempInventory
                        | ContainerKind::Cursor
                )
            });
            let alpha = self.item_dialect == "alpha";
            working = crate::save::rebuild_player_section(working.into(), &items, huffman, alpha)
                .map_err(|e| format!("Failed to write item mutations: {e}"))?;
        }
        if self.has_merc_edits || self.has_item_edits {
            let merc_items =
                self.export_items(|container| container == ContainerKind::MercEquipment);
            let alpha = self.item_dialect == "alpha";
            working = crate::save::rebuild_mercenary_section_owned(
                working,
                &self.merc_state,
                &merc_items,
                self.merc_hired,
                huffman,
                alpha,
            )
            .map_err(|e| format!("Failed to write mercenary mutations: {e}"))?;
        }
        Ok(working)
    }
}

#[cfg(test)]
#[d2r_macros::invariant_test]
fn export_selection_borrows_session_items_in_order() {
    let bytes = include_bytes!("../../tests/fixtures/savegames/original/amazon_10_scrolls.d2s");
    let session = EditorSession::from_bytes(bytes, "amazon_10_scrolls.d2s").unwrap();
    let selected = session.export_items(|_| true);

    assert!(!selected.is_empty());
    assert_eq!(selected.len(), session.player_items_with_container.len());
    for (selected, (source, _)) in selected
        .into_iter()
        .zip(&session.player_items_with_container)
    {
        assert!(std::ptr::eq(selected, source));
    }
}
