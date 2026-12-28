//! Calculate qualified stack capacity without formatting or mutating item data.

use crate::data::DataRepository;
use crate::data::generated::layout_policy::D2rV3ExtendedPayloadWidths;
use crate::item::{Item, ItemProperty};

pub(crate) const EXTRA_STACK_STAT_ID: u32 = 254;
const QUANTITY_MAX: u32 = (1 << D2rV3ExtendedPayloadWidths::QUANTITY) - 1;

/// A capacity edit can invalidate the existing quantity even when the request omits it.
pub(crate) struct StackQuantityCheck {
    pub(crate) quantity: u32,
    pub(crate) bonus: Option<(u32, i32)>,
}

impl StackQuantityCheck {
    pub(crate) fn for_edit(
        item: &Item,
        requested: Option<u32>,
        stats: &[(u32, i32)],
    ) -> Option<Self> {
        let bonus = stats
            .iter()
            .copied()
            .find(|&(id, _)| id == EXTRA_STACK_STAT_ID);
        let quantity = requested.or_else(|| bonus.and(item.quantity))?;
        Some(Self { quantity, bonus })
    }
}

pub(crate) fn uses_v3_stack_quantity(item: &Item) -> bool {
    crate::engine::is_explicit_v105(item) && !item.header.is_compact && !item.is_compact
}

pub(crate) fn capacity_for_v3_edit(item: &Item) -> Option<u32> {
    let quantity = item.quantity?;
    let aux = item.body.d2r_v3_auxiliary.as_ref()?;
    if !aux.has_quantity
        || item.body.quantity != Some(quantity)
        || item.is_opaque()
        || item.is_semi_opaque()
        || (item.header.is_identified && !item.properties_complete)
    {
        return None;
    }
    // The edit contract has no active equipment-set context.
    qualified_stack_capacity(item, usize::MAX)
}

pub(crate) fn qualified_quantity_capacity(
    item: &Item,
    quantity: u32,
    active_set_count: usize,
) -> Option<u32> {
    if quantity > QUANTITY_MAX {
        return None;
    }
    qualified_stack_capacity(item, active_set_count)
}

fn qualified_stack_capacity(item: &Item, active_set_count: usize) -> Option<u32> {
    if item.header.save_is_alpha {
        return None;
    }
    let template = DataRepository::get_item_template(item.code.trim())?;
    if !template.is_stackable {
        return None;
    }
    let base = template
        .max_stack
        .filter(|value| (1..=QUANTITY_MAX).contains(value))?;
    if item.header.is_socketed
        || item.sockets.is_some_and(|value| value > 0)
        || !item.socketed_items.is_empty()
    {
        return None;
    }
    let unsafe_capacity = |property: &ItemProperty| {
        property.stat_id == EXTRA_STACK_STAT_ID
            || property.is_opaque
            || property.opaque_bits.is_some()
    };
    if !item.is_identified {
        let visible_unsafe = item
            .properties
            .iter()
            .chain(item.runeword_attributes.iter())
            .chain(item.set_attributes.iter().flatten())
            .any(unsafe_capacity);
        let concealed_unsafe = item
            .body
            .d2r_v3_auxiliary
            .as_ref()
            .and_then(|auxiliary| auxiliary.concealed_stats.as_ref())
            .is_some_and(|stats| {
                stats
                    .properties
                    .iter()
                    .chain(stats.runeword_attributes.iter())
                    .chain(stats.set_attributes.iter().flatten())
                    .any(unsafe_capacity)
            });
        return (!visible_unsafe && !concealed_unsafe).then_some(base);
    }
    if (!item.is_runeword && item.runeword_attributes.iter().any(unsafe_capacity))
        || (active_set_count > 1 && item.set_attributes.iter().flatten().any(unsafe_capacity))
    {
        return None;
    }
    let mut capacity = i64::from(base);
    for property in item
        .properties
        .iter()
        .chain(item.runeword_attributes.iter().filter(|_| item.is_runeword))
    {
        if property.is_opaque || property.opaque_bits.is_some() {
            return None;
        }
        if property.stat_id == EXTRA_STACK_STAT_ID {
            if !property.is_verified()
                || property.param != 0
                || property.raw_value != property.value
                || !(0..=255).contains(&property.value)
            {
                return None;
            }
            capacity = capacity.checked_add(i64::from(property.value))?;
        }
    }
    u32::try_from(capacity.min(i64::from(QUANTITY_MAX))).ok()
}
