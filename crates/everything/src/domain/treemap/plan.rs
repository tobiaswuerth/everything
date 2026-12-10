use alloc::collections::VecDeque;
use std::collections::HashSet;

use super::{Tile, split};
use crate::domain::footprint::{Footprint, Measure, Weight};
use crate::domain::index::EntryId;
use crate::domain::snapshot::Snapshot;

#[cfg(test)]
mod tests;

// An opened folder shows this many levels more than the view.
const EXTRA_LEVELS: u8 = 2;
// The strip at the top of an opened folder's tile that names it.
const HEADER: u32 = 18;
// The border around the inside of an opened folder's tile.
const INSET: u32 = 2;
// Items whose tile would cover fewer pixels than this merge into the rest of their folder.
const MIN_AREA: u128 = 64;
// The narrowest inside of a folder worth showing contents in.
const MIN_SIDE: u32 = 8;
// The smallest tile that offers to open its folder further.
const OPENABLE_HEIGHT: u32 = 48;
const OPENABLE_WIDTH: u32 = 80;

// What a tile stands for: an entry, or the rest of a folder (None: of the top) merged into one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Item {
    Entry(EntryId),
    Rest(Option<EntryId>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Placed {
    depth: u8,
    group: usize,
    holds: bool,
    item: Item,
    openable: bool,
    tile: Tile,
    weight: Weight,
}

impl Placed {
    pub(crate) const fn depth(self) -> u8 {
        self.depth
    }

    // Which of the top tiles this one lies in, counted from the heaviest.
    pub(crate) const fn group(self) -> usize {
        self.group
    }

    // Whether the tile shows what its folder holds inside it.
    pub(crate) const fn holds(self) -> bool {
        self.holds
    }

    pub(crate) const fn item(self) -> Item {
        self.item
    }

    pub(crate) const fn openable(self) -> bool {
        self.openable
    }

    pub(crate) const fn tile(self) -> Tile {
        self.tile
    }

    pub(crate) const fn weight(self) -> Weight {
        self.weight
    }
}

// What the map shows: how many levels, which folders were opened further, by which measure, and
// at most how many tiles.
#[derive(Debug)]
pub(crate) struct View<'opened> {
    cap: usize,
    depth: u8,
    measure: Measure,
    opened: &'opened HashSet<EntryId>,
}

impl<'opened> View<'opened> {
    pub(crate) const fn new(
        measure: Measure,
        depth: u8,
        opened: &'opened HashSet<EntryId>,
        cap: usize,
    ) -> Self {
        Self { cap, depth, measure, opened }
    }
}

// The space a folder's tiles share: its area and how many tiles the cap still allows.
#[derive(Clone, Copy, Debug)]
struct Room {
    area: u64,
    tiles: usize,
}

// A folder whose contents are laid out in a tile: how deep it lies and may go, and which top tile
// it lies in.
#[derive(Clone, Copy, Debug)]
struct Level {
    depth: u8,
    group: Option<usize>,
    limit: u8,
    parent: Option<EntryId>,
    tile: Tile,
}

// What planning reads: the listed rows' footprint in its snapshot, and the view asked for.
struct Planner<'planned> {
    footprint: &'planned Footprint,
    snapshot: &'planned Snapshot,
    view: &'planned View<'planned>,
}

impl Planner<'_> {
    // A tile for an item of a level and, for a folder that shows its contents, the level inside it.
    fn placed(
        &self,
        level: Level,
        (item, weight): (Item, Weight),
        room: Tile,
        position: usize,
    ) -> (Placed, Option<Level>) {
        let folder = match item {
            Item::Entry(id) if self.snapshot.meta(id).is_dir() => Some(id),
            Item::Entry(_) | Item::Rest(_) => None,
        };
        let deeper = level.depth.saturating_add(1);
        let reach = folder
            .filter(|id| self.view.opened.contains(id))
            .map_or(level.limit, |_| level.limit.max(deeper.saturating_add(EXTRA_LEVELS)));
        let inside = folder.filter(|_| deeper < reach).and_then(|_| inner(room));
        let big = room.width() >= OPENABLE_WIDTH && room.height() >= OPENABLE_HEIGHT;
        let openable =
            inside.is_none() && big && folder.is_some_and(|id| holds_more(self.footprint, id));
        let group = level.group.unwrap_or(position);
        let next = folder.zip(inside).map(|(id, tile)| Level {
            depth: deeper,
            group: Some(group),
            limit: reach,
            parent: Some(id),
            tile,
        });
        let holds = inside.is_some();
        (Placed { depth: level.depth, group, holds, item, openable, tile: room, weight }, next)
    }

    // Where the map starts: above the indexed folders, or inside the only one when it holds listed
    // entries, as it would otherwise be one tile.
    fn top(&self) -> Option<EntryId> {
        let holds = |folder: EntryId| {
            self.snapshot.meta(folder).is_dir()
                && self.footprint.inside(self.snapshot, Some(folder)).by(self.view.measure) > 0
        };
        match self.footprint.children(None, self.view.measure) {
            [only] if holds(*only) => Some(*only),
            _ => None,
        }
    }
}

