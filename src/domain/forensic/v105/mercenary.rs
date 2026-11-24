use serde::{Serialize, Deserialize};
use std::ops::Range;

use crate::data::mercenary::{
    mercenary_class_name, mercenary_identity_label, mercenary_subtype_name,
};
use crate::data::generated::layout_policy::D2rV3MercenaryHeaderLayout as V3Header;
use crate::data::merc_subtypes::{MercSubtypeEntry, merc_subtype_by_wire_id};
use crate::domain::forensic::v105::axioms::V105SectionMarkerAxiom;
use crate::domain::header::axiom::read_header_u32;
use crate::domain::item::stream::ItemStreamDialect;

const HEADER_PRESENCE_RANGE: Range<usize> = 164..168;
const HEADER_HIRED_DEFAULT: [u8; 4] = [0x09, 0x19, 0x01, 0x04];
const HEADER_SUBTYPE_OFFSET: usize = 169;
const HEADER_EXPERIENCE_OFFSET: usize = 171;
const HEADER_EXPERIENCE_END: usize = HEADER_EXPERIENCE_OFFSET + size_of::<u32>();
const W4_NAME_PAYLOAD_OFFSET: usize = 3;
const W4_CLASS_PAYLOAD_OFFSET: usize = 4;

/// Mercenary identity, including the captured writeback layout when read as D2R v3.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MercenaryState {
    /// Generic Hireling ID.
    /// Legacy: Equal to subtype_id or w4_id.
    pub hireling_id: u8,

    /// Normalized class. Derived from the hireling record for D2R v3.
    pub class_id: u8,

    /// Low byte of the subtype ID. Use `wire_subtype_id` to include the V3 high byte.
    pub subtype_id: u8,
    
    /// Mercenary Experience (at Header Offset 171, 32-bit LE).
    pub experience: u32,
    
    /// Name index within the mercenary's Act.
    pub name_id: u16,

    /// Raw w4 bytes for forensic preservation.
    pub raw_w4: Vec<u8>,

    /// Mercenary equipped items (Slice 4).
    pub equipment: MercenaryEquipment,

    #[serde(skip)]
    pub d2r_v3_identity: Option<D2rV3MercenaryIdentity>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct D2rV3MercenaryIdentity {
    control_seed: [u8; 4],
    subtype_high: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MercenaryEquipment {
    pub items: Vec<MercenaryEquipmentItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MercenaryEquipmentItem {
    pub code: String,
    pub location: u8,
    pub mode: u8,
    pub x: u8,
    pub y: u8,
}

impl MercenaryEquipmentItem {
    pub fn slot_name(&self) -> String {
        match self.location {
            1 => match self.x {
                1 => "Head",
                3 => "Torso",
                4 => "Right Hand",
                5 => "Left Hand",
                _ => "Equipped (Other)",
            },
            _ => "Unknown",
        }.to_string()
    }
}

impl MercenaryState {
    /// Creates a new state from the fixed header and optional marked or unmarked w4 bytes.
    pub fn from_hybrid(header: &[u8], w4: Option<&[u8]>) -> Self {
        let experience = if header.len() >= HEADER_EXPERIENCE_END {
            read_header_u32(header, HEADER_EXPERIENCE_OFFSET)
        } else {
            0
        };
        let subtype_id = header.get(HEADER_SUBTYPE_OFFSET).copied().unwrap_or(0);

        let w4_payload = w4
            .map(|bytes| {
                bytes
                    .strip_prefix(V105SectionMarkerAxiom::MARKER_W4.as_slice())
                    .unwrap_or(bytes)
            })
            .unwrap_or_default();
        let class_id = w4_payload.get(W4_CLASS_PAYLOAD_OFFSET).copied().unwrap_or(0);
        let name_id = u16::from(w4_payload.get(W4_NAME_PAYLOAD_OFFSET).copied().unwrap_or(0));

        // Alpha v105 mercenary class 0 falls back to the fixed-header subtype.
        let hireling_id = if class_id == 0 { subtype_id } else { class_id };

        Self {
            hireling_id,
            class_id,
            subtype_id,
            experience,
            name_id,
            raw_w4: w4.unwrap_or_default().to_vec(),
            equipment: MercenaryEquipment::default(),
            d2r_v3_identity: None,
        }
    }

    pub fn from_save(header: &[u8], w4: Option<&[u8]>, dialect: ItemStreamDialect) -> Self {
        if dialect != ItemStreamDialect::D2rV3 {
            return Self::from_hybrid(header, w4);
        }

        let read_word = |range| {
            header
                .get(range)
                .and_then(|bytes: &[u8]| bytes.try_into().ok())
                .map(u16::from_le_bytes)
                .unwrap_or(0)
        };
        let subtype = read_word(V3Header::SUBTYPE);
        let [subtype_id, subtype_high] = subtype.to_le_bytes();
        let class_id = merc_subtype_by_wire_id(subtype).map_or(0, |entry| entry.class_id);
        let identity = D2rV3MercenaryIdentity {
            control_seed: header
                .get(V3Header::CONTROL_SEED)
                .and_then(|bytes| bytes.try_into().ok())
                .unwrap_or_default(),
            subtype_high,
        };
        Self {
            hireling_id: if class_id == 0 { subtype_id } else { class_id },
            class_id,
            subtype_id,
            experience: header
                .get(V3Header::EXPERIENCE)
                .and_then(|bytes| bytes.try_into().ok())
                .map(u32::from_le_bytes)
                .unwrap_or(0),
            name_id: read_word(V3Header::NAME),
            raw_w4: w4.unwrap_or_default().to_vec(),
            d2r_v3_identity: Some(identity),
            ..Self::default()
        }
    }

    pub fn wire_subtype_id(&self) -> u16 {
        let high = self.d2r_v3_identity.map_or(0, |identity| identity.subtype_high);
        u16::from_le_bytes([self.subtype_id, high])
    }

    pub fn d2r_v3_subtype(&self) -> Option<&'static MercSubtypeEntry> {
        self.d2r_v3_identity?;
        merc_subtype_by_wire_id(self.wire_subtype_id())
    }

    pub(crate) fn set_known_subtype_id(&mut self, id: u8) {
        self.subtype_id = id;
        if let Some(identity) = self.d2r_v3_identity.as_mut() {
            identity.subtype_high = 0;
        }
    }

    pub(crate) fn write_header_identity(&self, header: &mut [u8], hired: bool) {
        if let Some(identity) = self.d2r_v3_identity {
            if header.len() < V3Header::BLOCK.end {
                return;
            }
            if !hired {
                header[V3Header::BLOCK].fill(0);
                return;
            }
            if header[V3Header::CONTROL_SEED] == [0; 4] {
                let seed = if identity.control_seed == [0; 4] {
                    HEADER_HIRED_DEFAULT
                } else {
                    identity.control_seed
                };
                header[V3Header::CONTROL_SEED].copy_from_slice(&seed);
            }
            header[V3Header::NAME].copy_from_slice(&self.name_id.to_le_bytes());
            header[V3Header::SUBTYPE].copy_from_slice(&self.wire_subtype_id().to_le_bytes());
            header[V3Header::EXPERIENCE].copy_from_slice(&self.experience.to_le_bytes());
            return;
        }
        if header.len() < HEADER_EXPERIENCE_END {
            return;
        }
        if hired {
            if header[HEADER_PRESENCE_RANGE] == [0; 4] {
                header[HEADER_PRESENCE_RANGE].copy_from_slice(&HEADER_HIRED_DEFAULT);
            }
            header[HEADER_SUBTYPE_OFFSET] = self.subtype_id;
            header[HEADER_EXPERIENCE_OFFSET..HEADER_EXPERIENCE_END]
                .copy_from_slice(&self.experience.to_le_bytes());
        } else {
            header[HEADER_PRESENCE_RANGE.start..HEADER_EXPERIENCE_END].fill(0);
        }
    }

    pub(crate) fn write_marked_w4_identity(&self, w4: &mut [u8], hired: bool) {
        let marker = V105SectionMarkerAxiom::MARKER_W4;
        if self.d2r_v3_identity.is_some() || !w4.starts_with(&marker) {
            return;
        }
        let payload = &mut w4[marker.len()..];
        if payload.len() <= W4_CLASS_PAYLOAD_OFFSET {
            return;
        }
        let (name_id, class_id) = if hired {
            (self.name_id as u8, self.class_id)
        } else {
            (0, 0)
        };
        payload[W4_NAME_PAYLOAD_OFFSET] = name_id;
        payload[W4_CLASS_PAYLOAD_OFFSET] = class_id;
    }

    /// Returns the localized class name from the mercenary bridge.
    pub fn class_name(&self) -> String {
        if self.d2r_v3_identity.is_some() {
            return match self.d2r_v3_subtype().map(|entry| entry.act_index) {
                Some(1) => "Rogue (Act 1)",
                Some(2) => "Desert Warrior (Act 2)",
                Some(3) => "Iron Wolf",
                Some(5) => "Barbarian",
                _ => "Unknown Mercenary",
            }
            .to_string();
        }
        mercenary_class_name(self.class_id, self.hireling_id).to_string()
    }

    /// Returns the subtype name (e.g. element for Act 3 Iron Wolves).
    pub fn subtype_name(&self) -> String {
        if self.d2r_v3_identity.is_some() {
            return self.d2r_v3_subtype().map_or_else(
                || format!("Unknown subtype ({})", self.wire_subtype_id()),
                |entry| entry.label_en.to_string(),
            );
        }
        mercenary_subtype_name(self.class_id, self.subtype_id)
    }

    /// Records forensic evidence about the mercenary state to the audit.
    pub fn record_forensics(&self, audit: &mut crate::domain::item::axiom_meta::ForensicAudit) {
        use crate::domain::item::axiom_meta::{ForensicMetadata, Confidence, Intentionality};
        
        let name = self.class_name();
        let expected_lvl = self.expected_level();
        audit.record(ForensicMetadata::new(
            Confidence::VerifiedTruth,
            Intentionality::Structural,
            format!(
                "Alpha v105 Mercenary identified as {} ({})",
                name,
                mercenary_identity_label(self.class_id, self.hireling_id, expected_lvl)
            ),
        ));

        if !self.equipment.items.is_empty() {
            audit.record(ForensicMetadata::new(
                Confidence::VerifiedTruth,
                Intentionality::Structural,
                format!("Mercenary Equipment: {} items detected", self.equipment.items.len()),
            ));
            for it in &self.equipment.items {
                audit.record(ForensicMetadata::new(
                    Confidence::VerifiedTruth,
                    Intentionality::Structural,
                    format!("  - {} equipped in {}", it.code.trim(), it.slot_name()),
                ));
            }
        }
    }

    /// Verified Alpha v105 Amazon/Mercenary XP thresholds (Axiom 0484).
    pub const XP_TABLE: [u32; 99] = [
        500, 1500, 3750, 7875, 14175, 22680, 32886, 44396, 57715, 72144, 90180, 112725, 140906,
        176132, 220165, 275207, 344008, 430010, 537513, 671891, 839864, 1049830, 1312287,
        1640359, 2050449, 2563061, 3203826, 3902260, 4663553, 5493363, 6397855, 7383752,
        8458379, 9629723, 10906488, 12298162, 13815086, 15468534, 17270791, 19235252, 21376515,
        23710491, 26254525, 29027522, 32050088, 35344686, 38935798, 42850109, 47116709,
        51767302, 56836449, 62361819, 68384473, 74949165, 82104680, 89904191, 98405658,
        107672256, 117772849, 128782495, 140783010, 153863570, 168121381, 183662396, 200602101,
        219066380, 239192444, 261129853, 285041630, 311105466, 339515048, 370481492, 404234916,
        441026148, 481128591, 524840254, 572485967, 624419793, 681027665, 742730244, 809986056,
        883294891, 963201521, 1050299747, 1145236814, 1248718217, 1361512946, 1484459201,
        1618470619, 1764543065, 1923762030, 2097310703, 2286478756, 2492671933, 2717422497,
        2962400612, 3229426756, 3520485254, 3837739017,
    ];

    /// Returns the minimum experience required for the given mercenary level (`1..=99`).
    pub fn min_experience_for_level(level: u8) -> u32 {
        if level <= 1 {
            0
        } else {
            let idx = (level as usize).saturating_sub(2).min(Self::XP_TABLE.len() - 1);
            Self::XP_TABLE[idx]
        }
    }

    /// Calculates the expected level based on experience using the verified Amazon XP table.
    /// Alpha v105 Truth: Mercenaries use the Amazon XP table (Axiom 0484).
    pub fn expected_level(&self) -> u8 {
        let mut level = 1;
        for &threshold in &Self::XP_TABLE {
            if self.experience >= threshold {
                level += 1;
            } else {
                break;
            }
        }
        level.min(99)
    }

    /// Legacy decoder (w4-only). Prefer `from_hybrid`.
    pub fn from_w4(bytes: &[u8]) -> Self {
        let header = [0u8; 175]; // Dummy header for legacy compat if needed, but better use hybrid.
        Self::from_hybrid(&header, Some(bytes))
    }

    /// Returns true if the mercenary exists/is active based on forensic signals.
    pub fn exists(&self) -> bool {
        self.experience > 0
            || self.wire_subtype_id() > 0
            || self.class_id > 0
            || self.d2r_v3_identity.is_some_and(|identity| identity.control_seed != [0; 4])
    }
}

#[cfg(test)]
mod tests {
    use super::{ItemStreamDialect, MercenaryState, V3Header};

    #[test]
    fn alpha_name_still_uses_w4_and_never_writes_the_v3_name_word() {
        let mut header = [0; 175];
        header[163..169].copy_from_slice(&[10, 20, 30, 40, 12, 0]);
        header[169] = 16;
        let mut w4 = [b'w', b'4', 0, 0, 0, 4, 1];
        let mut merc = MercenaryState::from_save(&header, Some(&w4), ItemStreamDialect::Alpha);
        assert_eq!(merc.name_id, 4);
        assert_eq!(merc.class_id, 1);
        assert!(merc.d2r_v3_identity.is_none());
        merc.name_id = 7;
        merc.write_header_identity(&mut header, true);
        merc.write_marked_w4_identity(&mut w4, true);
        assert_eq!(header[167..169], [12, 0]);
        assert_eq!(w4, [b'w', b'4', 0, 0, 0, 7, 1]);
    }

    #[test]
    fn v3_seed_and_unmapped_subtype_keep_their_complete_wire_width() {
        let mut header = [0; 175];
        header[V3Header::CONTROL_SEED.start] = 1;
        let rogue = MercenaryState::from_save(&header, None, ItemStreamDialect::D2rV3);
        assert!(rogue.exists());
        assert_eq!(rogue.wire_subtype_id(), 0);

        header[V3Header::SUBTYPE].copy_from_slice(&0x0110_u16.to_le_bytes());
        let mut w4 = [b'w', b'4', 0, 0, 0, 0xA5, 9];
        let mut merc = MercenaryState::from_save(&header, Some(&w4), ItemStreamDialect::D2rV3);
        assert_eq!(merc.wire_subtype_id(), 0x0110);
        assert!(merc.d2r_v3_subtype().is_none());
        merc.name_id = 26;
        merc.write_header_identity(&mut header, true);
        merc.write_marked_w4_identity(&mut w4, true);
        assert_eq!(header[V3Header::CONTROL_SEED], [1, 0, 0, 0]);
        assert_eq!(header[V3Header::NAME], [26, 0]);
        assert_eq!(header[V3Header::SUBTYPE], [16, 1]);
        assert_eq!(w4, [b'w', b'4', 0, 0, 0, 0xA5, 9]);

        merc.set_known_subtype_id(16);
        merc.write_header_identity(&mut header, true);
        assert_eq!(header[V3Header::SUBTYPE], [16, 0]);
    }

    #[test]
    fn mercenary_class_name_matches_alpha_v105_mapping() {
        let rogue = MercenaryState {
            class_id: 0,
            hireling_id: 1,
            ..Default::default()
        };
        assert_eq!(rogue.class_name(), "Rogue (Act 1)");

        let desert = MercenaryState {
            class_id: 0,
            hireling_id: 8,
            ..Default::default()
        };
        assert_eq!(desert.class_name(), "Desert Warrior (Act 2)");

        let iron_wolf = MercenaryState {
            class_id: 1,
            hireling_id: 1,
            subtype_id: 16,
            ..Default::default()
        };
        assert_eq!(iron_wolf.class_name(), "Iron Wolf");
        assert_eq!(iron_wolf.subtype_name(), "Cold");

        let barbarian = MercenaryState {
            class_id: 9,
            hireling_id: 9,
            ..Default::default()
        };
        assert_eq!(barbarian.class_name(), "Barbarian");
        assert_eq!(barbarian.subtype_name(), "N/A");
    }
}

/// Alpha v105 Mercenary Footer (kf/lf envelope).
///
/// This 9-byte sequence is a static structural anchor found at the end of JM #2.
/// Value: [b'k', b'f', 0x00, 0x01, 0x00, b'l', b'f', 0x00, 0x00]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MercenaryFooter {
    pub raw: [u8; 9],
}

impl MercenaryFooter {
    pub const STATIC_PAYLOAD: [u8; 9] = [b'k', b'f', 0x00, 0x01, 0x00, b'l', b'f', 0x00, 0x00];

    pub fn from_bytes(bytes: &[u8]) -> Self {
        let mut raw = [0u8; 9];
        let len = bytes.len().min(9);
        raw[..len].copy_from_slice(&bytes[..len]);
        Self { raw }
    }

    pub fn is_standard(&self) -> bool {
        self.raw == Self::STATIC_PAYLOAD
    }
}
