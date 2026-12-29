// This software is licensed under the PolyForm Noncommercial License 1.0.0.
// Required Notice: Copyright 2026 N0FreeLunch (https://github.com/N0FreeLunch/d2r-core)

use std::io;

use crate::domain::forensic::v105::V105SectionMarkerAxiom;
use crate::domain::header::axiom::{
    ACTIVE_ACT_OFFSET, ACTIVE_WEAPON_OFFSET, CHAR_CLASS_OFFSET, CHAR_LEVEL_OFFSET,
    CHAR_NAME_LEN, CHAR_NAME_OFFSET, CHECKSUM_OFFSET, FILE_SIZE_OFFSET,
    LAST_PLAYED_OFFSET, MAGIC_OFFSET, MIN_HEADER_LEN, PROGRESS_FLAG_OFFSET, VERSION_OFFSET,
};

use super::{ExpansionSection, Header, QuestSection, SaveSectionMap, WaypointSection};

fn write_u32_le(bytes: &mut [u8], offset: usize, value: u32) -> io::Result<()> {
    let end = offset + 4;
    if end > bytes.len() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("Buffer too small for u32 write at offset {offset}."),
        ));
    }
    bytes[offset..end].copy_from_slice(&value.to_le_bytes());
    Ok(())
}

fn write_ascii_nul_padded(
    bytes: &mut [u8],
    offset: usize,
    len: usize,
    value: &str,
) -> io::Result<()> {
    let end = offset + len;
    if end > bytes.len() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("Buffer too small for ASCII field at offset {offset}."),
        ));
    }

    if !value.is_ascii() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Character name must be ASCII.",
        ));
    }

    let bytes_value = value.as_bytes();
    if bytes_value.len() >= len {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "Character name too long (max {} bytes without terminator).",
                len - 1
            ),
        ));
    }

    write_nul_padded_field(&mut bytes[offset..end], bytes_value);
    Ok(())
}

/// Writes a payload that has already been bounded to leave a NUL terminator.
pub(super) fn write_nul_padded_field(field: &mut [u8], payload: &[u8]) {
    field.fill(0);
    field[..payload.len()].copy_from_slice(payload);
}

/// Optional progression data shared by standalone headers and mapped status writes.
pub(super) struct ProgressionSections<'a> {
    pub(super) quests: Option<&'a QuestSection>,
    pub(super) waypoints: Option<&'a WaypointSection>,
    pub(super) expansion: Option<&'a ExpansionSection>,
}

impl ProgressionSections<'_> {
    pub(super) fn write_v105(
        self,
        header: &mut [u8],
        map: Option<&SaveSectionMap>,
        attr_level: Option<u8>,
    ) -> io::Result<()> {
        V105SectionMarkerAxiom
            .plan_rebuild(
                map.and_then(|m| m.woo_pos),
                map.and_then(|m| m.ws_pos),
                map.and_then(|m| m.w4_pos),
                self.quests.map(QuestSection::as_slice),
                self.waypoints.map(WaypointSection::as_slice),
                self.expansion.map(ExpansionSection::as_slice),
                attr_level,
                CHAR_LEVEL_OFFSET,
            )
            .execute(header)
            .map_err(io::Error::other)
    }
}

impl Header {
    pub fn to_bytes(&self) -> io::Result<Vec<u8>> {
        let mut bytes = self.raw_prefix.clone();
        if self.version == 105 {
            ProgressionSections {
                quests: self.quests.as_ref(),
                waypoints: self.waypoints.as_ref(),
                expansion: self.expansion.as_ref(),
            }
            .write_v105(&mut bytes, None, None)?;
        }

        if bytes.len() < MIN_HEADER_LEN {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Stored header prefix is too short.",
            ));
        }

        write_u32_le(&mut bytes, MAGIC_OFFSET, self.magic)?;
        write_u32_le(&mut bytes, VERSION_OFFSET, self.version)?;
        write_u32_le(&mut bytes, FILE_SIZE_OFFSET, self.file_size)?;
        write_u32_le(&mut bytes, CHECKSUM_OFFSET, self.checksum)?;
        write_u32_le(&mut bytes, ACTIVE_WEAPON_OFFSET, self.active_weapon)?;

        if CHAR_CLASS_OFFSET >= bytes.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Header prefix is too short for class.",
            ));
        }
        bytes[CHAR_CLASS_OFFSET] = self.char_class;

        if CHAR_LEVEL_OFFSET >= bytes.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Header prefix is too short for level.",
            ));
        }
        bytes[CHAR_LEVEL_OFFSET] = self.char_level;
        bytes[ACTIVE_ACT_OFFSET] = self.active_act;
        bytes[PROGRESS_FLAG_OFFSET] = self.progress_flag;

        write_u32_le(&mut bytes, LAST_PLAYED_OFFSET, self.last_played)?;
        write_ascii_nul_padded(&mut bytes, CHAR_NAME_OFFSET, CHAR_NAME_LEN, &self.char_name)?;

        Ok(bytes)
    }
}
