use alloc::sync::Arc;
use core::fmt;
use core::sync::atomic::{AtomicBool, Ordering};

#[cfg(test)]
mod tests;

#[derive(Clone)]
pub(crate) struct Wake(Arc<dyn Fn() + Send + Sync>);

impl Wake {
    pub(crate) fn new<F>(wake: F) -> Self
    where
        F: Fn() + Send + Sync + 'static,
    {
        Self(Arc::new(wake))
    }

    pub(crate) fn wake(&self) {
        (self.0)();
    }
}

impl fmt::Debug for Wake {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Wake")
    }
}

// Wakes once for a burst: ringing again does nothing until whoever was woken answers, so a storm
// of events costs one wake-up instead of one each.
#[derive(Debug)]
pub(crate) struct Doorbell {
    armed: AtomicBool,
    wake: Wake,
}

impl Doorbell {
    pub(crate) fn answer(&self) {
        self.armed.store(true, Ordering::Release);
    }

    pub(crate) const fn new(wake: Wake) -> Self {
        Self { armed: AtomicBool::new(true), wake }
    }

    pub(crate) fn ring(&self) {
        if self.armed.swap(false, Ordering::AcqRel) {
            self.wake.wake();
        }
    }
}
