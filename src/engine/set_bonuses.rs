//! Select existing set bonuses independently of localized rendering.

use crate::data::item_specs::ItemStatRange;
use crate::data::sets::{get_set_group, get_set_items, get_set_total_pieces};
use crate::domain::item::specification::lookup_set_item;
use crate::item::{Item, ItemBitRange, ItemProperty, ItemQuality};

pub(crate) enum PieceBonusMode {
    Requested,
    Fused,
}

pub(crate) struct PieceBonusDisplay<'a> {
    pub active: bool,
    pub required_count: u8,
    pub required_member_key: Option<&'static str>,
    pub properties: &'a [ItemProperty],
    pub mode: PieceBonusMode,
}

pub(crate) struct GroupBonusDisplay {
    pub active: bool,
    pub required_count: u8,
    pub properties: Vec<ItemProperty>,
}

pub(crate) struct SetDisplay<'a> {
    pub name_key: &'static str,
    pub member_keys: Vec<&'static str>,
    pub pieces: Vec<PieceBonusDisplay<'a>>,
    pub groups: Vec<GroupBonusDisplay>,
    pub member_context_unavailable: bool,
}

fn specific_member(
    owner: &crate::data::item_specs::SetItem,
    ordinal: usize,
) -> Option<&'static crate::data::item_specs::SetItem> {
    let mut members: Vec<_> = get_set_items(owner.set_id).collect();
    members.sort_unstable_by_key(|row| row.id);
    if !(2..=6).contains(&members.len())
        || !members.iter().any(|row| row.id == owner.id)
        || members.windows(2).any(|pair| pair[0].id == pair[1].id)
    {
        return None;
    }
    members
        .into_iter()
        .filter(|row| row.id != owner.id)
        .nth(ordinal)
}

fn group_property(stat: &ItemStatRange) -> ItemProperty {
    ItemProperty::new(
        stat.stat_id,
        String::new(),
        stat.param,
        stat.min,
        stat.min,
        ItemBitRange::default(),
    )
}

/// Pairs each present flag's required piece count with its packed property list.
pub(super) fn packed_set_bonus_lists(
    flags: [bool; 5],
    lists: &[Vec<ItemProperty>],
) -> impl Iterator<Item = (usize, &[ItemProperty])> {
    flags
        .into_iter()
        .enumerate()
        .filter_map(|(ordinal, present)| present.then_some(ordinal + 2))
        .zip(lists.iter().map(Vec::as_slice))
}

pub(crate) fn displayed_set_bonuses<'a>(
    item: &'a Item,
    active_set_count: usize,
    equipped_members: Option<&[u16]>,
) -> Option<SetDisplay<'a>> {
    if item.quality != Some(ItemQuality::Set) || !item.is_identified {
        return None;
    }
    let id = item.unique_id?;
    let set_item = lookup_set_item(id)?;
    let member_keys = get_set_items(set_item.set_id).map(|s| s.index).collect();
    let mut pieces = Vec::new();
    let flags = item
        .body
        .d2r_v3_auxiliary
        .as_ref()
        .and_then(|a| a.set_property_flags);

    let lists: Vec<_> = if let Some(flags) = flags {
        packed_set_bonus_lists(flags, &item.set_attributes)
            .map(|(count, list)| (count - 2, list, PieceBonusMode::Requested))
            .collect()
    } else {
        item.set_attributes
            .iter()
            .enumerate()
            .map(|(ordinal, list)| (ordinal, list.as_slice(), PieceBonusMode::Fused))
            .collect()
    };
    let mut member_context_unavailable = false;
    for (ordinal, properties, mode) in lists {
        let (active, required_count, required_member_key) = if set_item.add_func == 1 {
            let required = specific_member(set_item, ordinal);
            member_context_unavailable |=
                required.is_none() || (equipped_members.is_none() && active_set_count >= 2);
            let active = equipped_members.is_some_and(|members| {
                members.contains(&id)
                    && required.is_some_and(|row| {
                        u16::try_from(row.id)
                            .is_ok_and(|required_id| members.contains(&required_id))
                    })
            });
            (active, 2, required.map(|row| row.index))
        } else {
            (active_set_count >= ordinal + 2, (ordinal + 2) as u8, None)
        };
        pieces.push(PieceBonusDisplay {
            active,
            required_count,
            required_member_key,
            properties,
            mode,
        });
    }

    let mut groups = Vec::new();
    if let Some(group) = get_set_group(set_item.set_id) {
        let mut counts: Vec<u8> = group.partial.iter().map(|p| p.required_count).collect();
        counts.sort();
        counts.dedup();
        for count in counts {
            let properties = group
                .partial
                .iter()
                .filter(|p| p.required_count == count)
                .map(|bonus| group_property(&bonus.stat))
                .collect();
            groups.push(GroupBonusDisplay {
                active: active_set_count >= count as usize,
                required_count: count,
                properties,
            });
        }
        if !group.full.is_empty() {
            let total_pieces = get_set_total_pieces(set_item.set_id);
            groups.push(GroupBonusDisplay {
                active: active_set_count >= total_pieces,
                required_count: total_pieces as u8,
                properties: group.full.iter().map(group_property).collect(),
            });
        }
    }

    Some(SetDisplay {
        name_key: set_item.set_id,
        member_keys,
        pieces,
        groups,
        member_context_unavailable,
    })
}

#[cfg(test)]
mod set_member_activation_tests {
    use super::*;
    use d2r_macros::settled_contract_test;

    #[settled_contract_test]
    fn set_member_activation_uses_source_row_order_and_excludes_the_owner() {
        for (owner, expected) in [(0, [1, 2]), (1, [0, 2]), (2, [0, 1])] {
            let row = lookup_set_item(owner).unwrap();
            for (ordinal, id) in expected.into_iter().enumerate() {
                assert_eq!(specific_member(row, ordinal).unwrap().id, id);
            }
            assert!(specific_member(row, 2).is_none());
        }
        let mut missing = lookup_set_item(0).unwrap().clone();
        missing.id = 65535;
        assert!(specific_member(&missing, 0).is_none());
    }

    #[settled_contract_test]
    fn set_member_activation_preserves_sparse_flags_and_unknown_context() {
        let mut item = Item {
            unique_id: Some(0),
            header: crate::item::ItemHeader {
                quality: Some(ItemQuality::Set),
                is_identified: true,
                ..Default::default()
            },
            set_attributes: vec![vec![ItemProperty::new(
                45,
                String::new(),
                0,
                25,
                225,
                ItemBitRange::default(),
            )]],
            ..Item::default()
        };
        item.body.d2r_v3_auxiliary = Some(crate::domain::item::entity::D2rV3AuxiliaryData {
            set_property_flags: Some([false, true, false, false, false]),
            ..Default::default()
        });
        let with_icon = displayed_set_bonuses(&item, 2, Some(&[0, 1])).unwrap();
        assert!(!with_icon.pieces[0].active);
        assert_eq!(
            with_icon.pieces[0].required_member_key,
            Some(lookup_set_item(2).unwrap().index)
        );
        assert!(
            displayed_set_bonuses(&item, 2, Some(&[0, 2]))
                .unwrap()
                .pieces[0]
                .active
        );
        let unknown = displayed_set_bonuses(&item, 2, None).unwrap();
        assert!(!unknown.pieces[0].active && unknown.member_context_unavailable);
        item.unique_id = Some(1);
        let ordinary = displayed_set_bonuses(&item, 2, None).unwrap();
        assert!(!ordinary.pieces[0].active);
        assert_eq!(ordinary.pieces[0].required_count, 3);
        assert!(!ordinary.member_context_unavailable);
    }
}
