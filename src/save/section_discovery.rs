// This software is licensed under the PolyForm Noncommercial License 1.0.0.
// Required Notice: Copyright 2026 N0FreeLunch (https://github.com/N0FreeLunch/d2r-core)

use std::io;

use crate::domain::forensic::v105::{V105JmMarkerAxiom, V105SectionMarkerAxiom};
use crate::domain::header::axiom::try_read_save_version;

use super::SaveSectionMap;

pub fn find_jm_markers(bytes: &[u8]) -> Vec<usize> {
    let axiom = V105JmMarkerAxiom::default();
    axiom.scan(bytes)
}

pub fn map_core_sections(bytes: &[u8]) -> io::Result<SaveSectionMap> {
    let version = try_read_save_version(bytes).unwrap_or(0);

    let section_axiom = V105SectionMarkerAxiom::default();
    let gf_pos = section_axiom.find_gf(bytes).ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidData, "gf marker not found in save file")
    })?;
    let if_pos = section_axiom.find_if(bytes).ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidData, "if marker not found in save file")
    })?;
    let jm_axiom = V105JmMarkerAxiom::default();
    let jm_positions = jm_axiom.scan(bytes);
    if jm_positions.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "No JM markers found in save file",
        ));
    }
    if !(gf_pos < if_pos && if_pos < jm_positions[0]) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Save markers are out of order",
        ));
    }

    let (woo_pos, ws_pos, w4_pos, jf_pos, kf_pos, lf_pos) = if version == 105 {
        (
            section_axiom.find_woo(bytes), // 'Woo!'
            section_axiom.find_ws(bytes),  // 'WS'
            section_axiom.find_w4(bytes),  // 'w4'
            section_axiom.find_jf(bytes),  // Mercenary marker
            section_axiom.find_kf(bytes),  // Mercenary data marker 1
            section_axiom.find_lf(bytes),  // Mercenary data marker 2
        )
    } else {
        (None, None, None, None, None, None)
    };

    Ok(SaveSectionMap {
        gf_pos,
        if_pos,
        jm_positions,
        woo_pos,
        ws_pos,
        w4_pos,
        jf_pos,
        kf_pos,
        lf_pos,
    })
}

pub fn gf_payload_range(map: &SaveSectionMap) -> std::ops::Range<usize> {
    let section_axiom = V105SectionMarkerAxiom::default();
    let start = map.gf_pos + section_axiom.gf_len();
    start..map.if_pos
}
