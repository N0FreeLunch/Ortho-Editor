//! Public transfer DTOs, trait boundary, and Item projection/reconstruction gateway.
//! Encoding tables, bit layouts, and compression algorithms live in `d2r-data`
//! behind the optional `private-transfer` feature gate.

#[cfg(feature = "private-transfer")]
use crate::data::generated::transfer::{
    EncodeTelemetry, PrivateTransferCodec, RawGameVersion, RawPlacement, RawStat, RawTransferItem,
};
use crate::data::generated::layout_policy::LegacyFixedHeaderLayout;
use crate::data::stat_costs::STAT_COSTS;
use crate::domain::item::entity::D2rV3AuxiliaryData;
use crate::domain::item::{Item, ItemBitRange, ItemQuality};
use crate::domain::stats::ItemProperty;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TransferGameVersion {
    Unspecified,
    D2LoD114d,
    D2R20to23,
    D2R24,
    D2R25to27,
    D2RV3RotW,
    D2RAlphaV105,
    Custom { raw_version: u32, is_alpha: bool },
}

impl TransferGameVersion {
    pub fn from_save_header(raw_version: u32, is_alpha: bool) -> Self {
        match (raw_version, is_alpha) {
            (96, false) => Self::D2LoD114d,
            (97, false) => Self::D2R20to23,
            (98, false) => Self::D2R24,
            (99, false) => Self::D2R25to27,
            (105, false) => Self::D2RV3RotW,
            (105, true) => Self::D2RAlphaV105,
            _ => Self::Custom {
                raw_version,
                is_alpha,
            },
        }
    }

    pub fn is_alpha(self) -> bool {
        matches!(self, Self::D2RAlphaV105 | Self::Custom { is_alpha: true, .. })
    }
}

#[cfg(feature = "private-transfer")]
impl From<TransferGameVersion> for RawGameVersion {
    fn from(v: TransferGameVersion) -> Self {
        match v {
            TransferGameVersion::Unspecified => Self::Unspecified,
            TransferGameVersion::D2LoD114d => Self::D2LoD114d,
            TransferGameVersion::D2R20to23 => Self::D2R20to23,
            TransferGameVersion::D2R24 => Self::D2R24,
            TransferGameVersion::D2R25to27 => Self::D2R25to27,
            TransferGameVersion::D2RV3RotW => Self::D2RV3RotW,
            TransferGameVersion::D2RAlphaV105 => Self::D2RAlphaV105,
            TransferGameVersion::Custom {
                raw_version,
                is_alpha,
            } => Self::Custom {
                raw_version,
                is_alpha,
            },
        }
    }
}

