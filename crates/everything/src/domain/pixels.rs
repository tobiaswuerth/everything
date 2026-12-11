// Lengths on screen as whole points, for layouts computed in integers.

#[cfg(test)]
mod tests;

pub(crate) fn points(whole: u32) -> f32 {
    u16::try_from(whole).map_or_else(|_| f32::from(u16::MAX), f32::from)
}

// The whole points in a length, found by halving: a float becomes an integer only through `as`,
// which the lints forbid.
pub(crate) fn whole(length: f32) -> u32 {
    let (mut low, mut high) = (0_u16, u16::MAX);
    while low < high {
        let middle = high.saturating_sub(high.saturating_sub(low).div_euclid(2));
        if f32::from(middle) <= length {
            low = middle;
        } else {
            high = middle.saturating_sub(1);
        }
    }
    u32::from(low)
}
