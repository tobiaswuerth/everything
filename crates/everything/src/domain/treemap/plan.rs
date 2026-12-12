use alloc::collections::BinaryHeap;
use core::cmp::Reverse;
use core::iter;
use std::collections::{HashMap, HashSet};

use super::{Tile, split};
use crate::domain::footprint::{Footprint, Measure, Weight};
use crate::domain::index::EntryId;
use crate::domain::snapshot::Snapshot;

#[cfg(test)]
mod tests;

// The strip at the top of an opened folder's tile that names it.
const HEADER: u32 = 18;
// The most hues the map tells regions apart by; regions past them stay neutral.
const HUES: usize = 8;
// The border around the inside of an opened folder's tile.
const INSET: u32 = 2;
// Items whose tile would cover fewer pixels than this merge into the rest of their folder.
const MIN_AREA: u128 = 64;
// An item gets a tile of its own only where it covers at least this part of the area an even
// share of the tiles would give it; smaller ones merge into the rest of their folder, so that the
// tiles go to the largest items, whatever their depth.
const SHARE: u128 = 4;
// The narrowest inside of a folder worth showing contents in.
const MIN_SIDE: u32 = 8;

// What a tile stands for: an entry, or the rest of a folder (None: of the top) merged into one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Item {
    Entry(EntryId),
    Rest(Option<EntryId>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Placed {
    group: Option<usize>,
    holds: bool,
    item: Item,
    openable: bool,
    parent: Option<usize>,
    shade: u8,
    tile: Tile,
    weight: Weight,
}

impl Placed {
    // Which hue the tile takes, counted from the largest region; None for the frames of folders
    // split into regions, for the rest of a folder, and for regions past the hues.
    pub(crate) const fn group(self) -> Option<usize> {
        self.group
    }

    // Whether the tile shows what its folder holds inside it.
    pub(crate) const fn holds(self) -> bool {
        self.holds
    }

    pub(crate) const fn item(self) -> Item {
        self.item
    }

    // Whether the tile is a folder that has room to show listed entries inside but does not.
    pub(crate) const fn openable(self) -> bool {
        self.openable
    }

    // The tile of the folder this one lies in, as its place among the tiles planned.
    pub(crate) const fn parent(self) -> Option<usize> {
        self.parent
    }

    // How far the tile's shade lies from its region's hue: deeper tiles are paler, and each tile
    // differs from the one beside it.
    pub(crate) const fn shade(self) -> u8 {
        self.shade
    }

    pub(crate) const fn tile(self) -> Tile {
        self.tile
    }

    pub(crate) const fn weight(self) -> Weight {
        self.weight
    }
}

// What the map shows: by which measure, at most how many tiles, and the folders asked to be
// shown inside, which open before any other.
#[derive(Debug)]
pub(crate) struct View<'drilled> {
    cap: usize,
    drilled: &'drilled HashSet<EntryId>,
    measure: Measure,
}

impl<'drilled> View<'drilled> {
    pub(crate) const fn new(
        measure: Measure,
        cap: usize,
        drilled: &'drilled HashSet<EntryId>,
    ) -> Self {
        Self { cap, drilled, measure }
    }
}

// The space a folder's tiles share: its area, how many tiles the cap still allows, and the least
// area a tile of its own needs.
#[derive(Clone, Copy, Debug)]
struct Room {
    area: u64,
    least: u128,
    tiles: usize,
}

// A folder tile that could show its contents: where it was placed, its inside, and whether it
// lies toward or inside a folder asked to be shown inside.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Candidate {
    area: u64,
    drilled: bool,
    folder: EntryId,
    index: usize,
    inside: Tile,
    within: bool,
}

impl Candidate {
    // The order folders open in: those toward or inside a folder asked to be shown inside first,
    // then the largest, then the first placed.
    const fn queued(self) -> (bool, u64, Reverse<usize>, Self) {
        (self.drilled, self.area, Reverse(self.index), self)
    }
}

type Queue = BinaryHeap<(bool, u64, Reverse<usize>, Candidate)>;

