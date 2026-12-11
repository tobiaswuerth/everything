mod plan;
#[cfg(test)]
mod tests;

pub(crate) use plan::{Item, Placed, View, plan};

// A rectangle in whole pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Tile {
    height: u32,
    left: u32,
    top: u32,
    width: u32,
}

impl Tile {
    pub(crate) fn area(self) -> u64 {
        u64::from(self.width).saturating_mul(u64::from(self.height))
    }

    pub(crate) const fn height(self) -> u32 {
        self.height
    }

    pub(crate) const fn left(self) -> u32 {
        self.left
    }

    pub(crate) const fn new(left: u32, top: u32, width: u32, height: u32) -> Self {
        Self { height, left, top, width }
    }

    pub(crate) const fn top(self) -> u32 {
        self.top
    }

    pub(crate) const fn width(self) -> u32 {
        self.width
    }
}

// Cuts the tile across its longer side into a part of the share's proportion and the rest.
fn divide(tile: Tile, share: u128, total: u128) -> (Tile, Tile) {
    let wide = tile.width >= tile.height;
    let side = if wide { tile.width } else { tile.height };
    let part = u128::from(side).saturating_mul(share).checked_div(total).unwrap_or(0);
    let length = u32::try_from(part).unwrap_or(side);
    let rest = side.saturating_sub(length);
    if wide {
        let after = tile.left.saturating_add(length);
        (Tile { width: length, ..tile }, Tile { left: after, width: rest, ..tile })
    } else {
        let after = tile.top.saturating_add(length);
        (Tile { height: length, ..tile }, Tile { height: rest, top: after, ..tile })
    }
}

// Fills the tile with one tile per weight, each with an area in proportion to its weight: the
// weights are split into two runs of nearly equal total and the tile across its longer side in the
// same proportion, again and again, as d3's binary treemap does. Weights in descending order give
// the squarest tiles; weights that are all zero share the tile evenly. The tiles together cover
// the tile exactly; integer pixels keep every cut exact, so no gap or overlap can appear.
pub(crate) fn split(weights: &[u64], tile: Tile) -> Vec<Tile> {
    let mut sums = Vec::with_capacity(weights.len().saturating_add(1));
    let mut running = 0_u128;
    sums.push(running);
    let even = weights.iter().all(|&weight| weight == 0);
    for &weight in weights {
        running = running.saturating_add(if even { 1 } else { u128::from(weight) });
        sums.push(running);
    }
    let at = |index: usize| sums.get(index).copied().unwrap_or(running);
    let mut tiles = vec![Tile::default(); weights.len()];
    let mut pending = vec![(0_usize, weights.len(), tile)];
    while let Some((first, end, area)) = pending.pop() {
        if end.saturating_sub(first) <= 1 {
            if let Some(slot) = tiles.get_mut(first) {
                *slot = area;
            }
            continue;
        }
        let (low, high) = (at(first), at(end));
        // How far the run before a cut is from half the run: twice its sum against both ends' sum.
        // min_by_key takes the first of equals, so a tie cuts earlier.
        let off_half = |cut: usize| at(cut).saturating_mul(2).abs_diff(low.saturating_add(high));
        let cut = (first.saturating_add(1)..end).min_by_key(|&cut| off_half(cut)).unwrap_or(end);
        let (head, tail) = divide(area, at(cut).saturating_sub(low), high.saturating_sub(low));
        pending.push((cut, end, tail));
        pending.push((first, cut, head));
    }
    tiles
}
