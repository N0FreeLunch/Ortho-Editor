//! Source socket limits selected from ordered item types and an explicit item level.

use super::{Item, type_hierarchy};
use crate::data::item_specs::get_base_socket_capacity;
use crate::data::legitimacy::SOCKET_RULES;
use crate::domain::inventory::get_item_size;

pub(crate) fn source_socket_limit(types: Vec<&str>, ilvl: u8) -> Option<u8> {
    let mut max_sockets = None;

    for type_code in types {
        if let Some(rule) = SOCKET_RULES.iter().find(|r| r.item_type == type_code) {
            let max = if ilvl >= 41 {
                rule.max_sock_high
            } else if ilvl >= 26 {
                rule.max_sock_mid
            } else {
                rule.max_sock_low
            };
            max_sockets = Some(max);
            break;
        }
    }

    max_sockets
}

/// Bounds sockets on a V3 base by its source record, level/type rules and grid area.
pub(crate) fn v3_socket_limit(code: &str, types: Vec<&str>, ilvl: u8) -> Option<u8> {
    let type_limit = source_socket_limit(types, ilvl)?;
    let base_limit = get_base_socket_capacity(code)?;
    let (width, height) = get_item_size(code);
    Some(type_limit.min(base_limit).min(width.saturating_mul(height)))
}

/// Selects the socket limit for an existing item while preserving legacy type rules.
pub(crate) fn item_socket_limit(item: &Item, ilvl: u8) -> Option<u8> {
    let code = item.code.trim();
    let types = type_hierarchy::get_all_item_types(code);
    if item.body.d2r_v3_auxiliary.is_some() {
        Some(v3_socket_limit(code, types, ilvl).unwrap_or(0))
    } else {
        source_socket_limit(types, ilvl)
    }
}
