// A fisheye lens over a strip of points (Sarkar and Brown, "Graphical fisheye views", 1994): around
// its focus, places spread apart; towards the ends they crowd together; the ends stay where they
// are. Without a focus it shows the strip as it is.

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Lens {
    // How much nearer the focus a place is magnified: there, one point becomes this many plus one.
    distortion: u64,
    focus: u64,
    length: u64,
}

impl Lens {
    pub(crate) fn flat(length: u32) -> Self {
        Self::focused(length, 0, 0)
    }

    pub(crate) fn focused(length: u32, focus: u32, distortion: u32) -> Self {
        let end = u64::from(length);
        Self { distortion: u64::from(distortion), focus: u64::from(focus).min(end), length: end }
    }

    pub(crate) fn length(self) -> u32 {
        u32::try_from(self.length).unwrap_or(u32::MAX)
    }

    // Where on the strip a place seen through the lens lies, rounded down: `seen`'s inverse.
    pub(crate) fn place(self, seen: u32) -> u32 {
        self.through(seen, unbend)
    }

    // Where a place on the strip is seen through the lens, rounded down.
    pub(crate) fn seen(self, place: u32) -> u32 {
        self.through(place, bend)
    }

    // A place moved by a bend of its distance from the focus, within the span on its side; rounded
    // down after the focus and, as its distance before the focus is rounded up, before it too.
    fn through(self, given: u32, bent: fn(u64, u64, u64) -> (u64, u64)) -> u32 {
        let at = u64::from(given).min(self.length);
        let moved = if at >= self.focus {
            let after = self.length.saturating_sub(self.focus);
            let (num, den) = bent(at.saturating_sub(self.focus), after, self.distortion);
            self.focus.saturating_add(num.checked_div(den).unwrap_or_default())
        } else {
            let (num, den) = bent(self.focus.saturating_sub(at), self.focus, self.distortion);
            self.focus.saturating_sub(num.div_ceil(den.max(1)))
        };
        u32::try_from(moved).unwrap_or(u32::MAX)
    }
}

// How far from the focus a distance within a span is seen: (d + 1) x / (d x + 1) of the span, for
// x the distance's share of it, as a fraction.
const fn bend(distance: u64, span: u64, distortion: u64) -> (u64, u64) {
    let num = distortion.saturating_add(1).saturating_mul(distance).saturating_mul(span);
    (num, distortion.saturating_mul(distance).saturating_add(span))
}

// The distance from the focus that is seen this far from it: `bend`'s inverse, as a fraction.
const fn unbend(seen: u64, span: u64, distortion: u64) -> (u64, u64) {
    let whole = distortion.saturating_add(1).saturating_mul(span);
    (seen.saturating_mul(span), whole.saturating_sub(distortion.saturating_mul(seen)))
}