// What planning reads: the listed rows' footprint in its snapshot, the view asked for, the
// folders on the way to those asked to be shown inside, the least area of a tile of its own, and
// how many tiles the overview and the folders asked to be shown inside may take together.
struct Planner<'planned> {
    budget: usize,
    footprint: &'planned Footprint,
    least: u128,
    snapshot: &'planned Snapshot,
    toward: HashSet<EntryId>,
    view: &'planned View<'planned>,
}

// A folder whose contents are being laid out: where, whether it is or lies toward or inside a
// folder asked to be shown inside, and whether inside one.
#[derive(Clone, Copy, Debug)]
struct Opening {
    drilled: bool,
    folder: Option<EntryId>,
    parent: Option<usize>,
    space: Tile,
    within: bool,
}

impl Planner<'_> {
    fn candidate(
        &self,
        item: Item,
        tile: Tile,
        opening: Opening,
        order: usize,
    ) -> Option<Candidate> {
        let Item::Entry(id) = item else { return None };
        let folder = Some(id).filter(|&entry| {
            self.snapshot.meta(entry).is_dir() && holds_more(self.footprint, entry)
        })?;
        let drilled = opening.within || self.toward.contains(&folder);
        let within = opening.within || self.view.drilled.contains(&folder);
        inner(tile).map(|inside| Candidate {
            area: tile.area(),
            drilled,
            folder,
            index: order,
            inside,
            within,
        })
    }

    // How many tiles there may be once the opening is laid out: folders asked to be shown inside
    // take tiles of their own beyond the overview's.
    const fn limit(&self, drilled: bool) -> usize {
        if drilled { self.budget } else { self.view.cap }
    }

    // Lays out the folder's contents and queues those that could open in turn; a folder that
    // would show nothing of its own, only the rest of itself, stays closed.
    fn open(&self, opening: Opening, placed: &mut Vec<Placed>, queue: &mut Queue) {
        let tiles = self.limit(opening.drilled).saturating_sub(placed.len());
        let area = opening.space.area();
        // Inside a folder asked to be shown inside, the tiles share its own area, more finely.
        let least = if opening.within { share(area, self.view.cap) } else { self.least };
        let room = Room { area, least, tiles };
        let kept = contents(self.snapshot, self.footprint, opening.folder, self.view, room);
        if opening.parent.is_some() && !kept.iter().any(|&(item, _)| matches!(item, Item::Entry(_)))
        {
            return;
        }
        let values: Vec<u64> =
            kept.iter().map(|&(_, weight)| weight.by(self.view.measure)).collect();
        for ((item, weight), tile) in kept.into_iter().zip(split(&values, opening.space)) {
            let candidate = self.candidate(item, tile, opening, placed.len());
            queue.extend(candidate.map(Candidate::queued));
            let (parent, openable) = (opening.parent, candidate.is_some());
            placed.push(Placed {
                group: None,
                holds: false,
                item,
                openable,
                parent,
                shade: 0,
                tile,
                weight,
            });
        }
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
        share.checked_div(total).unwrap_or(0) >= room.least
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

// The least area a tile of its own needs where tiles share the area: a part of an even share.
fn share(area: u64, tiles: usize) -> u128 {
    let count = u128::try_from(tiles).unwrap_or(u128::MAX);
    let even = u128::from(area).checked_div(count).unwrap_or(0);
    MIN_AREA.max(even.checked_div(SHARE).unwrap_or(0))
}

fn holds_more(footprint: &Footprint, folder: EntryId) -> bool {
    !footprint.children(Some(folder), Measure::Bytes).is_empty()
}

// The folders asked to be shown inside and every folder above them.
fn toward(snapshot: &Snapshot, drilled: &HashSet<EntryId>) -> HashSet<EntryId> {
    drilled
        .iter()
        .flat_map(|&folder| iter::successors(Some(folder), |&id| snapshot.parent(id)))
        .collect()
}

// Tiles for what the listed rows weigh: the top level fills the area, and each further tile goes
// to opening the largest folder shown, whatever its depth, so that the map spends its tiles where
// the space is. Folders asked to be shown inside, and those on the way to them, open first.
pub(crate) fn plan(
    snapshot: &Snapshot,
    footprint: &Footprint,
    view: &View<'_>,
    area: Tile,
) -> Vec<Placed> {
    let toward = toward(snapshot, view.drilled);
    let budget = view.cap.saturating_mul(view.drilled.len().saturating_add(1));
    let least = share(area.area(), view.cap);
    let planner = Planner { budget, footprint, least, snapshot, toward, view };
    let mut placed: Vec<Placed> = Vec::new();
    let mut queue = BinaryHeap::new();
    let top = planner.top();
    let first = Opening { drilled: false, folder: top, parent: None, space: area, within: false };
    planner.open(first, &mut placed, &mut queue);
    // Folders toward or inside those asked to be shown inside come first: once one of the others
    // finds no tile left, none of the rest will.
    while let Some((_, _, _, next)) = queue.pop()
        && placed.len() < planner.limit(next.drilled)
    {
        let opening = Opening {
            drilled: next.drilled,
            folder: Some(next.folder),
            parent: Some(next.index),
            space: next.inside,
            within: next.within,
        };
        planner.open(opening, &mut placed, &mut queue);
    }
    coloured(opened(placed))
}

// Marks the folders that show what they hold, which can no longer be opened.
fn opened(mut placed: Vec<Placed>) -> Vec<Placed> {
    let parents: HashSet<usize> = placed.iter().filter_map(|tile| tile.parent).collect();
    for (index, tile) in placed.iter_mut().enumerate() {
        tile.holds = parents.contains(&index);
        tile.openable &= !tile.holds;
    }
    placed
}

// Splits what the map shows into regions for the hues, whatever their depth: from the top tiles
// on, the largest region that shows two entries or more inside is replaced by them until there
// are regions for every hue. The largest regions take the hues, largest first; smaller ones stay
// neutral. Each entry takes the hue of the region it lies in, paler the deeper it lies,
// alternating with the one beside it. Tiles are placed after the folder they lie in, so one pass
// passes the hues down.
fn coloured(mut placed: Vec<Placed>) -> Vec<Placed> {
    let area = |index: usize| placed.get(index).map_or(0, |tile| tile.tile.area());
    let entries = |parent: Option<usize>| -> Vec<usize> {
        let inside = placed.iter().enumerate().filter(|(_, tile)| tile.parent == parent);
        inside
            .filter(|(_, tile)| matches!(tile.item, Item::Entry(_)))
            .map(|(index, _)| index)
            .collect()
    };
    let mut regions = entries(None);
    while regions.len() < HUES {
        let split = regions
            .iter()
            .enumerate()
            .map(|(position, &region)| (position, region, entries(Some(region))))
            .filter(|(_, _, inside)| inside.len() >= 2)
            .max_by_key(|&(_, region, _)| (area(region), Reverse(region)));
        let Some((position, _, inside)) = split else { break };
        let _split = regions.remove(position);
        regions.extend(inside);
    }
    regions.sort_by_key(|&region| (Reverse(area(region)), region));
    let hues: HashMap<usize, usize> =
        regions.into_iter().take(HUES).enumerate().map(|(hue, region)| (region, hue)).collect();
    let mut found: Vec<Option<(usize, u8)>> = Vec::with_capacity(placed.len());
    for (index, tile) in placed.iter_mut().enumerate() {
        let own = hues.get(&index).map(|&hue| (hue, 0_u8));
        let above = tile.parent.and_then(|parent| found.get(parent).copied().flatten());
        let inherited = above.map(|(hue, below)| (hue, below.saturating_add(1)));
        let region = own.or(inherited).filter(|_| matches!(tile.item, Item::Entry(_)));
        let beside = u8::from(!index.is_multiple_of(2));
        tile.group = region.map(|(hue, _)| hue);
        tile.shade = region.map_or(0, |(_, below)| below.saturating_mul(2).saturating_add(beside));
        found.push(region);
    }
    placed
}
