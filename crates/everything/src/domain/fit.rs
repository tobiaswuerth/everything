// Spreading a width over columns.

#[cfg(test)]
mod tests;

// The finest step of the level the widths are spread at: a step grows any width by less than a
// point, as no width reaches it.
const SCALE: u128 = 1 << 32;

// Column widths that fill the room in proportion to the widths given, each within the bounds; with
// too little room, each is as narrow as allowed and the last ones are cut off. Each column is its
// width times a level, held within the bounds, at the highest level that fits the room; the points
// rounding leaves over go one each to the first columns that grow at the next step.
pub(crate) fn fitted(widths: &[u32], room: u32, (least, most): (u32, u32)) -> Vec<u32> {
    let count = u32::try_from(widths.len()).unwrap_or(u32::MAX);
    let filled = room.max(least.saturating_mul(count)).min(most.saturating_mul(count));
    let weights: Vec<u128> = widths.iter().map(|&width| u128::from(width.max(1))).collect();
    let at = |level: u128| -> Vec<u32> {
        let held = |weight: u128| {
            let whole = weight.saturating_mul(level).div_euclid(SCALE);
            u32::try_from(whole).unwrap_or(u32::MAX).clamp(least, most.max(least))
        };
        weights.iter().map(|&weight| held(weight)).collect()
    };
    let (mut low, mut high) = (0_u128, u128::from(most).saturating_add(1).saturating_mul(SCALE));
    while low < high {
        let middle = low.saturating_add(high.saturating_sub(low).saturating_add(1).div_euclid(2));
        if total(&at(middle)) <= u64::from(filled) {
            low = middle;
        } else {
            high = middle.saturating_sub(1);
        }
    }
    let mut found = at(low);
    let mut rest = u64::from(filled).saturating_sub(total(&found));
    for (width, grown) in found.iter_mut().zip(at(low.saturating_add(1))) {
        if rest > 0 && grown > *width {
            *width = width.saturating_add(1);
            rest = rest.saturating_sub(1);
        }
    }
    found
}

// Column widths, each with whether it is locked, cut down to the room: as they are where they fit;
// otherwise the unlocked columns give way first, the last first, each down to the least, and then
// the locked ones, all alike in proportion to their widths, so that the columns end where the room
// does. Where even the least is too wide, the last columns step out, all but the first.
pub(crate) fn trimmed(columns: &[(u32, bool)], room: u32, least: u32) -> Vec<u32> {
    let floors = columns.iter().scan(0_u64, |sum, &(width, _)| {
        *sum = sum.saturating_add(u64::from(width.min(least)));
        Some(*sum)
    });
    let fitting = floors.take_while(|&floor| floor <= u64::from(room)).count().max(1);
    let kept = columns.get(..fitting).unwrap_or(columns);
    let mut cut: Vec<u32> = kept.iter().map(|&(width, _)| width).collect();
    let mut over = total(&cut).saturating_sub(u64::from(room));
    for (width, _) in cut.iter_mut().zip(kept).rev().filter(|&(_, &(_, locked))| !locked) {
        let spare = u64::from(width.saturating_sub(least)).min(over);
        *width = width.saturating_sub(u32::try_from(spare).unwrap_or(u32::MAX));
        over = over.saturating_sub(spare);
    }
    // The locked columns wider than the least share what is still too much.
    let mut shrinking: Vec<&mut u32> = cut
        .iter_mut()
        .zip(kept)
        .filter_map(|(width, &(_, locked))| (locked && *width > least).then_some(width))
        .collect();
    let widths: Vec<u32> = shrinking.iter().map(|width| **width).collect();
    let left = total(&widths).saturating_sub(over);
    let shared = fitted(&widths, u32::try_from(left).unwrap_or(u32::MAX), (least, u32::MAX));
    for (width, share) in shrinking.iter_mut().zip(shared) {
        **width = share;
    }
    cut
}

fn total(widths: &[u32]) -> u64 {
    widths.iter().fold(0_u64, |sum, &width| sum.saturating_add(u64::from(width)))
}
