// This software is licensed under the PolyForm Noncommercial License 1.0.0.
// Required Notice: Copyright 2026 N0FreeLunch (https://github.com/N0FreeLunch/d2r-core)

use std::io;

use crate::domain::forensic::v105::V105SectionMarkerAxiom;
use crate::domain::header::axiom::{
    ACTIVE_ACT_OFFSET, ACTIVE_WEAPON_OFFSET, CHAR_CLASS_OFFSET, CHAR_LEVEL_OFFSET, CHAR_NAME_LEN,
    CHAR_NAME_OFFSET, CHECKSUM_OFFSET, D2S_MAGIC, EXPANSION_FLAG_OFFSET, FILE_SIZE_OFFSET,
    LAST_PLAYED_OFFSET, MAGIC_OFFSET, MIN_HEADER_LEN, PROGRESS_FLAG_OFFSET, read_header_u32,
    read_save_version,
};
use crate::domain::progression::{QuestSection, WaypointSection};

use super::{ExpansionSection, Header, Save, map_core_sections};

fn parse_ascii_field(bytes: &[u8], offset: usize, len: usize) -> io::Result<String> {
    let end = offset + len;
    if bytes.len() < end {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("Save file is too small for ASCII field at offset {offset}."),
        ));
    }

    let field = &bytes[offset..end];
    let nul = field
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(field.len());
    Ok(String::from_utf8_lossy(&field[..nul]).to_string())
}

impl Save {
    pub fn from_bytes(bytes: &[u8]) -> io::Result<Self> {
        crate::init_rayon_thread_pool();
        if bytes.len() < MIN_HEADER_LEN {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("Save file is too small for a D2R header ({MIN_HEADER_LEN} bytes)."),
            ));
        }

        let magic = read_header_u32(bytes, MAGIC_OFFSET);
        if magic != D2S_MAGIC {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "Invalid magic number: expected 0x{:08X}, got 0x{:08X}",
                    D2S_MAGIC, magic
                ),
            ));
        }

        let version = read_save_version(bytes);
        let file_size = read_header_u32(bytes, FILE_SIZE_OFFSET);
        let checksum = read_header_u32(bytes, CHECKSUM_OFFSET);
        let active_weapon = read_header_u32(bytes, ACTIVE_WEAPON_OFFSET);
        let char_class = bytes[CHAR_CLASS_OFFSET];
        let char_level = bytes[CHAR_LEVEL_OFFSET];
        let active_act = bytes[ACTIVE_ACT_OFFSET];
        let progress_flag = bytes[PROGRESS_FLAG_OFFSET];
        let last_played = read_header_u32(bytes, LAST_PLAYED_OFFSET);
        let char_name = parse_ascii_field(bytes, CHAR_NAME_OFFSET, CHAR_NAME_LEN)?;

        let is_expansion = if version == 105 {
            true // Alpha v105 is structurally expansion even if offset 271 is 0
        } else if bytes.len() > EXPANSION_FLAG_OFFSET {
            (bytes[EXPANSION_FLAG_OFFSET] & 0x20) != 0
        } else {
            true
        };

        let progression = (version == 105).then(|| {
            let map = map_core_sections(bytes).ok();
            V105SectionMarkerAxiom::progression_ranges(
                map.as_ref().and_then(|m| m.woo_pos),
                map.as_ref().and_then(|m| m.ws_pos),
                map.as_ref().and_then(|m| m.w4_pos),
            )
        });

        let header = Header {
            magic,
            version,
            file_size,
            checksum,
            active_weapon,
            char_name,
            char_class,
            char_level,
            active_act,
            progress_flag,
            last_played,
            raw_prefix: bytes[..match version {
                105 => V105SectionMarkerAxiom::V105_HEADER_LEN, // Alpha v105 Fixed Header
                _ => MIN_HEADER_LEN,
            }
            .min(bytes.len())]
                .to_vec(),
            quests: if let Some(ranges) = &progression {
                let start = ranges.quests.start;
                let end = ranges.quests.end;
                if bytes.len() >= start + 12 {
                    Some(QuestSection::from_slice(&bytes[start..end.min(bytes.len())]).with_expansion(is_expansion))
                } else {
                    None
                }
            } else {
                None
            },
            waypoints: if let Some(ranges) = &progression {
                let start = ranges.waypoints.start;
                let end = ranges.waypoints.end;
                if bytes.len() >= start + 2 {
                    Some(WaypointSection::from_slice(&bytes[start..end.min(bytes.len())]).with_expansion(is_expansion))
                } else {
                    None
                }
            } else {
                None
            },
            expansion: if let Some(ranges) = &progression {
                let start = ranges.npc.start;
                let end = ranges.npc.end;
                if bytes.len() >= start + 2 {
                    Some(ExpansionSection::from_slice(&bytes[start..end.min(bytes.len())]).with_expansion(is_expansion))
                } else {
                    None
                }
            } else {
                None
            },
        };

        Ok(Save { header })
    }
}
