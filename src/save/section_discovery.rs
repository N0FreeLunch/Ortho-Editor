// This software is licensed under the PolyForm Noncommercial License 1.0.0.
// Required Notice: Copyright 2026 N0FreeLunch (https://github.com/N0FreeLunch/d2r-core)

use std::io;

use crate::domain::forensic::v105::{MercenaryFooter, V105JmMarkerAxiom, V105SectionMarkerAxiom};
use crate::domain::header::axiom::{MIN_HEADER_LEN, try_read_save_version};

use super::SaveSectionMap;

pub fn find_jm_markers(bytes: &[u8]) -> Vec<usize> {
    V105JmMarkerAxiom.scan(bytes)
}

pub fn map_core_sections(bytes: &[u8]) -> io::Result<SaveSectionMap> {
    let version = try_read_save_version(bytes).unwrap_or(0);

    let section_axiom = V105SectionMarkerAxiom;
    let gf_pos = section_axiom.find_gf(bytes).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "gf marker not found in save file",
        )
    })?;
    let if_pos = section_axiom.find_if(bytes).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "if marker not found in save file",
        )
    })?;
    let jm_positions = find_jm_markers(bytes);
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
        let hdr_prog_start = if gf_pos >= MIN_HEADER_LEN {
            MIN_HEADER_LEN
        } else {
            0
        };
        let woo_pos = section_axiom
            .find_woo(&bytes[hdr_prog_start..gf_pos])
            .map(|rel| hdr_prog_start + rel);
        let ws_start = woo_pos.map_or(hdr_prog_start, |p| {
            (p + section_axiom.woo_len()).min(gf_pos)
        });
        let ws_pos = section_axiom
            .find_ws(&bytes[ws_start..gf_pos])
            .map(|rel| ws_start + rel);
        let w4_start = ws_pos
            .map(|p| (p + section_axiom.ws_len()).min(gf_pos))
            .or_else(|| woo_pos.map(|p| (p + section_axiom.woo_len()).min(gf_pos)))
            .unwrap_or(hdr_prog_start);
        let w4_pos = section_axiom
            .find_w4(&bytes[w4_start..gf_pos])
            .map(|rel| w4_start + rel);

        let jf_start = jm_positions
            .get(1)
            .copied()
            .unwrap_or(jm_positions[0])
            .saturating_add(4)
            .min(bytes.len());
        let jf_pos = section_axiom
            .find_jf(&bytes[jf_start..])
            .map(|rel| jf_start + rel);

        let kf_start = jf_pos.map_or(bytes.len(), |p| {
            (p + section_axiom.jf_len()).min(bytes.len())
        });
        let mut standard_kf = None;
        let mut cursor = kf_start;
        while cursor < bytes.len() {
            if let Some(rel) = section_axiom.find_kf(&bytes[cursor..]) {
                let candidate = cursor + rel;
                if MercenaryFooter::from_bytes(&bytes[candidate..]).is_standard() {
                    standard_kf = Some(candidate);
                    break;
                }
                cursor = candidate.saturating_add(1);
            } else {
                break;
            }
        }
        let kf_pos = standard_kf.or_else(|| {
            section_axiom
                .find_kf(&bytes[kf_start..])
                .map(|rel| kf_start + rel)
        });

        let lf_start = kf_pos.map_or(bytes.len(), |p| {
            (p + section_axiom.kf_len()).min(bytes.len())
        });
        let lf_pos = section_axiom
            .find_lf(&bytes[lf_start..])
            .map(|rel| lf_start + rel);

        (woo_pos, ws_pos, w4_pos, jf_pos, kf_pos, lf_pos)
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
    let section_axiom = V105SectionMarkerAxiom;
    let start = map.gf_pos + section_axiom.gf_len();
    start..map.if_pos
}
