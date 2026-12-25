// This software is licensed under the PolyForm Noncommercial License 1.0.0.
// Required Notice: Copyright 2026 N0FreeLunch (https://github.com/N0FreeLunch/d2r-core)

use std::io;

use crate::domain::character::skills::{SkillSection, skill_payload_range};
use crate::domain::forensic::v105::V105SectionMarkerAxiom;
use crate::domain::header::axiom::{CHAR_LEVEL_OFFSET, read_save_version};
use crate::domain::progression::{QuestSection, WaypointSection};
use crate::domain::stats::AttributeSection;
use crate::item::{HuffmanTree, Item};

use super::item_mutation::resolve_item_alpha_mode;
use super::{
    ExpansionSection, SaveSectionMap, map_core_sections, read_mutation_player_items,
    rebuild_player_section,
};

#[derive(Default)]
pub(super) struct StatusEdits<'a> {
    pub(super) attributes: Option<&'a AttributeSection>,
    pub(super) skills: Option<&'a SkillSection>,
    pub(super) quests: Option<&'a QuestSection>,
    pub(super) waypoints: Option<&'a WaypointSection>,
    pub(super) expansion: Option<&'a ExpansionSection>,
}

impl StatusEdits<'_> {
    /// Preserve the detected item dialect when rewriting non-item sections.
    pub(super) fn rebuild_preserving_player_items<E>(
        self,
        bytes: &[u8],
        map: &SaveSectionMap,
        huffman: &HuffmanTree,
        is_alpha: bool,
        map_error: impl Fn(&'static str, io::Error) -> E,
    ) -> Result<Vec<u8>, E> {
        let (items, dialect) = read_mutation_player_items(bytes, huffman, is_alpha)
            .map_err(|e| map_error("Failed to read player items", e))?;
        let item_alpha_mode = resolve_item_alpha_mode(dialect, is_alpha);
        assemble_mapped_status(bytes, map, self, &items, huffman, item_alpha_mode)
            .map_err(|e| map_error("Failed to rebuild save", e))
    }
}

pub fn rebuild_status_and_player_items(
    bytes: &[u8],
    attributes: Option<&AttributeSection>,
    skills: Option<&SkillSection>,
    quests: Option<&QuestSection>,
    waypoints: Option<&WaypointSection>,
    expansion: Option<&ExpansionSection>,
    items: &[Item],
    huffman: &HuffmanTree,
) -> io::Result<Vec<u8>> {
    let item_alpha_mode = read_save_version(bytes) == 105;
    let map = map_core_sections(bytes)?;
    assemble_mapped_status(
        bytes,
        &map,
        StatusEdits {
            attributes,
            skills,
            quests,
            waypoints,
            expansion,
        },
        items,
        huffman,
        item_alpha_mode,
    )
}

// The map describes the original bytes only. Rebuilt sections can move subsequent markers.
fn assemble_mapped_status(
    bytes: &[u8],
    map: &SaveSectionMap,
    edits: StatusEdits<'_>,
    items: &[Item],
    huffman: &HuffmanTree,
    item_alpha_mode: bool,
) -> io::Result<Vec<u8>> {
    let StatusEdits {
        attributes,
        skills,
        quests,
        waypoints,
        expansion,
    } = edits;
    let mut result = Vec::with_capacity(bytes.len() + 64);

    // Keep the write plan bounded to the prefix before the GF section.
    result.extend_from_slice(&bytes[..map.gf_pos]);
    let header_bytes = result.as_mut_slice();
    let section_axiom = V105SectionMarkerAxiom::default();
    let is_alpha = read_save_version(header_bytes) == 105;

    if is_alpha {
        let attr_level = attributes.and_then(|a| a.actual_value(12, true)).map(|v| v as u8);
        let plan = section_axiom.plan_rebuild(
            map.woo_pos,
            map.ws_pos,
            map.w4_pos,
            quests.map(|q| q.as_slice()),
            waypoints.map(|w| w.as_slice()),
            expansion.map(|e| e.as_slice()),
            attr_level,
            CHAR_LEVEL_OFFSET,
        );
        plan.execute(header_bytes).map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
    } else {
        // Synchronize Header Level with Stat Section (id 12) for Retail
        if let Some(attr) = attributes {
            if let Some(lv) = attr.actual_value(12, false) {
                if header_bytes.len() > CHAR_LEVEL_OFFSET {
                    header_bytes[CHAR_LEVEL_OFFSET] = lv as u8;
                }
            }
        }
    }

    // 2. GF Section
    if let Some(attr) = attributes {
        result.extend_from_slice(&attr.to_bytes(is_alpha)?);
    } else {
        result.extend_from_slice(&bytes[map.gf_pos..map.if_pos]);
    }

    // 3. IF Section (Marker + skills)
    let jm0 = map.jm_positions[0];
    let skill_end_original = skill_payload_range(map.if_pos, is_alpha.then_some(jm0)).end;
    if let Some(skills) = skills {
        result.extend_from_slice(section_axiom.if_bytes());
        result.extend_from_slice(skills.as_slice());
    } else {
        result.extend_from_slice(&bytes[map.if_pos..skill_end_original]);
    }

    // 4. Quest/Progression Section (Gap between IF end and first JM)
    // Alpha quest updates are included in the header plan.
    if let Some(quest) = quests.filter(|_| !is_alpha) {
        result.extend_from_slice(quest.as_slice());
    } else if jm0 > skill_end_original {
        result.extend_from_slice(&bytes[skill_end_original..jm0]);
    }

    // 5. Item Sections (Player, Corpse, etc.)
    result.extend_from_slice(&bytes[jm0..]);

    rebuild_player_section(result.into(), items, huffman, item_alpha_mode)
}
