use core::fmt;
use core::time::Duration;
use std::time::Instant;

#[cfg(test)]
mod tests;

pub(crate) trait Clock: fmt::Debug + Send + Sync {
    fn now(&self) -> Duration;
}

// Time since the app started: the window's own input time stands still while it is minimized or
// hidden, because the window then runs its logic without a frame.
#[derive(Debug)]
pub(crate) struct MonotonicClock(Instant);

impl MonotonicClock {
    pub(crate) fn new() -> Self {
        Self(Instant::now())
    }
}

impl Clock for MonotonicClock {
    fn now(&self) -> Duration {
        self.0.elapsed()
    }
}
