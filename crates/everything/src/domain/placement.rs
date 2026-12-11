use serde::{Deserialize, Serialize};

#[cfg(test)]
mod tests;

const DEFAULT_SIZE: [f32; 2] = [960.0, 600.0];
// Farther than any desktop reaches; a value past it is damage, not a window.
const MAX_EXTENT: f32 = 32_000.0;
// A side shorter than this is no window anyone made on purpose.
const MIN_SIDE: f32 = 200.0;

// Where the window opens: its outer corner and inner size in points, as it was last shown normally,
// and whether it was maximized. Until it is first shown normally, Windows picks the corner.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Placement {
    height: f32,
    left: Option<f32>,
    maximized: bool,
    top: Option<f32>,
    width: f32,
}

impl Default for Placement {
    fn default() -> Self {
        let [width, height] = DEFAULT_SIZE;
        Self { height, left: None, maximized: false, top: None, width }
    }
}

impl Placement {
    pub(crate) fn corner(&self) -> Option<[f32; 2]> {
        self.left.zip(self.top).map(<[f32; 2]>::from)
    }

    // The window as it is shown now; a maximized one keeps the corner and size it had before.
    pub(crate) fn follow(&mut self, corner: [f32; 2], size: [f32; 2], maximized: bool) {
        if !maximized {
            [self.left, self.top] = corner.map(Some);
            [self.width, self.height] = size;
        }
        self.maximized = maximized;
        *self = self.normalized();
    }

    pub(crate) const fn maximized(&self) -> bool {
        self.maximized
    }

    pub(crate) fn normalized(self) -> Self {
        let [width, height] = DEFAULT_SIZE;
        let corner = self
            .corner()
            .filter(|corner| corner.iter().all(|value| value.abs() <= MAX_EXTENT))
            .map(|corner| corner.map(f32::round));
        let [left, top] = corner.map_or([None, None], |found| found.map(Some));
        Self {
            height: side(self.height, height),
            left,
            maximized: self.maximized,
            top,
            width: side(self.width, width),
        }
    }

    pub(crate) const fn size(&self) -> [f32; 2] {
        [self.width, self.height]
    }
}

const fn side(length: f32, default: f32) -> f32 {
    if length.is_finite() { length.clamp(MIN_SIDE, MAX_EXTENT).round() } else { default }
}
