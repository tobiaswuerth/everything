use alloc::collections::BTreeSet;
use core::cmp::Reverse;
use core::iter;

use super::lens::Lens;

#[cfg(test)]
mod tests;

// A label beside a sorted list: where on the strip its row is seen, its level of detail (0 the
// coarsest), the row its label begins at, the label, and where the label's top is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Mark {
    at: u32,
    level: u8,
    row: usize,
    text: String,
    top: u32,
}

impl Mark {
    pub(crate) const fn at(&self) -> u32 {
        self.at
    }

    pub(crate) const fn level(&self) -> u8 {
        self.level
    }

    pub(crate) const fn row(&self) -> usize {
        self.row
    }

    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    pub(crate) const fn top(&self) -> u32 {
        self.top
    }
}

// A sorted list of rows, labelled level by level, beside a strip seen through a lens.
struct Strip<'label, F> {
    label: &'label F,
    lens: Lens,
    rows: usize,
    spacing: u32,
}

impl<F> Strip<'_, F>
where
    F: Fn(usize, u8) -> String,
{
    fn at(&self, row: usize) -> u32 {
        seen_row(self.lens, self.rows, row)
    }

    // The first row after `after`, up to `last`, whose label at the level passes the test, the
    // test failing up to some row and passing from there on.
    fn first(
        &self,
        (after, last): (usize, usize),
        level: u8,
        test: impl Fn(&str) -> bool,
    ) -> usize {
        let (mut low, mut high) = (after.saturating_add(1), last);
        while low < high {
            let middle = low.saturating_add(high.saturating_sub(low).div_euclid(2));
            if test(&(self.label)(middle, level)) {
                high = middle;
            } else {
                low = middle.saturating_add(1);
            }
        }
        low
    }

    // Where a label seen at a place can go among those placed: centred on its place, or moved by
    // up to half its height to clear the labels in the way, kept within the strip.
    fn room(&self, placed: &[Mark], at: u32) -> Option<u32> {
        let half = self.spacing.div_euclid(2);
        let last = self.lens.length().saturating_sub(self.spacing);
        let ideal = at.saturating_sub(half).min(last);
        let clear = |top: u32| placed.iter().all(|mark| mark.top.abs_diff(top) >= self.spacing);
        let below = placed.iter().map(|mark| mark.top.saturating_add(self.spacing));
        let above = placed.iter().filter_map(|mark| mark.top.checked_sub(self.spacing));
        let mut tops: Vec<u32> = iter::once(ideal).chain(below).chain(above).collect();
        tops.retain(|&top| top.abs_diff(ideal) <= half && top <= last);
        tops.sort_by_key(|&top| (top.abs_diff(ideal), top));
        tops.into_iter().find(|&top| clear(top))
    }

    // Where each label of a level begins: rows read at every half label height of the strip, and
    // where two reads differ, the first row of the label after the earlier and of the later one.
    fn starts(&self, level: u8) -> Vec<(usize, String)> {
        let label = |row: usize| (self.label)(row, level);
        let (mut before, mut text) = (0, label(0));
        let mut found = vec![(before, text.clone())];
        let step = usize::try_from(self.spacing.div_euclid(2).max(1)).unwrap_or(1);
        let length = self.lens.length();
        let reads = (0..=length).step_by(step).skip(1).chain([length]);
        for row in reads.map(|seen| row_seen(self.lens, self.rows, seen)) {
            if row <= before {
                continue;
            }
            let read = label(row);
            if read != text {
                let next = self.first((before, row), level, |other| other != text);
                let next_text = label(next);
                if next_text == read {
                    found.push((next, next_text));
                } else {
                    let own = self.first((next, row), level, |other| other == read);
                    found.push((next, next_text));
                    found.push((own, read.clone()));
                }
            }
            (before, text) = (row, read);
        }
        found
    }
}

// The marks of a strip beside a sorted list, seen through a lens: for each level of detail, from the
// coarsest, each row a new label begins at, the labels of more rows first, placed where its label,
// `spacing` points high, overlaps none placed before. A finer mark where a coarser one begins is left out, and so is an empty label.
// Each level reads the list twice per half label height, and where a label changes, as often again
// as halving that stretch takes, so marking costs the same for a list of any length.
pub(crate) fn marks<F>(rows: usize, (lens, spacing): (Lens, u32), levels: u8, label: F) -> Vec<Mark>
where
    F: Fn(usize, u8) -> String,
{
    if rows == 0 || spacing == 0 || lens.length() < spacing {
        return Vec::new();
    }
    let strip = Strip { label: &label, lens, rows, spacing };
    let mut placed: Vec<Mark> = Vec::new();
    let mut coarser: BTreeSet<usize> = BTreeSet::new();
    for level in 0..levels {
        let starts = strip.starts(level);
        let ends = starts.iter().skip(1).map(|&(row, _)| row).chain([rows]);
        let mut largest: Vec<(usize, &(usize, String))> =
            ends.zip(&starts).map(|(end, start)| (end.saturating_sub(start.0), start)).collect();
        largest.sort_by_key(|&(length, &(row, _))| (Reverse(length), row));
        for (_, (row, text)) in largest {
            let at = strip.at(*row);
            let room = strip.room(&placed, at);
            if let Some(top) = room.filter(|_| !text.is_empty() && !coarser.contains(row)) {
                placed.push(Mark { at, level, row: *row, text: text.clone(), top });
            }
        }
        coarser.extend(starts.into_iter().map(|(row, _)| row));
    }
    placed.sort_by_key(|mark| (mark.top, mark.level));
    placed
}

// The row of a list of `rows` rows seen at a place on a strip through a lens: the last for a place
// at or past the end.
pub(crate) fn row_seen(lens: Lens, rows: usize, seen: u32) -> usize {
    let place = u128::from(lens.place(seen));
    let all = u128::try_from(rows).unwrap_or(u128::MAX);
    let length = u128::from(lens.length()).max(1);
    usize::try_from(place.saturating_mul(all).div_euclid(length))
        .unwrap_or(usize::MAX)
        .min(rows.saturating_sub(1))
}

// Where a row of a list of `rows` rows is seen on a strip through a lens.
pub(crate) fn seen_row(lens: Lens, rows: usize, row: usize) -> u32 {
    let length = u128::from(lens.length());
    let all = u128::try_from(rows).unwrap_or(u128::MAX).max(1);
    let place = u128::try_from(row).unwrap_or(u128::MAX).saturating_mul(length).div_euclid(all);
    lens.seen(u32::try_from(place).unwrap_or(u32::MAX))
}