// The tiles of a folder: what it holds, heaviest first, as long as each is big enough to see and
// the cap allows, and one tile for the rest of the folder, which takes what was left out.
fn contents(
    snapshot: &Snapshot,
    footprint: &Footprint,
    parent: Option<EntryId>,
    view: &View<'_>,
    room: Room,
) -> Vec<(Item, Weight)> {
    let inside = footprint.inside(snapshot, parent);
    let total = u128::from(inside.by(view.measure));
    let seen = |weight: Weight| {
        let share = u128::from(weight.by(view.measure)).saturating_mul(u128::from(room.area));
        share.checked_div(total).unwrap_or(0) >= MIN_AREA
    };
    let mut kept: Vec<(Item, Weight)> = Vec::new();
    let mut shown = Weight::default();
    for &id in footprint.children(parent, view.measure) {
        let weight = footprint.weight(snapshot, id);
        if kept.len() == room.tiles || !seen(weight) {
            break;
        }
        shown = shown.plus(weight);
        kept.push((Item::Entry(id), weight));
    }
    let mut rest = inside.minus(shown);
    if rest.by(view.measure) > 0 {
        // The rest needs a tile of its own: the lightest tile kept makes room for it when the cap
        // is reached.
        let squeezed = kept.split_off(kept.len().min(room.tiles.saturating_sub(1)));
        rest = squeezed.iter().fold(rest, |merged, &(_, weight)| merged.plus(weight));
        kept.push((Item::Rest(parent), rest));
    }
    kept
}

// The inside of a folder's tile, below the strip that names it.
fn inner(tile: Tile) -> Option<Tile> {
    let width = tile.width().checked_sub(INSET.saturating_mul(2))?;
    let height = tile.height().checked_sub(HEADER.saturating_add(INSET))?;
    let fits = width >= MIN_SIDE && height >= MIN_SIDE;
    let (left, top) = (tile.left().saturating_add(INSET), tile.top().saturating_add(HEADER));
    fits.then_some(Tile::new(left, top, width, height))
}

fn holds_more(footprint: &Footprint, folder: EntryId) -> bool {
    !footprint.children(Some(folder), Measure::Bytes).is_empty()
}

// Tiles for what the listed rows weigh, level by level from the top down, so that the cap cuts
// off the deepest levels first. A folder within the view's depth, or opened further, shows its
// contents inside its tile; one at the edge with room to show more can be opened.
pub(crate) fn plan(
    snapshot: &Snapshot,
    footprint: &Footprint,
    view: &View<'_>,
    area: Tile,
) -> Vec<Placed> {
    let planner = Planner { footprint, snapshot, view };
    let first =
        Level { depth: 0, group: None, limit: view.depth, parent: planner.top(), tile: area };
    let mut placed: Vec<Placed> = Vec::new();
    let mut pending = VecDeque::from([first]);
    while let Some(level) = pending.pop_front() {
        let tiles = view.cap.saturating_sub(placed.len());
        if tiles == 0 {
            break;
        }
        let room = Room { area: level.tile.area(), tiles };
        let kept = contents(snapshot, footprint, level.parent, view, room);
        let values: Vec<u64> = kept.iter().map(|&(_, weight)| weight.by(view.measure)).collect();
        let spaces = split(&values, level.tile);
        for (position, (entry, space)) in kept.into_iter().zip(spaces).enumerate() {
            let (tile, next) = planner.placed(level, entry, space, position);
            placed.push(tile);
            pending.extend(next);
        }
    }
    placed
}
