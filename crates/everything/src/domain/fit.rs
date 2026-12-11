// Spreading a width over columns.

#[cfg(test)]
mod tests;

// A free column's share of the room left: whole points, and whether a fraction was cut off.
struct Share {
    cut: bool,
    whole: u64,
}

// Column widths that fill the room in proportion to the widths given, each within the bounds; with
// too little room, each is as narrow as allowed and the last ones are cut off. Columns whose share
// falls outside the bounds are fixed at the bound, and the others share what is left.
pub(crate) fn fitted(widths: &[u32], room: u32, bounds: (u32, u32)) -> Vec<u32> {
    let count = u32::try_from(widths.len()).unwrap_or(u32::MAX);
    let filled = room.max(bounds.0.saturating_mul(count)).min(bounds.1.saturating_mul(count));
    let even = widths.iter().all(|&width| width == 0);
    let weights: Vec<u64> =
        widths.iter().map(|&width| if even { 1 } else { u64::from(width) }).collect();
    let mut fixed = vec![None; weights.len()];
    while pin(&weights, &mut fixed, filled, bounds) {}
    spread(&weights, &fixed, filled)
}

// Fixes at its bound each free column whose share falls outside the bounds; whether any was.
fn pin(weights: &[u64], fixed: &mut [Option<u32>], room: u32, (least, most): (u32, u32)) -> bool {
    let shares = shares(weights, fixed, room);
    let mut pinned = false;
    for (slot, share) in fixed.iter_mut().zip(shares) {
        let bound = share.and_then(|found| {
            let below = found.whole < u64::from(least);
            let above =
                found.whole > u64::from(most) || (found.whole == u64::from(most) && found.cut);
            if below { Some(least) } else { above.then_some(most) }
        });
        if bound.is_some() {
            *slot = bound;
            pinned = true;
        }
    }
    pinned
}

// The share of each free column, None for fixed ones.
fn shares(weights: &[u64], fixed: &[Option<u32>], room: u32) -> Vec<Option<Share>> {
    let taken = fixed.iter().flatten().fold(0_u32, |total, &width| total.saturating_add(width));
    let left = u64::from(room.saturating_sub(taken));
    let free = weights.iter().zip(fixed).filter(|(_, slot)| slot.is_none());
    let weight = free.fold(0_u64, |total, (&each, _)| total.saturating_add(each)).max(1);
    let share = |each: u64| {
        let scaled = each.saturating_mul(left);
        Share {
            cut: scaled.checked_rem(weight).is_some_and(|rest| rest != 0),
            whole: scaled.div_euclid(weight),
        }
    };
    weights.iter().zip(fixed).map(|(&each, slot)| slot.is_none().then(|| share(each))).collect()
}

// The widths: fixed ones as fixed, free ones as their whole shares, and the points the cut
// fractions add up to, one each to the first free columns that lost a fraction.
fn spread(weights: &[u64], fixed: &[Option<u32>], room: u32) -> Vec<u32> {
    let shares = shares(weights, fixed, room);
    let mut widths: Vec<u32> = fixed
        .iter()
        .zip(&shares)
        .map(|(slot, share)| {
            let whole = share.as_ref().map_or(0, |found| found.whole);
            slot.unwrap_or_else(|| u32::try_from(whole).unwrap_or(u32::MAX))
        })
        .collect();
    let used = widths.iter().fold(0_u32, |total, &width| total.saturating_add(width));
    let mut rest = room.saturating_sub(used);
    for (width, share) in widths.iter_mut().zip(&shares) {
        if rest > 0 && share.as_ref().is_some_and(|found| found.cut) {
            *width = width.saturating_add(1);
            rest = rest.saturating_sub(1);
        }
    }
    widths
}
