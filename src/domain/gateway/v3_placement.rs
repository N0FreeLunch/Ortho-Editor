//! Strict spatial admission for typed V3 grid imports and relocations.

use crate::domain::inventory::InventoryGrid;
use crate::domain::item::stream::{ItemContainer, ItemStreamDialect};
use crate::domain::vo::{InventoryCoordinate, InventoryPlacement, ItemSize};
use crate::item::Item;

pub(super) fn is_context(item: &Item, items: &[Item]) -> bool {
    item.body.d2r_v3_auxiliary.is_some()
        || items
            .iter()
            .any(|item| item.body.d2r_v3_auxiliary.is_some())
}

fn grid(container: ItemContainer) -> Result<InventoryGrid, &'static str> {
    match container {
        ItemContainer::Inventory => Ok(InventoryGrid::new_inventory()),
        ItemContainer::Stash => Ok(InventoryGrid::new_stash()),
        ItemContainer::Cube => Ok(InventoryGrid::new_cube()),
        _ => Err("V3 destination must be an inventory, stash or cube grid"),
    }
}

fn size(item: &Item) -> Result<ItemSize, &'static str> {
    let template = crate::data::repository::DataRepository::get_item_template(item.code().trim())
        .ok_or("Unknown V3 item footprint")?;
    ItemSize::new(template.width, template.height)
}

fn placement(item: &Item, x: u8, y: u8) -> Result<InventoryPlacement, &'static str> {
    InventoryPlacement::new(InventoryCoordinate::new(x, y)?, size(item)?)
}

fn check(grid: &InventoryGrid, placement: InventoryPlacement) -> Option<bool> {
    grid.bitboard_collision_u128(
        placement.coordinate().x(),
        placement.coordinate().y(),
        placement.size().width(),
        placement.size().height(),
    )
}

fn bounds_error(container: ItemContainer) -> &'static str {
    match container {
        ItemContainer::Inventory => "Item placement exceeds inventory boundaries",
        ItemContainer::Stash => "Item placement exceeds stash boundaries",
        _ => "Item placement exceeds cube boundaries",
    }
}

pub(super) fn bounds(item: &Item, x: u8, y: u8) -> Result<InventoryPlacement, &'static str> {
    let placement = placement(item, x, y)?;
    if check(&InventoryGrid::new_inventory(), placement) != Some(false) {
        return Err(bounds_error(ItemContainer::Inventory));
    }
    Ok(placement)
}

pub(super) fn inventory(
    item: &Item,
    x: u8,
    y: u8,
    items: &[Item],
) -> Result<InventoryPlacement, &'static str> {
    validate(item, x, y, items, ItemContainer::Inventory, None)
}

pub(super) fn relocation(
    item: &Item,
    x: u8,
    y: u8,
    items: &[Item],
    bucket: (u8, u8, u8),
) -> Result<InventoryPlacement, &'static str> {
    if item.body.d2r_v3_auxiliary.is_none() {
        return Err("V3 relocation requires a typed current source item");
    }
    // Reuse one probe and align only the root replay cache. Derived equality
    // still compares every typed field, source range and complete child model.
    let mut probe = item.clone();
    let mut matches = items.iter().enumerate().filter_map(|(index, current)| {
        if current.range != probe.range || current.header != probe.header {
            return None;
        }
        probe.bits.clone_from(&current.bits);
        (current == &probe).then_some(index)
    });
    let source = matches
        .next()
        .ok_or("V3 relocation source is missing or stale")?;
    if matches.next().is_some() {
        return Err("V3 relocation source is ambiguous");
    }
    if bucket.1 != 0 || bucket.2 != 0 {
        return Err("V3 relocation destination must be a stored grid item");
    }
    probe.set_owner_bucket(bucket.0, bucket.1, bucket.2);
    let container = ItemStreamDialect::D2rV3.placement(&probe).container;
    validate(item, x, y, items, container, Some(source))
}

fn validate(
    item: &Item,
    x: u8,
    y: u8,
    items: &[Item],
    container: ItemContainer,
    source: Option<usize>,
) -> Result<InventoryPlacement, &'static str> {
    let mut occupied = grid(container)?;
    let target = placement(item, x, y)?;
    if check(&occupied, target) != Some(false) {
        return Err(bounds_error(container));
    }
    let mut cubes = 0;
    let mut cube_contents = container == ItemContainer::Cube;
    let mut cube_grid = InventoryGrid::new_cube();
    for (index, current) in items.iter().enumerate() {
        let current_container = ItemStreamDialect::D2rV3.placement(current).container;
        // Socket children, when supplied explicitly, follow their parent rather
        // than claiming cells in a player container.
        if current.mode == 6 && !current.is_cube_container() {
            continue;
        }
        if current_container == ItemContainer::Unknown {
            return Err("V3 snapshot contains an unknown placement");
        }
        if current.is_cube_container() {
            cubes += 1;
            if !matches!(
                current_container,
                ItemContainer::Inventory | ItemContainer::Stash
            ) {
                return Err("Horadric Cube must be accessible outside itself");
            }
            let current_placement = placement(current, current.x, current.y)?;
            if check(&grid(current_container)?, current_placement) != Some(false) {
                return Err("Horadric Cube has an invalid placement");
            }
        }
        if matches!(
            current_container,
            ItemContainer::Inventory | ItemContainer::Stash | ItemContainer::Cube
        ) {
            let current_placement = placement(current, current.x, current.y)?;
            if current_container == ItemContainer::Cube {
                cube_contents = true;
                occupy(&mut cube_grid, current_placement)?;
            }
            if Some(index) != source && current_container == container {
                occupy(&mut occupied, current_placement)?;
            }
        }
    }
    if item.is_cube_container() {
        if container == ItemContainer::Cube {
            return Err("Horadric Cube cannot contain itself");
        }
        if source.is_none() {
            cubes += 1;
        }
    }
    if cubes > 1 || (cube_contents && cubes != 1) {
        return Err("V3 cube contents require exactly one accessible Horadric Cube");
    }
    match check(&occupied, target) {
        Some(false) => Ok(target),
        Some(true) => Err(match container {
            ItemContainer::Inventory => "Item placement overlaps occupied inventory cells",
            ItemContainer::Stash => "Item placement overlaps occupied stash cells",
            _ => "Item placement overlaps occupied cube cells",
        }),
        None => Err(bounds_error(container)),
    }
}

fn occupy(grid: &mut InventoryGrid, placement: InventoryPlacement) -> Result<(), &'static str> {
    // Check before occupy: the existing mutator uses u8 coordinate addition.
    if check(grid, placement) != Some(false)
        || !grid.occupy(
            placement.coordinate().x(),
            placement.coordinate().y(),
            placement.size().width(),
            placement.size().height(),
        )
    {
        return Err("V3 snapshot contains invalid or overlapping grid occupancy");
    }
    Ok(())
}