#[cfg(feature = "private-transfer")]
impl From<RawGameVersion> for TransferGameVersion {
    fn from(v: RawGameVersion) -> Self {
        match v {
            RawGameVersion::Unspecified => Self::Unspecified,
            RawGameVersion::D2LoD114d => Self::D2LoD114d,
            RawGameVersion::D2R20to23 => Self::D2R20to23,
            RawGameVersion::D2R24 => Self::D2R24,
            RawGameVersion::D2R25to27 => Self::D2R25to27,
            RawGameVersion::D2RV3RotW => Self::D2RV3RotW,
            RawGameVersion::D2RAlphaV105 => Self::D2RAlphaV105,
            RawGameVersion::Custom {
                raw_version,
                is_alpha,
            } => Self::Custom {
                raw_version,
                is_alpha,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TransferPlacement {
    pub mode: u8,
    pub location: u8,
    pub x: u8,
    pub y: u8,
    pub page: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TransferStat {
    Decoded {
        stat_id: u32,
        param: u32,
        value: i32,
    },
    Opaque {
        stat_id: u32,
        raw_bits: Vec<bool>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TransferItem {
    pub code: String,
    pub placement: Option<TransferPlacement>,
    pub is_compact: bool,
    pub is_identified: bool,
    pub is_ethereal: bool,
    pub is_socketed: bool,
    pub is_runeword: bool,
    pub is_personalized: bool,
    pub quality: u8,
    pub level: Option<u8>,
    pub low_high_graphic_bits: Option<u8>,
    pub magic_prefix: Option<u16>,
    pub magic_suffix: Option<u16>,
    pub rare_names: [Option<u8>; 2],
    pub rare_affixes: [Option<u16>; 6],
    pub unique_id: Option<u16>,
    pub set_list_count: u8,
    pub runeword_id: Option<u16>,
    pub runeword_level: Option<u8>,
    pub multi_graphics_bits: Option<u8>,
    pub class_specific_bits: Option<u16>,
    pub defense: Option<u32>,
    pub max_durability: Option<u32>,
    pub current_durability: Option<u32>,
    pub quantity: Option<u32>,
    pub sockets: Option<u8>,
    pub personalized_name: Option<String>,
    pub properties: Vec<TransferStat>,
    pub set_attributes: Vec<Vec<TransferStat>>,
    pub runeword_attributes: Vec<TransferStat>,
    pub socketed_items: Vec<TransferItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TransferError {
    #[error("invalid transfer payload: {0}")]
    InvalidPayload(String),
    #[error("transfer codec unsupported: {0}")]
    Unsupported(String),
}

/// Safe payload character threshold for direct custom-scheme URI transport.
pub const DIRECT_URI_SAFE_CHAR_LIMIT: usize = 1800;
pub const ORTHO_IMPORT_URI_PREFIX: &str = "ortho://import?p=";
pub const ORTHO_CLIPBOARD_URI_PREFIX: &str = "ortho://import?key=";

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TransferTransport {
    DirectUri {
        uri: String,
        payload_chars: usize,
    },
    ClipboardSidechannel {
        trigger_uri: String,
        session_key: String,
        clipboard_payload: String,
        payload_chars: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedTransferUri {
    DirectPayload(String),
    ClipboardTrigger { session_key: String },
}

/// Routes an encoded transfer payload between direct URI and clipboard sidechannel.
pub fn route_transfer_payload(payload: &str, session_key: Option<&str>) -> TransferTransport {
    let payload_chars = payload.len();
    if payload_chars <= DIRECT_URI_SAFE_CHAR_LIMIT {
        TransferTransport::DirectUri {
            uri: format!("{ORTHO_IMPORT_URI_PREFIX}{payload}"),
            payload_chars,
        }
    } else {
        let key = session_key.unwrap_or("pending");
        TransferTransport::ClipboardSidechannel {
            trigger_uri: format!("{ORTHO_CLIPBOARD_URI_PREFIX}{key}"),
            session_key: key.to_string(),
            clipboard_payload: payload.to_string(),
            payload_chars,
        }
    }
}

/// Parses an incoming `ortho://import` deep-link URI into direct or sidechannel mode.
pub fn parse_transfer_uri(uri: &str) -> Result<ParsedTransferUri, TransferError> {
    if let Some(rest) = uri.strip_prefix(ORTHO_IMPORT_URI_PREFIX) {
        if rest.is_empty() || rest.contains(char::is_whitespace) || rest.contains('&') {
            return Err(TransferError::InvalidPayload(
                "invalid direct transfer payload parameter".to_string(),
            ));
        }
        return Ok(ParsedTransferUri::DirectPayload(rest.to_string()));
    }
    if let Some(rest) = uri.strip_prefix(ORTHO_CLIPBOARD_URI_PREFIX) {
        if rest.is_empty() || rest.contains(char::is_whitespace) || rest.contains('&') {
            return Err(TransferError::InvalidPayload(
                "invalid clipboard session key parameter".to_string(),
            ));
        }
        return Ok(ParsedTransferUri::ClipboardTrigger {
            session_key: rest.to_string(),
        });
    }
    Err(TransferError::InvalidPayload(
        "unsupported ortho import URI".to_string(),
    ))
}

/// Clipboard sidechannel protocol identifier and envelope version.
pub const D2RCP_PROTOCOL: &str = "d2rcp";
pub const D2RCP_VERSION: u8 = 1;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TransferPreflightSummary {
    pub game_version: TransferGameVersion,
    pub item_count: usize,
    pub compact_count: usize,
    pub extended_count: usize,
    pub opaque_stat_count: usize,
    pub has_placement: bool,
    pub sample_codes: Vec<String>,
}

fn count_transfer_item_opaque_stats(item: &TransferItem) -> usize {
    let self_opaque = item
        .properties
        .iter()
        .chain(item.set_attributes.iter().flat_map(|g| g.iter()))
        .chain(item.runeword_attributes.iter())
        .filter(|st| matches!(st, TransferStat::Opaque { .. }))
        .count();
    let child_opaque: usize = item
        .socketed_items
        .iter()
        .map(count_transfer_item_opaque_stats)
        .sum();
    self_opaque + child_opaque
}

/// Builds a non-destructive pre-flight preview summary for UI/CLI confirmation before import.
pub fn build_preflight_summary(
    game_version: TransferGameVersion,
    items: &[TransferItem],
) -> TransferPreflightSummary {
    let compact_count = items.iter().filter(|it| it.is_compact).count();
    let item_count = items.len();
    let extended_count = item_count - compact_count;
    let opaque_stat_count = items.iter().map(count_transfer_item_opaque_stats).sum();
    let has_placement = items.iter().any(|it| it.placement.is_some());
    let sample_codes = items.iter().take(5).map(|it| it.code.clone()).collect();
    TransferPreflightSummary {
        game_version,
        item_count,
        compact_count,
        extended_count,
        opaque_stat_count,
        has_placement,
        sample_codes,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ClipboardEnvelope {
    pub protocol: String,
    pub version: u8,
    pub session_key: String,
    pub payload: String,
}

impl ClipboardEnvelope {
    pub fn new(session_key: impl Into<String>, payload: impl Into<String>) -> Self {
        Self {
            protocol: D2RCP_PROTOCOL.to_string(),
            version: D2RCP_VERSION,
            session_key: session_key.into(),
            payload: payload.into(),
        }
    }

    pub fn to_json_string(&self) -> Result<String, TransferError> {
        serde_json::to_string(self).map_err(|e| TransferError::InvalidPayload(e.to_string()))
    }

    pub fn from_json_str(raw: &str) -> Result<Self, TransferError> {
        serde_json::from_str(raw)
            .map_err(|e| TransferError::InvalidPayload(format!("invalid clipboard envelope json: {e}")))
    }
}

/// Verifies a `d2rcp` clipboard envelope against an incoming deep-link trigger URI.
pub fn verify_clipboard_handshake<'a>(
    trigger_uri: &str,
    envelope: &'a ClipboardEnvelope,
) -> Result<&'a str, TransferError> {
    if envelope.protocol != D2RCP_PROTOCOL || envelope.version != D2RCP_VERSION {
        return Err(TransferError::InvalidPayload(
            "unsupported clipboard envelope protocol or version".to_string(),
        ));
    }
    if envelope.payload.is_empty() {
        return Err(TransferError::InvalidPayload(
            "empty clipboard envelope payload".to_string(),
        ));
    }
    match parse_transfer_uri(trigger_uri)? {
        ParsedTransferUri::ClipboardTrigger { session_key } => {
            if session_key != envelope.session_key {
                return Err(TransferError::InvalidPayload(
                    "clipboard session key mismatch".to_string(),
                ));
            }
            Ok(&envelope.payload)
        }
        ParsedTransferUri::DirectPayload(_) => Err(TransferError::InvalidPayload(
            "expected clipboard trigger URI".to_string(),
        )),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TransferImportPreview {
    pub summary: TransferPreflightSummary,
    pub items: Vec<TransferItem>,
    pub used_clipboard: bool,
}

/// High-level public export facade: encodes 1 or more items and routes to DirectUri or ClipboardSidechannel.
pub fn export_items_to_transport<C: ItemTransferCodec>(
    codec: &C,
    items: &[TransferItem],
    game_version: TransferGameVersion,
    has_placement: bool,
    session_key: Option<&str>,
) -> Result<TransferTransport, TransferError> {
    if items.is_empty() {
        return Err(TransferError::InvalidPayload(
            "cannot export empty item slice".to_string(),
        ));
    }
    let payload = if items.len() == 1 && has_placement == items[0].placement.is_some() {
        codec.encode_single(&items[0], game_version)?
    } else {
        codec.encode_pack(items, game_version, has_placement)?
    };
    Ok(route_transfer_payload(&payload, session_key))
}

/// High-level public import preview facade: validates URI/clipboard handshake, decodes items, and builds summary.
pub fn preview_incoming_transfer<C: ItemTransferCodec>(
    codec: &C,
    incoming_uri: &str,
    clipboard: Option<&ClipboardEnvelope>,
) -> Result<TransferImportPreview, TransferError> {
    let (payload, used_clipboard) = match parse_transfer_uri(incoming_uri)? {
        ParsedTransferUri::DirectPayload(p) => (p, false),
        ParsedTransferUri::ClipboardTrigger { .. } => {
            let env = clipboard.ok_or_else(|| {
                TransferError::InvalidPayload(
                    "clipboard envelope required for clipboard trigger URI".to_string(),
                )
            })?;
            let verified = verify_clipboard_handshake(incoming_uri, env)?;
            (verified.to_string(), true)
        }
    };

    let (game_version, items) = match codec.decode_pack(&payload) {
        Ok((gv, list)) => (gv, list),
        Err(err @ TransferError::Unsupported(_)) => return Err(err),
        Err(TransferError::InvalidPayload(_)) => {
            let (gv, single) = codec.decode_single(&payload)?;
            (gv, vec![single])
        }
    };
    let summary = build_preflight_summary(game_version, &items);
    Ok(TransferImportPreview {
        summary,
        items,
        used_clipboard,
    })
}

/// JSON wire-contract variant of `preview_incoming_transfer` for UI/CLI clipboard payloads.
pub fn preview_incoming_transfer_json<C: ItemTransferCodec>(
    codec: &C,
    incoming_uri: &str,
    clipboard_json: Option<&str>,
) -> Result<TransferImportPreview, TransferError> {
    let env = match clipboard_json {
        Some(raw) => Some(ClipboardEnvelope::from_json_str(raw)?),
        None => None,
    };
    preview_incoming_transfer(codec, incoming_uri, env.as_ref())
}

/// Compatibility classification between an incoming transfer's recorded game version and target save version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TransferVersionCompatibility {
    ExactMatch,
    CompatibleSameEra,
    CrossAlphaBoundary {
        source: TransferGameVersion,
        target: TransferGameVersion,
    },
    UnspecifiedSource,
}

/// Evaluates whether an incoming transfer can be applied cleanly onto `target` or crosses the Alpha v105 boundary.
pub fn check_version_compatibility(
    source: TransferGameVersion,
    target: TransferGameVersion,
) -> TransferVersionCompatibility {
    if source == TransferGameVersion::Unspecified {
        TransferVersionCompatibility::UnspecifiedSource
    } else if source == target {
        TransferVersionCompatibility::ExactMatch
    } else if source.is_alpha() != target.is_alpha() {
        TransferVersionCompatibility::CrossAlphaBoundary { source, target }
    } else {
        TransferVersionCompatibility::CompatibleSameEra
    }
}

/// Single-call export result combining URI/clipboard JSON wire payloads with preflight summary.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TransferExportBundle {
    pub uri: String,
    pub clipboard_json: Option<String>,
    pub summary: TransferPreflightSummary,
    pub payload_chars: usize,
    pub used_clipboard: bool,
}

/// High-level bundle export facade ready for UI/CLI JSON and deep-link handoff.
pub fn export_items_to_bundle<C: ItemTransferCodec>(
    codec: &C,
    items: &[TransferItem],
    game_version: TransferGameVersion,
    has_placement: bool,
    session_key: Option<&str>,
) -> Result<TransferExportBundle, TransferError> {
    let transport = export_items_to_transport(codec, items, game_version, has_placement, session_key)?;
    let summary = build_preflight_summary(game_version, items);
    match transport {
        TransferTransport::DirectUri { uri, payload_chars } => Ok(TransferExportBundle {
            uri,
            clipboard_json: None,
            summary,
            payload_chars,
            used_clipboard: false,
        }),
        TransferTransport::ClipboardSidechannel {
            trigger_uri,
            session_key,
            clipboard_payload,
            payload_chars,
        } => {
            let clipboard_json =
                ClipboardEnvelope::new(session_key, clipboard_payload).to_json_string()?;
            Ok(TransferExportBundle {
                uri: trigger_uri,
                clipboard_json: Some(clipboard_json),
                summary,
                payload_chars,
                used_clipboard: true,
            })
        }
    }
}

/// Host-ready import plan pairing decoded preview with version compatibility and confirmation policy.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TransferImportPlan {
    pub preview: TransferImportPreview,
    pub compatibility: TransferVersionCompatibility,
    pub requires_confirmation: bool,
}

/// Decodes an incoming URI/clipboard payload and evaluates version compatibility and host confirmation policy.
pub fn plan_incoming_transfer_json<C: ItemTransferCodec>(
    codec: &C,
    incoming_uri: &str,
    clipboard_json: Option<&str>,
    target_version: TransferGameVersion,
) -> Result<TransferImportPlan, TransferError> {
    let preview = preview_incoming_transfer_json(codec, incoming_uri, clipboard_json)?;
    let compatibility = check_version_compatibility(preview.summary.game_version, target_version);
    let requires_confirmation = preview.used_clipboard
        || preview.summary.opaque_stat_count > 0
        || preview.summary.item_count > 1
        || matches!(
            compatibility,
            TransferVersionCompatibility::CrossAlphaBoundary { .. }
                | TransferVersionCompatibility::UnspecifiedSource
        );
    Ok(TransferImportPlan {
        preview,
        compatibility,
        requires_confirmation,
    })
}

/// Batch-reconstructs decoded preview items into core `Item` values using header version context or an explicit override.
pub fn reconstruct_core_items(
    preview: &TransferImportPreview,
    alpha_override: Option<bool>,
) -> Vec<Item> {
    let alpha_mode = alpha_override.unwrap_or_else(|| preview.summary.game_version.is_alpha());
    preview
        .items
        .iter()
        .map(|it| reconstruct_core_item(it, alpha_mode))
        .collect()
}

pub trait ItemTransferCodec {
    fn encode_single(
        &self,
        item: &TransferItem,
        game_version: TransferGameVersion,
    ) -> Result<String, TransferError>;

    fn decode_single(
        &self,
        encoded: &str,
    ) -> Result<(TransferGameVersion, TransferItem), TransferError>;

    fn encode_pack(
        &self,
        items: &[TransferItem],
        game_version: TransferGameVersion,
        has_placement: bool,
    ) -> Result<String, TransferError>;

    fn decode_pack(
        &self,
        encoded: &str,
    ) -> Result<(TransferGameVersion, Vec<TransferItem>), TransferError>;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct DefaultTransferCodec;

pub fn default_transfer_codec() -> DefaultTransferCodec {
    DefaultTransferCodec
}

#[cfg(feature = "private-transfer")]
impl ItemTransferCodec for DefaultTransferCodec {
    fn encode_single(
        &self,
        item: &TransferItem,
        game_version: TransferGameVersion,
    ) -> Result<String, TransferError> {
        let mut telemetry = EncodeTelemetry::default();
        let raw_item = RawTransferItem::from(item);
        Ok(PrivateTransferCodec::encode_single(
            &raw_item,
            game_version.into(),
            &mut telemetry,
        ))
    }

    fn decode_single(
        &self,
        encoded: &str,
    ) -> Result<(TransferGameVersion, TransferItem), TransferError> {
        let (gv, raw) =
            PrivateTransferCodec::decode_single(encoded).map_err(TransferError::InvalidPayload)?;
        Ok((gv.into(), TransferItem::from(&raw)))
    }

    fn encode_pack(
        &self,
        items: &[TransferItem],
        game_version: TransferGameVersion,
        has_placement: bool,
    ) -> Result<String, TransferError> {
        let mut telemetry = EncodeTelemetry::default();
        let raw_items: Vec<RawTransferItem> = items.iter().map(RawTransferItem::from).collect();
        Ok(PrivateTransferCodec::encode_pack(
            &raw_items,
            game_version.into(),
            has_placement,
            &mut telemetry,
        ))
    }

    fn decode_pack(
        &self,
        encoded: &str,
    ) -> Result<(TransferGameVersion, Vec<TransferItem>), TransferError> {
        let (gv, raw_items) =
            PrivateTransferCodec::decode_pack(encoded).map_err(TransferError::InvalidPayload)?;
        Ok((gv.into(), raw_items.iter().map(TransferItem::from).collect()))
    }
}

#[cfg(not(feature = "private-transfer"))]
impl ItemTransferCodec for DefaultTransferCodec {
    fn encode_single(
        &self,
        _item: &TransferItem,
        _game_version: TransferGameVersion,
    ) -> Result<String, TransferError> {
        Err(TransferError::Unsupported(
            "private transfer codec is not enabled in this build".to_string(),
        ))
    }

    fn decode_single(
        &self,
        _encoded: &str,
    ) -> Result<(TransferGameVersion, TransferItem), TransferError> {
        Err(TransferError::Unsupported(
            "private transfer codec is not enabled in this build".to_string(),
        ))
    }

    fn encode_pack(
        &self,
        _items: &[TransferItem],
        _game_version: TransferGameVersion,
        _has_placement: bool,
    ) -> Result<String, TransferError> {
        Err(TransferError::Unsupported(
            "private transfer codec is not enabled in this build".to_string(),
        ))
    }

    fn decode_pack(
        &self,
        _encoded: &str,
    ) -> Result<(TransferGameVersion, Vec<TransferItem>), TransferError> {
        Err(TransferError::Unsupported(
            "private transfer codec is not enabled in this build".to_string(),
        ))
    }
}

#[cfg(feature = "private-transfer")]
impl From<&TransferPlacement> for RawPlacement {
    fn from(p: &TransferPlacement) -> Self {
        Self {
            mode: p.mode,
            location: p.location,
            x: p.x,
            y: p.y,
            page: p.page,
        }
    }
}

#[cfg(feature = "private-transfer")]
impl From<&RawPlacement> for TransferPlacement {
    fn from(p: &RawPlacement) -> Self {
        Self {
            mode: p.mode,
            location: p.location,
            x: p.x,
            y: p.y,
            page: p.page,
        }
    }
}

#[cfg(feature = "private-transfer")]
impl From<&TransferStat> for RawStat {
    fn from(s: &TransferStat) -> Self {
        match s {
            TransferStat::Decoded {
                stat_id,
                param,
                value,
            } => Self::Decoded {
                stat_id: *stat_id,
                param: *param,
                value: *value,
            },
            TransferStat::Opaque { stat_id, raw_bits } => Self::Opaque {
                stat_id: *stat_id,
                raw_bits: raw_bits.clone(),
            },
        }
    }
}

#[cfg(feature = "private-transfer")]
impl From<&RawStat> for TransferStat {
    fn from(s: &RawStat) -> Self {
        match s {
            RawStat::Decoded {
                stat_id,
                param,
                value,
            } => Self::Decoded {
                stat_id: *stat_id,
                param: *param,
                value: *value,
            },
            RawStat::Opaque { stat_id, raw_bits } => Self::Opaque {
                stat_id: *stat_id,
                raw_bits: raw_bits.clone(),
            },
        }
    }
}

#[cfg(feature = "private-transfer")]
impl From<&TransferItem> for RawTransferItem {
    fn from(item: &TransferItem) -> Self {
        Self {
            code: item.code.clone(),
            placement: item.placement.as_ref().map(RawPlacement::from),
            is_compact: item.is_compact,
            is_identified: item.is_identified,
            is_ethereal: item.is_ethereal,
            is_socketed: item.is_socketed,
            is_runeword: item.is_runeword,
            is_personalized: item.is_personalized,
            quality: item.quality,
            level: item.level,
            low_high_graphic_bits: item.low_high_graphic_bits,
            magic_prefix: item.magic_prefix,
            magic_suffix: item.magic_suffix,
            rare_names: item.rare_names,
            rare_affixes: item.rare_affixes,
            unique_id: item.unique_id,
            set_list_count: item.set_list_count,
            runeword_id: item.runeword_id,
            runeword_level: item.runeword_level,
            multi_graphics_bits: item.multi_graphics_bits,
            class_specific_bits: item.class_specific_bits,
            defense: item.defense,
            max_durability: item.max_durability,
            current_durability: item.current_durability,
            quantity: item.quantity,
            sockets: item.sockets,
            personalized_name: item.personalized_name.clone(),
            properties: item.properties.iter().map(RawStat::from).collect(),
            set_attributes: item
                .set_attributes
                .iter()
                .map(|g| g.iter().map(RawStat::from).collect())
                .collect(),
            runeword_attributes: item.runeword_attributes.iter().map(RawStat::from).collect(),
            socketed_items: item.socketed_items.iter().map(RawTransferItem::from).collect(),
        }
    }
}

#[cfg(feature = "private-transfer")]
impl From<&RawTransferItem> for TransferItem {
    fn from(item: &RawTransferItem) -> Self {
        Self {
            code: item.code.clone(),
            placement: item.placement.as_ref().map(TransferPlacement::from),
            is_compact: item.is_compact,
            is_identified: item.is_identified,
            is_ethereal: item.is_ethereal,
            is_socketed: item.is_socketed,
            is_runeword: item.is_runeword,
            is_personalized: item.is_personalized,
            quality: item.quality,
            level: item.level,
            low_high_graphic_bits: item.low_high_graphic_bits,
            magic_prefix: item.magic_prefix,
            magic_suffix: item.magic_suffix,
            rare_names: item.rare_names,
            rare_affixes: item.rare_affixes,
            unique_id: item.unique_id,
            set_list_count: item.set_list_count,
            runeword_id: item.runeword_id,
            runeword_level: item.runeword_level,
            multi_graphics_bits: item.multi_graphics_bits,
            class_specific_bits: item.class_specific_bits,
            defense: item.defense,
            max_durability: item.max_durability,
            current_durability: item.current_durability,
            quantity: item.quantity,
            sockets: item.sockets,
            personalized_name: item.personalized_name.clone(),
            properties: item.properties.iter().map(TransferStat::from).collect(),
            set_attributes: item
                .set_attributes
                .iter()
                .map(|g| g.iter().map(TransferStat::from).collect())
                .collect(),
            runeword_attributes: item
                .runeword_attributes
                .iter()
                .map(TransferStat::from)
                .collect(),
            socketed_items: item.socketed_items.iter().map(TransferItem::from).collect(),
        }
    }
}

fn quality_to_u8(q: Option<ItemQuality>) -> u8 {
    match q {
        None => 0,
        Some(ItemQuality::Low) => 1,
        Some(ItemQuality::Normal) => 2,
        Some(ItemQuality::High) => 3,
        Some(ItemQuality::Magic) => 4,
        Some(ItemQuality::Set) => 5,
        Some(ItemQuality::Rare) => 6,
        Some(ItemQuality::Unique) => 7,
        Some(ItemQuality::Crafted) => 8,
    }
}

fn u8_to_quality(v: u8) -> Option<ItemQuality> {
    match v {
        1 => Some(ItemQuality::Low),
        2 => Some(ItemQuality::Normal),
        3 => Some(ItemQuality::High),
        4 => Some(ItemQuality::Magic),
        5 => Some(ItemQuality::Set),
        6 => Some(ItemQuality::Rare),
        7 => Some(ItemQuality::Unique),
        8 => Some(ItemQuality::Crafted),
        _ => None,
    }
}

fn project_stats(props: &[ItemProperty]) -> Vec<TransferStat> {
    props
        .iter()
        .map(|p| {
            if p.is_opaque {
                TransferStat::Opaque {
                    stat_id: p.stat_id,
                    raw_bits: p.opaque_bits.clone().unwrap_or_default(),
                }
            } else {
                TransferStat::Decoded {
                    stat_id: p.stat_id,
                    param: p.param,
                    value: p.value,
                }
            }
        })
        .collect()
}

pub fn project_item(item: &Item, include_placement: bool) -> TransferItem {
    let placement = if include_placement {
        Some(TransferPlacement {
            mode: item.header.mode,
            location: item.header.location,
            x: item.header.x,
            y: item.header.y,
            page: item.header.page,
        })
    } else {
        None
    };

    let code = if !item.body.code.trim().is_empty() {
        item.body.code.trim().to_string()
    } else {
        item.code.trim().to_string()
    };

    TransferItem {
        code,
        placement,
        is_compact: item.header.is_compact,
        is_identified: item.header.is_identified,
        is_ethereal: item.header.is_ethereal,
        is_socketed: item.header.is_socketed,
        is_runeword: item.header.is_runeword,
        is_personalized: item.header.is_personalized,
        quality: quality_to_u8(item.header.quality),
        level: item.header.level,
        low_high_graphic_bits: item.low_high_graphic_bits,
        magic_prefix: item.magic_prefix,
        magic_suffix: item.magic_suffix,
        rare_names: [item.rare_name_1, item.rare_name_2],
        rare_affixes: item.rare_affixes,
        unique_id: item.unique_id,
        set_list_count: item.set_list_count,
        runeword_id: item.runeword_id,
        runeword_level: item.runeword_level,
        multi_graphics_bits: if item.has_multiple_graphics {
            item.multi_graphics_bits
        } else {
            None
        },
        class_specific_bits: if item.has_class_specific_data {
            item.class_specific_bits
        } else {
            None
        },
        defense: item.body.defense.or(item.defense),
        max_durability: item.body.max_durability.or(item.max_durability),
        current_durability: item.body.current_durability.or(item.current_durability),
        quantity: item.body.quantity.or(item.quantity),
        sockets: item.sockets,
        personalized_name: item.personalized_player_name.clone(),
        properties: project_stats(&item.properties),
        set_attributes: item
            .set_attributes
            .iter()
            .map(|group| project_stats(group))
            .collect(),
        runeword_attributes: project_stats(&item.runeword_attributes),
        socketed_items: item
            .socketed_items
            .iter()
            .map(|child| project_item(child, false))
            .collect(),
    }
}

fn reconstruct_stats(stats: &[TransferStat]) -> Vec<ItemProperty> {
    stats
        .iter()
        .map(|st| match st {
            TransferStat::Decoded {
                stat_id,
                param,
                value,
            } => {
                let save_add = STAT_COSTS
                    .iter()
                    .find(|c| c.id == *stat_id)
                    .map(|c| c.save_add)
                    .unwrap_or(0);
                let name = STAT_COSTS
                    .iter()
                    .find(|c| c.id == *stat_id)
                    .map(|c| c.name.to_string())
                    .unwrap_or_else(|| format!("stat_{stat_id}"));
                ItemProperty::new(
                    *stat_id,
                    name,
                    *param,
                    *value + save_add,
                    *value,
                    ItemBitRange::default(),
                )
            }
            TransferStat::Opaque { stat_id, raw_bits } => {
                ItemProperty::new_opaque(*stat_id, raw_bits.clone(), ItemBitRange::default())
            }
        })
        .collect()
}

pub fn reconstruct_core_item(t: &TransferItem, alpha_mode: bool) -> Item {
    let mut item = Item::empty_for_tests();
    let mut flags = 0u32;
    if t.is_identified {
        flags |= LegacyFixedHeaderLayout::IDENTIFIED_MASK;
    }
    if t.is_socketed {
        flags |= LegacyFixedHeaderLayout::SOCKETED_MASK;
    }
    if t.is_compact {
        flags |= LegacyFixedHeaderLayout::COMPACT_MASK;
    }
    if t.is_ethereal {
        flags |= LegacyFixedHeaderLayout::ETHEREAL_MASK;
    }
    if t.is_personalized {
        flags |= LegacyFixedHeaderLayout::PERSONALIZED_MASK;
    }
    if t.is_runeword {
        flags |= LegacyFixedHeaderLayout::RUNEWORD_MASK;
    }
    item.header.flags = flags;
    item.header.version = 5;
    item.header.id = if t.is_compact { None } else { Some(0) };
    item.id = item.header.id;
    item.header.save_is_alpha = alpha_mode;
    item.header.is_compact = t.is_compact;
    item.is_compact = t.is_compact;
    item.header.is_identified = t.is_identified;
    item.is_identified = t.is_identified;
    item.header.is_ethereal = t.is_ethereal;
    item.is_ethereal = t.is_ethereal;
    item.header.is_socketed = t.is_socketed;
    item.is_socketed = t.is_socketed;
    item.header.is_runeword = t.is_runeword;
    item.is_runeword = t.is_runeword;
    item.header.is_personalized = t.is_personalized;
    item.is_personalized = t.is_personalized;
    item.header.quality = u8_to_quality(t.quality);
    item.quality = item.header.quality;
    item.header.level = t.level;
    item.level = t.level;

    if let Some(ref p) = t.placement {
        item.header.mode = p.mode;
        item.header.location = p.location;
        item.header.x = p.x;
        item.header.y = p.y;
        item.header.page = p.page;
        item.body.mode = p.mode;
        item.body.location = p.location;
        item.body.x = p.x;
        item.body.y = p.y;
        item.body.page = p.page;
    }

    let padded_code = if t.code.len() < 4 {
        format!("{:<4}", t.code)
    } else {
        t.code.clone()
    };
    item.body.code = padded_code.clone();
    item.code = padded_code;
    item.low_high_graphic_bits = t.low_high_graphic_bits;
    item.magic_prefix = t.magic_prefix;
    item.magic_suffix = t.magic_suffix;
    item.rare_name_1 = t.rare_names[0];
    item.rare_name_2 = t.rare_names[1];
    item.rare_affixes = t.rare_affixes;
    item.unique_id = t.unique_id;
    item.set_list_count = t.set_list_count;
    item.runeword_id = t.runeword_id;
    item.runeword_level = t.runeword_level;
    item.has_multiple_graphics = t.multi_graphics_bits.is_some();
    item.multi_graphics_bits = t.multi_graphics_bits;
    item.has_class_specific_data = t.class_specific_bits.is_some();
    item.class_specific_bits = t.class_specific_bits;

    item.body.defense = t.defense;
    item.defense = t.defense;
    item.body.max_durability = t.max_durability;
    item.max_durability = t.max_durability;
    item.body.current_durability = t.current_durability;
    item.current_durability = t.current_durability;
    item.body.quantity = t.quantity;
    item.quantity = t.quantity;
    item.sockets = t.sockets;
    item.personalized_player_name = t.personalized_name.clone();

    item.properties = reconstruct_stats(&t.properties);
    item.set_attributes = t
        .set_attributes
        .iter()
        .map(|g| reconstruct_stats(g))
        .collect();
    item.runeword_attributes = reconstruct_stats(&t.runeword_attributes);
    item.socketed_items = t
        .socketed_items
        .iter()
        .map(|child| reconstruct_core_item(child, alpha_mode))
        .collect();
    item.num_socketed_items = item.socketed_items.len() as u8;
    if !alpha_mode {
        let set_property_flags = if !t.set_attributes.is_empty() {
            let mut flags_arr = [false; 5];
            for (i, group) in t.set_attributes.iter().take(5).enumerate() {
                flags_arr[i] = !group.is_empty();
            }
            Some(flags_arr)
        } else {
            None
        };
        item.body.d2r_v3_auxiliary = Some(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(item.header.page),
            filled_sockets: item.socketed_items.len() as u8,
            set_property_flags,
            has_quantity: t.quantity.is_some(),
            ..Default::default()
        });
    }
    item
}

fn verify_stat_slice_parity(
    label: &str,
    rebuilt: &[ItemProperty],
    orig: &[ItemProperty],
) -> Result<(), String> {
    if rebuilt.len() != orig.len() {
        return Err(format!(
            "{label} len mismatch: {} != {}",
            rebuilt.len(),
            orig.len()
        ));
    }
    for (r, o) in rebuilt.iter().zip(orig.iter()) {
        if r.stat_id != o.stat_id || r.is_opaque != o.is_opaque {
            return Err(format!(
                "{label} stat header mismatch on stat_id {}",
                o.stat_id
            ));
        }
        if o.is_opaque {
            if r.opaque_bits.as_deref().unwrap_or(&[]) != o.opaque_bits.as_deref().unwrap_or(&[]) {
                return Err(format!(
                    "{label} opaque bits mismatch on stat_id {}",
                    o.stat_id
                ));
            }
        } else if r.param != o.param || r.value != o.value {
            return Err(format!(
                "{label} value/param mismatch on stat_id {}",
                o.stat_id
            ));
        }
    }
    Ok(())
}

pub fn verify_semantic_parity(orig: &Item, rebuilt: &Item) -> Result<(), String> {
    if rebuilt.code.trim() != orig.code.trim() {
        return Err(format!(
            "code mismatch: {} != {}",
            rebuilt.code.trim(),
            orig.code.trim()
        ));
    }
    if rebuilt.header.quality != orig.header.quality {
        return Err(format!(
            "quality mismatch: {:?} != {:?}",
            rebuilt.header.quality, orig.header.quality
        ));
    }
    if rebuilt.header.level != orig.header.level {
        return Err(format!(
            "level mismatch: {:?} != {:?}",
            rebuilt.header.level, orig.header.level
        ));
    }
    if rebuilt.unique_id != orig.unique_id {
        return Err(format!(
            "unique_id mismatch: {:?} != {:?}",
            rebuilt.unique_id, orig.unique_id
        ));
    }
    if rebuilt.runeword_id != orig.runeword_id {
        return Err(format!(
            "runeword_id mismatch: {:?} != {:?}",
            rebuilt.runeword_id, orig.runeword_id
        ));
    }
    let r_def = rebuilt.body.defense.or(rebuilt.defense);
    let o_def = orig.body.defense.or(orig.defense);
    if r_def != o_def {
        return Err(format!("defense mismatch: {:?} != {:?}", r_def, o_def));
    }
    if rebuilt.sockets != orig.sockets {
        return Err(format!(
            "sockets mismatch: {:?} != {:?}",
            rebuilt.sockets, orig.sockets
        ));
    }
    verify_stat_slice_parity("properties", &rebuilt.properties, &orig.properties)?;
    verify_stat_slice_parity(
        "runeword_attributes",
        &rebuilt.runeword_attributes,
        &orig.runeword_attributes,
    )?;
    if rebuilt.socketed_items.len() != orig.socketed_items.len() {
        return Err("socketed_items len mismatch".to_string());
    }
    for (r, o) in rebuilt
        .socketed_items
        .iter()
        .zip(orig.socketed_items.iter())
    {
        verify_semantic_parity(o, r)?;
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TransferItemDiffEntry {
    pub index: usize,
    pub left_code: Option<String>,
    pub right_code: Option<String>,
    pub changed_fields: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TransferDiffSummary {
    pub identical: bool,
    pub left_count: usize,
    pub right_count: usize,
    pub matched_count: usize,
    pub changed_count: usize,
    pub left_only_count: usize,
    pub right_only_count: usize,
    pub entries: Vec<TransferItemDiffEntry>,
}

fn collect_changed_transfer_fields(left: &TransferItem, right: &TransferItem) -> Vec<String> {
    let mut changed = Vec::new();
    if left.code != right.code {
        changed.push("code".to_string());
    }
    if left.placement != right.placement {
        changed.push("placement".to_string());
    }
    if (
        left.is_compact,
        left.is_identified,
        left.is_ethereal,
        left.is_socketed,
        left.is_runeword,
        left.is_personalized,
    ) != (
        right.is_compact,
        right.is_identified,
        right.is_ethereal,
        right.is_socketed,
        right.is_runeword,
        right.is_personalized,
    ) {
        changed.push("flags".to_string());
    }
    if left.quality != right.quality {
        changed.push("quality".to_string());
    }
    if left.level != right.level {
        changed.push("level".to_string());
    }
    if left.defense != right.defense {
        changed.push("defense".to_string());
    }
    if (left.max_durability, left.current_durability)
        != (right.max_durability, right.current_durability)
    {
        changed.push("durability".to_string());
    }
    if left.quantity != right.quantity {
        changed.push("quantity".to_string());
    }
    if left.sockets != right.sockets {
        changed.push("sockets".to_string());
    }
    if left.properties != right.properties {
        changed.push("properties".to_string());
    }
    if left.set_attributes != right.set_attributes {
        changed.push("set_attributes".to_string());
    }
    if left.runeword_attributes != right.runeword_attributes {
        changed.push("runeword_attributes".to_string());
    }
    if left.socketed_items != right.socketed_items {
        changed.push("socketed_items".to_string());
    }
    if changed.is_empty() && left != right {
        changed.push("other_meta".to_string());
    }
    changed
}

/// Computes an indexed field-level diff across two `TransferItem` slices.
pub fn diff_transfer_items(left: &[TransferItem], right: &[TransferItem]) -> TransferDiffSummary {
    let max_len = left.len().max(right.len());
    let mut matched_count = 0_usize;
    let mut changed_count = 0_usize;
    let mut left_only_count = 0_usize;
    let mut right_only_count = 0_usize;
    let mut entries = Vec::new();

    for index in 0..max_len {
        match (left.get(index), right.get(index)) {
            (Some(l), Some(r)) if l == r => {
                matched_count += 1;
            }
            (Some(l), Some(r)) => {
                changed_count += 1;
                entries.push(TransferItemDiffEntry {
                    index,
                    left_code: Some(l.code.clone()),
                    right_code: Some(r.code.clone()),
                    changed_fields: collect_changed_transfer_fields(l, r),
                });
            }
            (Some(l), None) => {
                left_only_count += 1;
                entries.push(TransferItemDiffEntry {
                    index,
                    left_code: Some(l.code.clone()),
                    right_code: None,
                    changed_fields: vec!["left_only".to_string()],
                });
            }
            (None, Some(r)) => {
                right_only_count += 1;
                entries.push(TransferItemDiffEntry {
                    index,
                    left_code: None,
                    right_code: Some(r.code.clone()),
                    changed_fields: vec!["right_only".to_string()],
                });
            }
            (None, None) => {}
        }
    }

    let identical = changed_count == 0 && left_only_count == 0 && right_only_count == 0;
    TransferDiffSummary {
        identical,
        left_count: left.len(),
        right_count: right.len(),
        matched_count,
        changed_count,
        left_only_count,
        right_only_count,
        entries,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_item() -> Item {
        let mut item = Item::empty_for_tests();
        item.code = "usk".to_string();
        item.body.code = "usk".to_string();
        item.header.quality = Some(ItemQuality::Unique);
        item.quality = Some(ItemQuality::Unique);
        item.header.level = Some(85);
        item.level = Some(85);
        item.header.is_identified = true;
        item.is_identified = true;
        item.unique_id = Some(345);
        item.body.defense = Some(387);
        item.defense = Some(387);
        item.properties = vec![ItemProperty::new(
            127,
            "item_allskills".to_string(),
            0,
            2,
            2,
            ItemBitRange::default(),
        )];
        item
    }

    #[test]
    fn item_projection_and_reconstruction_parity() {
        let orig = sample_item();
        let projected = project_item(&orig, true);
        let rebuilt = reconstruct_core_item(&projected, false);
        verify_semantic_parity(&orig, &rebuilt).expect("semantic parity should hold");
    }

    #[test]
    fn transport_threshold_routing_and_uri_parsing() {
        let at_limit = "A".repeat(DIRECT_URI_SAFE_CHAR_LIMIT);
        match route_transfer_payload(&at_limit, Some("k1")) {
            TransferTransport::DirectUri { uri, payload_chars } => {
                assert_eq!(payload_chars, DIRECT_URI_SAFE_CHAR_LIMIT);
                assert_eq!(
                    parse_transfer_uri(&uri).expect("direct URI should parse"),
                    ParsedTransferUri::DirectPayload(at_limit)
                );
            }
            other => panic!("expected DirectUri at boundary, got {other:?}"),
        }

        let over_limit = "B".repeat(DIRECT_URI_SAFE_CHAR_LIMIT + 1);
        match route_transfer_payload(&over_limit, Some("sess-99")) {
            TransferTransport::ClipboardSidechannel {
                trigger_uri,
                session_key,
                clipboard_payload,
                payload_chars,
            } => {
                assert_eq!(session_key, "sess-99");
                assert_eq!(clipboard_payload, over_limit);
                assert_eq!(payload_chars, DIRECT_URI_SAFE_CHAR_LIMIT + 1);
                assert_eq!(
                    parse_transfer_uri(&trigger_uri).expect("clipboard URI should parse"),
                    ParsedTransferUri::ClipboardTrigger {
                        session_key: "sess-99".to_string()
                    }
                );
            }
            other => panic!("expected ClipboardSidechannel above threshold, got {other:?}"),
        }

        assert!(matches!(
            parse_transfer_uri("ortho://import?p="),
            Err(TransferError::InvalidPayload(_))
        ));
        assert!(matches!(
            parse_transfer_uri("ortho://import?key="),
            Err(TransferError::InvalidPayload(_))
        ));
        assert!(matches!(
            parse_transfer_uri("https://example.com/?p=abc"),
            Err(TransferError::InvalidPayload(_))
        ));
    }

    #[test]
    fn preflight_summary_and_clipboard_handshake_contract() {
        let mut ext = project_item(&sample_item(), true);
        ext.properties.push(TransferStat::Opaque {
            stat_id: 511,
            raw_bits: vec![true, false, true],
        });
        let mut compact = project_item(&sample_item(), false);
        compact.code = "r30".to_string();
        compact.is_compact = true;
        compact.properties.clear();

        let summary = build_preflight_summary(
            TransferGameVersion::D2RV3RotW,
            &[ext, compact],
        );
        assert_eq!(summary.game_version, TransferGameVersion::D2RV3RotW);
        assert_eq!(summary.item_count, 2);
        assert_eq!(summary.compact_count, 1);
        assert_eq!(summary.extended_count, 1);
        assert_eq!(summary.opaque_stat_count, 1);
        assert!(summary.has_placement);
        assert_eq!(summary.sample_codes, vec!["usk".to_string(), "r30".to_string()]);

        let env = ClipboardEnvelope::new("sess-42", "PAYLOAD_DATA");
        let verified = verify_clipboard_handshake("ortho://import?key=sess-42", &env)
            .expect("matching handshake should succeed");
        assert_eq!(verified, "PAYLOAD_DATA");

        assert!(matches!(
            verify_clipboard_handshake("ortho://import?key=wrong", &env),
            Err(TransferError::InvalidPayload(_))
        ));
        assert!(matches!(
            verify_clipboard_handshake("ortho://import?p=direct", &env),
            Err(TransferError::InvalidPayload(_))
        ));
        let bad_ver = ClipboardEnvelope {
            version: 99,
            ..env
        };
        assert!(matches!(
            verify_clipboard_handshake("ortho://import?key=sess-42", &bad_ver),
            Err(TransferError::InvalidPayload(_))
        ));
    }

    #[cfg(not(feature = "private-transfer"))]
    #[test]
    fn default_codec_reports_unsupported_without_private_feature() {
        let codec = default_transfer_codec();
        let item = project_item(&sample_item(), true);
        assert!(matches!(
            codec.encode_single(&item, TransferGameVersion::D2RV3RotW),
            Err(TransferError::Unsupported(_))
        ));
        assert!(matches!(
            codec.decode_single("abc"),
            Err(TransferError::Unsupported(_))
        ));
        assert!(matches!(
            codec.encode_pack(&[item], TransferGameVersion::D2RV3RotW, true),
            Err(TransferError::Unsupported(_))
        ));
        assert!(matches!(
            codec.decode_pack("abc"),
            Err(TransferError::Unsupported(_))
        ));
    }

    #[cfg(feature = "private-transfer")]
    #[test]
    fn default_codec_public_contract_smoke() {
        let codec = default_transfer_codec();
        let item = project_item(&sample_item(), true);

        let single = codec
            .encode_single(&item, TransferGameVersion::D2RV3RotW)
            .expect("single encode failed");
        let (gv, decoded) = codec.decode_single(&single).expect("single decode failed");
        assert_eq!(gv, TransferGameVersion::D2RV3RotW);
        assert_eq!(decoded, item);

        let pack_items = vec![item.clone(), item];
        let pack = codec
            .encode_pack(&pack_items, TransferGameVersion::D2RAlphaV105, true)
            .expect("pack encode failed");
        let (pack_gv, decoded_pack) = codec.decode_pack(&pack).expect("pack decode failed");
        assert_eq!(pack_gv, TransferGameVersion::D2RAlphaV105);
        assert_eq!(decoded_pack, pack_items);
    }

    #[test]
    fn gateway_export_and_preview_contract() {
        let codec = default_transfer_codec();
        let item = project_item(&sample_item(), true);

        assert!(matches!(
            export_items_to_transport(&codec, &[], TransferGameVersion::D2RV3RotW, true, None),
            Err(TransferError::InvalidPayload(_))
        ));
        assert!(matches!(
            preview_incoming_transfer(&codec, "ortho://import?key=missing-env", None),
            Err(TransferError::InvalidPayload(_))
        ));

        #[cfg(not(feature = "private-transfer"))]
        {
            assert!(matches!(
                export_items_to_transport(
                    &codec,
                    &[item],
                    TransferGameVersion::D2RV3RotW,
                    true,
                    None
                ),
                Err(TransferError::Unsupported(_))
            ));
            assert!(matches!(
                preview_incoming_transfer(&codec, "ortho://import?p=abc", None),
                Err(TransferError::Unsupported(_))
            ));
        }

        #[cfg(feature = "private-transfer")]
        {
            let transport = export_items_to_transport(
                &codec,
                std::slice::from_ref(&item),
                TransferGameVersion::D2RV3RotW,
                true,
                Some("k1"),
            )
            .expect("single gateway export failed");
            match transport {
                TransferTransport::DirectUri { uri, .. } => {
                    let preview = preview_incoming_transfer(&codec, &uri, None)
                        .expect("direct gateway preview failed");
                    assert!(!preview.used_clipboard);
                    assert_eq!(preview.items, vec![item.clone()]);
                    assert_eq!(preview.summary.item_count, 1);
                }
                other => panic!("expected DirectUri for 1 item, got {other:?}"),
            }

            let pack = vec![item.clone(), item];
            let payload = codec
                .encode_pack(&pack, TransferGameVersion::D2RAlphaV105, true)
                .expect("pack encode failed");
            let env = ClipboardEnvelope::new("sess-gw", payload);
            let preview = preview_incoming_transfer(
                &codec,
                "ortho://import?key=sess-gw",
                Some(&env),
            )
            .expect("clipboard gateway preview failed");
            assert!(preview.used_clipboard);
            assert_eq!(preview.summary.game_version, TransferGameVersion::D2RAlphaV105);
            assert_eq!(preview.items, pack);
        }
    }

    #[test]
    fn clipboard_envelope_json_wire_contract() {
        let env = ClipboardEnvelope::new("sess-json", "B64PAYLOAD");
        let raw_json = env.to_json_string().expect("envelope json serialize failed");
        let parsed = ClipboardEnvelope::from_json_str(&raw_json)
            .expect("envelope json deserialize failed");
        assert_eq!(parsed, env);

        assert!(matches!(
            ClipboardEnvelope::from_json_str("{malformed"),
            Err(TransferError::InvalidPayload(_))
        ));

        let item = project_item(&sample_item(), true);
        let summary = build_preflight_summary(TransferGameVersion::D2RV3RotW, &[item.clone()]);
        let summary_json = serde_json::to_string(&summary).expect("summary json serialize failed");
        assert!(summary_json.contains("\"item_count\":1"));
        assert!(summary_json.contains("\"opaque_stat_count\":0"));
        let decoded_summary: TransferPreflightSummary =
            serde_json::from_str(&summary_json).expect("summary json deserialize failed");
        assert_eq!(decoded_summary, summary);

        let codec = default_transfer_codec();
        assert!(matches!(
            preview_incoming_transfer_json(&codec, "ortho://import?key=sess-json", Some("bad json")),
            Err(TransferError::InvalidPayload(_))
        ));

        #[cfg(feature = "private-transfer")]
        {
            let pack = vec![item.clone(), item];
            let payload = codec
                .encode_pack(&pack, TransferGameVersion::D2RAlphaV105, true)
                .expect("pack encode failed");
            let wire = ClipboardEnvelope::new("sess-wire", payload)
                .to_json_string()
                .expect("wire json encode failed");
            let preview = preview_incoming_transfer_json(
                &codec,
                "ortho://import?key=sess-wire",
                Some(&wire),
            )
            .expect("json gateway preview failed");
            assert!(preview.used_clipboard);
            assert_eq!(preview.summary.game_version, TransferGameVersion::D2RAlphaV105);
            assert_eq!(preview.items, pack);
        }
    }

    #[test]
    fn version_compatibility_and_batch_reconstruct_contract() {
        assert_eq!(
            check_version_compatibility(
                TransferGameVersion::D2RV3RotW,
                TransferGameVersion::D2RV3RotW
            ),
            TransferVersionCompatibility::ExactMatch
        );
        assert_eq!(
            check_version_compatibility(
                TransferGameVersion::D2R25to27,
                TransferGameVersion::D2RV3RotW
            ),
            TransferVersionCompatibility::CompatibleSameEra
        );
        assert_eq!(
            check_version_compatibility(
                TransferGameVersion::Unspecified,
                TransferGameVersion::D2RAlphaV105
            ),
            TransferVersionCompatibility::UnspecifiedSource
        );
        let cross = check_version_compatibility(
            TransferGameVersion::D2RAlphaV105,
            TransferGameVersion::D2RV3RotW,
        );
        assert_eq!(
            cross,
            TransferVersionCompatibility::CrossAlphaBoundary {
                source: TransferGameVersion::D2RAlphaV105,
                target: TransferGameVersion::D2RV3RotW,
            }
        );
        let cross_json =
            serde_json::to_string(&cross).expect("compatibility enum serialize failed");
        let cross_back: TransferVersionCompatibility =
            serde_json::from_str(&cross_json).expect("compatibility enum deserialize failed");
        assert_eq!(cross_back, cross);

        let orig = sample_item();
        let projected = vec![project_item(&orig, true), project_item(&orig, false)];
        let preview = TransferImportPreview {
            summary: build_preflight_summary(TransferGameVersion::D2RV3RotW, &projected),
            items: projected,
            used_clipboard: false,
        };
        let rebuilt = reconstruct_core_items(&preview, None);
        assert_eq!(rebuilt.len(), 2);
        for item in &rebuilt {
            verify_semantic_parity(&orig, item).expect("batch reconstruction parity failed");
        }
    }

    #[test]
    fn export_bundle_and_import_preview_roundtrip_contract() {
        let codec = default_transfer_codec();
        let orig = sample_item();
        let projected = project_item(&orig, true);

        assert!(matches!(
            export_items_to_bundle(&codec, &[], TransferGameVersion::D2RV3RotW, true, None),
            Err(TransferError::InvalidPayload(_))
        ));

        let sample_bundle = TransferExportBundle {
            uri: "ortho://import?p=ABC".to_string(),
            clipboard_json: None,
            summary: build_preflight_summary(
                TransferGameVersion::D2RV3RotW,
                std::slice::from_ref(&projected),
            ),
            payload_chars: 3,
            used_clipboard: false,
        };
        let bundle_json =
            serde_json::to_string(&sample_bundle).expect("bundle serialize should succeed");
        let bundle_back: TransferExportBundle =
            serde_json::from_str(&bundle_json).expect("bundle deserialize should succeed");
        assert_eq!(bundle_back, sample_bundle);

        #[cfg(not(feature = "private-transfer"))]
        {
            assert!(matches!(
                export_items_to_bundle(
                    &codec,
                    std::slice::from_ref(&projected),
                    TransferGameVersion::D2RV3RotW,
                    true,
                    Some("b1"),
                ),
                Err(TransferError::Unsupported(_))
            ));
        }

        #[cfg(feature = "private-transfer")]
        {
            let single_bundle = export_items_to_bundle(
                &codec,
                std::slice::from_ref(&projected),
                TransferGameVersion::D2RV3RotW,
                true,
                Some("bundle-k1"),
            )
            .expect("single bundle export failed");
            assert!(!single_bundle.used_clipboard);
            assert!(single_bundle.clipboard_json.is_none());
            assert_eq!(single_bundle.summary.item_count, 1);

            let preview = preview_incoming_transfer_json(
                &codec,
                &single_bundle.uri,
                single_bundle.clipboard_json.as_deref(),
            )
            .expect("bundle preview import failed");
            assert_eq!(preview.items, vec![projected.clone()]);
            assert_eq!(preview.summary, single_bundle.summary);
            assert_eq!(
                check_version_compatibility(
                    preview.summary.game_version,
                    TransferGameVersion::D2RV3RotW
                ),
                TransferVersionCompatibility::ExactMatch
            );
            let rebuilt = reconstruct_core_items(&preview, None);
            assert_eq!(rebuilt.len(), 1);
            verify_semantic_parity(&orig, &rebuilt[0]).expect("bundle reconstruct parity failed");
        }
    }

    #[test]
    fn plan_incoming_transfer_json_contract() {
        let codec = default_transfer_codec();
        let orig = sample_item();
        let projected = project_item(&orig, true);

        let sample_plan = TransferImportPlan {
            preview: TransferImportPreview {
                summary: build_preflight_summary(
                    TransferGameVersion::D2RV3RotW,
                    std::slice::from_ref(&projected),
                ),
                items: vec![projected.clone()],
                used_clipboard: false,
            },
            compatibility: TransferVersionCompatibility::ExactMatch,
            requires_confirmation: false,
        };
        let plan_json = serde_json::to_string(&sample_plan).expect("plan serialize failed");
        let plan_back: TransferImportPlan =
            serde_json::from_str(&plan_json).expect("plan deserialize failed");
        assert_eq!(plan_back, sample_plan);

        #[cfg(not(feature = "private-transfer"))]
        {
            assert!(matches!(
                plan_incoming_transfer_json(
                    &codec,
                    "ortho://import?p=abc",
                    None,
                    TransferGameVersion::D2RV3RotW,
                ),
                Err(TransferError::Unsupported(_))
            ));
        }

        #[cfg(feature = "private-transfer")]
        {
            let single_bundle = export_items_to_bundle(
                &codec,
                std::slice::from_ref(&projected),
                TransferGameVersion::D2RV3RotW,
                true,
                None,
            )
            .expect("single bundle export failed");

            let clean_plan = plan_incoming_transfer_json(
                &codec,
                &single_bundle.uri,
                single_bundle.clipboard_json.as_deref(),
                TransferGameVersion::D2RV3RotW,
            )
            .expect("clean import plan failed");
            assert_eq!(clean_plan.compatibility, TransferVersionCompatibility::ExactMatch);
            assert!(!clean_plan.requires_confirmation);
            assert_eq!(clean_plan.preview.items, vec![projected.clone()]);

            let cross_plan = plan_incoming_transfer_json(
                &codec,
                &single_bundle.uri,
                single_bundle.clipboard_json.as_deref(),
                TransferGameVersion::D2RAlphaV105,
            )
            .expect("cross-alpha import plan failed");
            assert!(matches!(
                cross_plan.compatibility,
                TransferVersionCompatibility::CrossAlphaBoundary { .. }
            ));
            assert!(cross_plan.requires_confirmation);
        }
    }

    #[test]
    fn diff_transfer_items_detects_equal_changed_and_length_mismatch() {
        let base = project_item(&sample_item(), false);
        let mut modified = base.clone();
        modified.defense = Some(999);
        modified.properties.push(TransferStat::Decoded {
            stat_id: 16,
            param: 0,
            value: 50,
        });

        let same = diff_transfer_items(std::slice::from_ref(&base), std::slice::from_ref(&base));
        assert!(same.identical);
        assert_eq!(same.matched_count, 1);
        assert!(same.entries.is_empty());

        let diff = diff_transfer_items(
            &[base.clone(), base.clone()],
            std::slice::from_ref(&modified),
        );
        assert!(!diff.identical);
        assert_eq!(diff.left_count, 2);
        assert_eq!(diff.right_count, 1);
        assert_eq!(diff.matched_count, 0);
        assert_eq!(diff.changed_count, 1);
        assert_eq!(diff.left_only_count, 1);
        assert_eq!(diff.right_only_count, 0);
        assert_eq!(diff.entries[0].index, 0);
        assert!(diff.entries[0].changed_fields.contains(&"defense".to_string()));
        assert!(diff.entries[0].changed_fields.contains(&"properties".to_string()));
        assert_eq!(diff.entries[1].index, 1);
        assert_eq!(diff.entries[1].changed_fields, vec!["left_only".to_string()]);
    }
}
