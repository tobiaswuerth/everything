// Round sizes to mark a list sorted by size at: 1, 2 and 5 times a power of ten of a unit, from
// bytes through kilobytes (1024 bytes) on, each below the next unit, as the Size column shows them.

#[cfg(test)]
mod tests;

const COARSE: [u16; 3] = [1, 10, 100];
const FINE: [u16; 9] = [1, 2, 5, 10, 20, 50, 100, 200, 500];
const UNIT: u64 = 1024;

// A round size: so many of a unit, the unit counted in powers of 1024 from bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Step {
    count: u16,
    unit: u8,
}

impl Step {
    pub(crate) const fn count(self) -> u16 {
        self.count
    }

    pub(crate) const fn unit(self) -> u8 {
        self.unit
    }
}

// The largest round size up to a size, None for no bytes; coarse ones are powers of ten alone.
pub(crate) fn step(size: u64, coarse: bool) -> Option<Step> {
    let (mut whole, mut unit) = (size, 0_u8);
    while whole >= UNIT {
        whole = whole.div_euclid(UNIT);
        unit = unit.saturating_add(1);
    }
    let rounds: &[u16] = if coarse { &COARSE } else { &FINE };
    let count = rounds.iter().rev().find(|&&round| u64::from(round) <= whole)?;
    Some(Step { count: *count, unit })
}
