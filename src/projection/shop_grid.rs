//! Common shop grid specification, footprint precondition validation, and 2D page packing.

use elm_rs::{Elm, ElmDecode, ElmEncode};
use serde::{Deserialize, Serialize};

/// Shared 2D grid dimensions and tile pixel scale for the shop preview panel.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Elm, ElmEncode, ElmDecode)]
pub struct ShopGridSpecView {
    pub width: i32,
    pub height: i32,
    pub cell_px: i32,
}

impl ShopGridSpecView {
    /// Canonical 10x6 shop grid with 40px square cells matching inventory/stash tiles.
    pub const DEFAULT: Self = Self {
        width: 10,
        height: 6,
        cell_px: 40,
    };

    /// Validates that the grid itself and an item footprint `(width, height)` fit within bounds.
    pub fn validate_footprint(&self, width: i32, height: i32) -> Result<(i32, i32), String> {
        if self.width < 1 || self.height < 1 || self.cell_px < 1 {
            return Err(format!(
                "Invalid shop grid specification ({}x{} @ {}px).",
                self.width, self.height, self.cell_px
            ));
        }
        if width < 1 || width > self.width || height < 1 || height > self.height {
            return Err(format!(
                "Item footprint {}x{} exceeds shop grid bounds ({}x{}).",
                width, height, self.width, self.height
            ));
        }
        Ok((width, height))
    }

    /// Packs ordered tile footprints into non-overlapping pages using row-major first-fit scan.
    pub fn pack_pages(&self, tiles: &[ShopTileFootprint]) -> Result<Vec<Vec<PlacedShopTile>>, String> {
        if tiles.is_empty() {
            self.validate_footprint(1, 1)?;
            return Ok(vec![Vec::new()]);
        }

        for tile in tiles {
            self.validate_footprint(tile.width, tile.height)?;
        }

        let mut pages: Vec<Vec<PlacedShopTile>> = Vec::new();
        let mut current_page: Vec<PlacedShopTile> = Vec::new();

        for tile in tiles {
            if let Some((x, y)) = self.find_free_slot(tile.width, tile.height, &current_page) {
                current_page.push(PlacedShopTile {
                    index: tile.index,
                    x,
                    y,
                    width: tile.width,
                    height: tile.height,
                });
            } else {
                pages.push(std::mem::take(&mut current_page));
                current_page.push(PlacedShopTile {
                    index: tile.index,
                    x: 0,
                    y: 0,
                    width: tile.width,
                    height: tile.height,
                });
            }
        }

        if !current_page.is_empty() {
            pages.push(current_page);
        }

        Ok(pages)
    }

    /// Verifies that every placed tile stays within grid bounds and no two tiles on a page overlap.
    pub fn validate_placed_pages(&self, pages: &[Vec<PlacedShopTile>]) -> Result<(), String> {
        for (page_idx, page) in pages.iter().enumerate() {
            for (i, a) in page.iter().enumerate() {
                self.validate_footprint(a.width, a.height)?;
                if a.x < 0 || a.y < 0 || a.x + a.width > self.width || a.y + a.height > self.height {
                    return Err(format!(
                        "Page {page_idx} tile {} ({}x{} at {},{}) exceeds {}x{} grid.",
                        a.index, a.width, a.height, a.x, a.y, self.width, self.height
                    ));
                }
                for b in &page[i + 1..] {
                    let overlaps = a.x < b.x + b.width
                        && a.x + a.width > b.x
                        && a.y < b.y + b.height
                        && a.y + a.height > b.y;
                    if overlaps {
                        return Err(format!(
                            "Page {page_idx} tiles {} and {} overlap.",
                            a.index, b.index
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    fn find_free_slot(&self, w: i32, h: i32, placed: &[PlacedShopTile]) -> Option<(i32, i32)> {
        for y in 0..=(self.height - h) {
            for x in 0..=(self.width - w) {
                let overlaps = placed.iter().any(|p| {
                    x < p.x + p.width && x + w > p.x && y < p.y + p.height && y + h > p.y
                });
                if !overlaps {
                    return Some((x, y));
                }
            }
        }
        None
    }
}

impl Default for ShopGridSpecView {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Input tile footprint for `ShopGridSpecView::pack_pages`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShopTileFootprint {
    pub index: usize,
    pub width: i32,
    pub height: i32,
}

/// Placed tile coordinate produced by `ShopGridSpecView::pack_pages`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlacedShopTile {
    pub index: usize,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_68_unit_tiles_across_two_10x6_pages() {
        let grid = ShopGridSpecView::DEFAULT;
        let tiles: Vec<ShopTileFootprint> = (0..68)
            .map(|index| ShopTileFootprint {
                index,
                width: 1,
                height: 1,
            })
            .collect();

        let pages = grid.pack_pages(&tiles).expect("pack 68 1x1 tiles");
        assert_eq!(pages.len(), 2);
        assert_eq!(pages[0].len(), 60);
        assert_eq!(pages[1].len(), 8);
        grid.validate_placed_pages(&pages)
            .expect("placed pages must stay inside 10x6 without overlaps");
    }

    #[test]
    fn packs_mixed_tile_sizes_without_overflow_or_overlap() {
        let grid = ShopGridSpecView::DEFAULT;
        let dims = [
            (2, 4), (2, 4), (2, 4), (2, 4), (2, 4),
            (2, 3), (2, 3), (2, 2), (2, 2), (1, 1),
            (2, 4), (1, 3), (1, 2), (1, 1), (2, 2),
        ];
        let tiles: Vec<ShopTileFootprint> = dims
            .iter()
            .enumerate()
            .map(|(index, &(width, height))| ShopTileFootprint {
                index,
                width,
                height,
            })
            .collect();

        let pages = grid.pack_pages(&tiles).expect("pack mixed tiles");
        assert!(pages.len() >= 2);
        let placed_total: usize = pages.iter().map(Vec::len).sum();
        assert_eq!(placed_total, tiles.len());
        grid.validate_placed_pages(&pages)
            .expect("mixed pages must stay inside 10x6 without overlaps");
    }

    #[test]
    fn rejects_out_of_bounds_footprints() {
        let grid = ShopGridSpecView::DEFAULT;
        assert!(grid.validate_footprint(0, 1).is_err());
        assert!(grid.validate_footprint(11, 1).is_err());
        assert!(grid.validate_footprint(1, 7).is_err());

        let bad_tiles = [ShopTileFootprint {
            index: 0,
            width: 11,
            height: 1,
        }];
        assert!(grid.pack_pages(&bad_tiles).is_err());
    }
}
