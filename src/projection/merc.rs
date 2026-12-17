//! Mercenary domain helpers for projection, slot compatibility, and `.d2s` writeback.

use crate::data::merc_subtypes::{MercSubtypeEntry, default_merc_subtype, resolve_merc_subtype};
use crate::domain::forensic::v105::mercenary::MercenaryState;

pub const FRENZY_WEAPON_REJECTION: &str = "merc_frenzy_requires_one_handed_sword";

/// Returns the minimum experience required for the given mercenary level (`1..=98`).
pub fn exp_for_merc_level(level: i32) -> u32 {
    MercenaryState::min_experience_for_level(level.clamp(1, 98) as u8)
}

/// Infers the canonical D2R mercenary act (`0` = unhired, `1 | 2 | 3 | 5`) from `MercenaryState`.
pub fn inferred_merc_act(state: &MercenaryState, has_items: bool) -> i32 {
    let hired = state.hireling_id != 0
        || state.exists()
        || has_items;
    if !hired {
        0
    } else if state.d2r_v3_identity.is_some() {
        state.d2r_v3_subtype().map_or(0, |entry| entry.act_index)
    } else if state.class_id == 9 {
        5
    } else if state.class_id == 1 {
        3
    } else if resolve_merc_subtype(2, state.subtype_id).is_some() || state.hireling_id >= 7 {
        2
    } else {
        1
    }
}

/// Picks a random valid mercenary `name_id` for `act_index` from `d2r_data::merc_names`.
pub fn random_merc_name_id(act_index: i32, seed_hint: u32) -> u16 {
    let entries = crate::data::merc_names::merc_names_for_act(act_index);
    if entries.is_empty() {
        return 0;
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos() ^ (d.as_secs() as u32))
        .unwrap_or(0);
    let mixed = nanos
        .wrapping_mul(1_664_525)
        .wrapping_add(seed_hint.wrapping_mul(1_013_904_223))
        ^ (act_index as u32).wrapping_mul(0x9E37_79B9);
    entries[(mixed as usize) % entries.len()].id
}

/// Updates `MercenaryState` identity fields (`class_id`, `subtype_id`, `hireling_id`, `name_id`)
/// to match the requested Act (`1`, `2`, `3`, or `5`), picking a random Act-appropriate name.
pub fn apply_merc_act_preset(state: &mut MercenaryState, act_index: i32) {
    let Some(entry) = default_merc_subtype(act_index) else {
        return;
    };
    let seed_hint = state.experience ^ u32::from(state.name_id);
    apply_merc_subtype_preset(state, entry, entry.subtype_id);
    state.name_id = random_merc_name_id(act_index, seed_hint);
}

/// Applies an admitted saved ID within its skill family while retaining the name.
pub fn apply_merc_subtype_preset(
    state: &mut MercenaryState,
    entry: &MercSubtypeEntry,
    subtype_id: u8,
) {
    debug_assert!(entry.accepts_wire_id(subtype_id));
    state.class_id = entry.class_id;
    state.set_known_subtype_id(subtype_id);
    state.hireling_id = if state.class_id == 0 {
        subtype_id
    } else {
        state.class_id
    };
}

enum MercSlot {
    Head,
    Armor,
    MainHand,
    OffHand,
}

impl MercSlot {
    fn from_body_loc(body_loc: i32) -> Option<Self> {
        match body_loc {
            1 => Some(Self::Head),
            3 => Some(Self::Armor),
            4 => Some(Self::MainHand),
            5 => Some(Self::OffHand),
            _ => None,
        }
    }
}

/// Maps a mercenary `body_loc` (`1, 3, 4, 5`) to its canonical slot label.
pub fn merc_slot_label(body_loc: i32) -> Option<&'static str> {
    Some(match MercSlot::from_body_loc(body_loc)? {
        MercSlot::Head => "Head",
        MercSlot::Armor => "Armor",
        MercSlot::MainHand => "Weapon1",
        MercSlot::OffHand => "Weapon2",
    })
}

/// Validates a mercenary slot against its Act and verified V3 subtype.
pub fn item_fits_merc_slot(
    item_code: &str,
    body_loc: i32,
    act_index: i32,
    subtype: Option<&MercSubtypeEntry>,
) -> Result<(), &'static str> {
    if act_index == 0 {
        return Err("merc_not_hired");
    }
    let types = crate::engine::validation::get_all_item_types(item_code);
    let slot = MercSlot::from_body_loc(body_loc).ok_or("invalid_merc_slot")?;
    if matches!(slot, MercSlot::MainHand | MercSlot::OffHand)
        && subtype.is_some_and(MercSubtypeEntry::requires_one_handed_swords)
        && (!types.contains(&"swor")
            || !crate::data::item_specs::get_base_item_spec(item_code.trim())
                .is_some_and(|spec| spec.max_dmg2h == 0))
    {
        return Err(FRENZY_WEAPON_REJECTION);
    }
    if types.is_empty() {
        return Ok(());
    }
    let has = |t: &str| types.iter().any(|k| *k == t);
    match slot {
        MercSlot::Head => {
            if has("helm") || has("phlm") || has("pelt") || has("circ") {
                Ok(())
            } else {
                Err("merc_slot_requires_helm")
            }
        }
        MercSlot::Armor => {
            if has("tors") {
                Ok(())
            } else {
                Err("merc_slot_requires_armor")
            }
        }
        MercSlot::MainHand => {
            let valid = match act_index {
                1 => has("bow") || has("abow"),
                2 => has("spea") || has("aspe") || has("pole"),
                3 => has("swor"),
                5 => has("swor"),
                _ => false,
            };
            if valid {
                Ok(())
            } else {
                Err("merc_weapon_incompatible_with_act")
            }
        }
        MercSlot::OffHand => {
            let valid = match act_index {
                3 => has("shie") || has("ashd"),
                5 => has("swor"),
                _ => false,
            };
            if valid {
                Ok(())
            } else {
                Err("merc_offhand_incompatible_with_act")
            }
        }
    }
}
