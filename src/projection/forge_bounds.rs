//! Field limits shared by Item Forge no-op detection and mutation.

use super::{Item, stat_value_bounds};
use crate::data::generated::layout_policy::D2rV3ExtendedPayloadWidths;
use crate::domain::stats::stat_save_bits;

pub(super) fn defense_max() -> i32 {
    stat_value_bounds(31).map_or(2037, |(_, max, _)| max)
}

pub(super) fn quantity_range(item: &Item) -> (i32, i32) {
    let bits = D2rV3ExtendedPayloadWidths::QUANTITY.min(31);
    let min = i32::from(!crate::engine::quantity::uses_v3_stack_quantity(item));
    (min, ((1i64 << bits) - 1) as i32)
}

fn durability_limit(stat: u32) -> i32 {
    let bits = stat_save_bits(stat).unwrap_or(8).min(31);
    ((1i64 << bits) - 1) as i32
}

pub(super) fn max_durability_limit() -> i32 {
    durability_limit(73)
}

pub(super) struct CurrentDurability {
    alpha: bool,
    pub(super) bit_limit: i32,
}

impl CurrentDurability {
    pub(super) fn new(alpha: bool) -> Self {
        Self {
            alpha,
            bit_limit: durability_limit(72),
        }
    }

    pub(super) fn at_base(&self, item: &Item, base: i32) -> i32 {
        let effective = if !self.alpha && base > 0 && crate::engine::is_explicit_v105(item) {
            crate::engine::durability::effective_maximum_at_base(item, base as u32, 0)
                .map(|value| value as i32)
                .unwrap_or(base)
        } else {
            base
        };
        effective.min(self.bit_limit)
    }

    pub(super) fn for_edit(&self, item: &Item, requested_max: Option<i32>) -> i32 {
        requested_max
            .or(item.max_durability.map(|n| n as i32))
            .map(|base| self.at_base(item, base))
            .unwrap_or(self.bit_limit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::HuffmanTree;
    use d2r_macros::settled_contract_test;

    #[settled_contract_test]
    fn session_dialect_controls_effective_orb_durability() {
        let bytes = include_bytes!(
            "../../tests/fixtures/savegames/gameplay/normal/act1/TESTDRUID_Quest1_DenOfEvil_Done_PreAkara.d2s"
        );
        let items = Item::read_player_items_d2r_v3(bytes, &HuffmanTree::new()).unwrap();
        let orb = &items[19];
        assert_eq!(orb.max_durability, Some(20));
        assert_eq!(CurrentDurability::new(false).for_edit(orb, None), 22);
        assert_eq!(CurrentDurability::new(true).for_edit(orb, None), 20);
        assert_eq!(CurrentDurability::new(true).for_edit(orb, Some(15)), 15);
    }
}
