// This software is licensed under the PolyForm Noncommercial License 1.0.0.
// Required Notice: Copyright 2026 N0FreeLunch (https://github.com/N0FreeLunch/d2r-core)

use std::{io, mem};

use crate::domain::gateway::ItemGateway;
use crate::domain::vo::InventoryPlacement;
use crate::item::{HuffmanTree, Item};

use super::ItemSlotClass;

pub fn classify_item_slot(item: &Item) -> ItemSlotClass {
    if item.mode == 6 || item.location == 6 {
        return ItemSlotClass::SocketChild;
    }
    if item.page >= 4 {
        return ItemSlotClass::StashLike;
    }
    if item.location == 0 {
        return ItemSlotClass::InventoryLike;
    }
    if (1..=3).contains(&item.location) {
        return ItemSlotClass::EquipmentLike;
    }
    ItemSlotClass::Unknown
}

/// Collect the structurally selected player stream in parent-before-child order.
/// V3 placement follows its selected dialect; inventory, belt and cube roots share
/// the coarse InventoryLike class. Socket children follow tree ownership.
pub fn collect_player_slots(
    bytes: &[u8],
    huffman: &HuffmanTree,
) -> io::Result<Vec<(Item, ItemSlotClass)>> {
    let stream = crate::domain::item::stream::PlayerItemStream::read(bytes, huffman)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let mut slots = Vec::new();
    for item in stream.items {
        push_with_children(&mut slots, item, stream.dialect, false);
    }
    Ok(slots)
}

/// Applies one coordinated save-side relocation mutation for a single item.
/// This keeps placement and owner-bucket changes aligned at the production seam.
pub fn apply_save_side_coordinated_relocation(
    item: &mut Item,
    placement: InventoryPlacement,
    page: u8,
    location: u8,
    mode: u8,
) {
    item.set_placement(placement);
    item.set_owner_bucket(page, location, mode);
}

/// Validates a relocation target first so rejected attempts leave the item untouched.
pub fn try_apply_save_side_coordinated_relocation(
    item: &mut Item,
    x: u8,
    y: u8,
    current_items: &[Item],
    page: u8,
    location: u8,
    mode: u8,
) -> Result<(), &'static str> {
    let placement =
        ItemGateway::verify_relocation_target(item, x, y, current_items, (page, location, mode))?;
    apply_save_side_coordinated_relocation(item, placement, page, location, mode);
    Ok(())
}

fn push_with_children(
    slots: &mut Vec<(Item, ItemSlotClass)>,
    mut item: Item,
    dialect: crate::domain::item::stream::ItemStreamDialect,
    is_child: bool,
) {
    use crate::domain::item::stream::{ItemContainer, ItemStreamDialect};

    let children = mem::take(&mut item.socketed_items);
    let class = if dialect == ItemStreamDialect::D2rV3 {
        if is_child {
            ItemSlotClass::SocketChild
        } else {
            match dialect.placement(&item).container {
                ItemContainer::Equipment => ItemSlotClass::EquipmentLike,
                ItemContainer::Inventory | ItemContainer::Belt | ItemContainer::Cube => {
                    ItemSlotClass::InventoryLike
                }
                ItemContainer::Stash => ItemSlotClass::StashLike,
                ItemContainer::Unknown => ItemSlotClass::Unknown,
            }
        }
    } else {
        classify_item_slot(&item)
    };
    slots.push((item, class));
    for child in children {
        push_with_children(slots, child, dialect, true);
    }
}
