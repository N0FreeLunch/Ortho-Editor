pub mod quality;
pub(crate) mod type_hierarchy;
pub(crate) mod socket_policy;
pub(crate) mod affix_catalog;
pub(crate) mod runeword;
pub(crate) mod specification;
pub mod image;
pub mod entity;
pub mod builder;
pub mod serialization;
mod huffman;
mod bit_emitter;
pub mod axiom_meta;
pub mod scanner;
pub mod editor;
pub(crate) mod ethereal;
pub mod subdomains;
pub mod cache;
pub mod opaque_probe;
pub mod geometry;
pub mod fragment;
pub mod stream;

pub use quality::{ItemQuality, map_item_quality};
pub use crate::domain::header::entity::ItemHeader;
pub use entity::{
    ItemBody, Item, ItemModule, CharmBagData, CursedItemData,
    RecordedBit, ItemBitRange, BitSegment, LevelResult, ItemPlacement,
    OptionFidelityReport,
};
pub use builder::ItemBuilder;
// Removed redundant re-exports: ItemProperty, ItemStats moved to domain::stats
pub use bit_emitter::BitEmitter;
pub(crate) use bit_emitter::d2r_v3_write_checked;
pub use serialization::{HuffmanTree, verify_marker_lookahead, peek_item_header_at};
pub use scanner::scan_item_markers;
pub use axiom_meta::{Confidence, Intentionality, ForensicMetadata, ForensicAudit, ForensicResult};
pub use editor::{ItemEditor, ItemEditorExt};
pub use cache::{ConcurrentItemClassRegistry, ItemClassProjection, ItemClassRegistry};
pub use opaque_probe::{
    BoundaryCandidate, ExtensionSweepRecord, ExtensionSweepSummary, OpaqueProbeRequest,
    OpaqueProbeResult, ParserProbe, probe_opaque_item,
};
pub use geometry::{
    CoordinateConfidence, ExpectedExtendedStatsStart, ExpectedExtendedStatsStartProducer,
    GeometryBoundaryError, HeaderGeometryFamily, LiveHeaderFamilyClassifier,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum FailureFamily {
    Geometry,
    RWSet,
    Stat,
    Nudge,
    Unknown,
}

impl FailureFamily {
    pub fn as_tag(&self) -> String {
        format!("[{}]", match self {
            Self::Geometry => "Geometry",
            Self::RWSet => "RW/Set",
            Self::Stat => "Stat",
            Self::Nudge => "Nudge",
            Self::Unknown => "Unknown",
        })
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "geometry" => Some(Self::Geometry),
            "rwset" | "rw" | "set" => Some(Self::RWSet),
            "stat" => Some(Self::Stat),
            "nudge" => Some(Self::Nudge),
            "unknown" => Some(Self::Unknown),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum ParsedResult<T> {
    Success(T),
    Partial {
        item: T,
        diagnosis: FailureFamily,
        unknown_bits: Vec<(u64, u64)>,
    },
    Unknown {
        range: (u64, u64),
        raw: Vec<u8>,
        inferred_type: Option<String>,
        diagnosis: Option<FailureFamily>,
    },
    Error(String),
}
