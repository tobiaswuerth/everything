use alloc::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};

use super::jobs::Spawner;
use crate::domain::footprint::Footprint;
use crate::domain::index::EntryId;
use crate::domain::snapshot::Snapshot;
use crate::system::wake::Wake;

#[cfg(test)]
mod tests;

// Which listing a footprint is of: the snapshot's generation and the search.
pub(crate) type Listing = (u64, String);

type Done = (Listing, Arc<Snapshot>, Footprint);

// A footprint, the snapshot its ids belong to, and the search it is of.
#[derive(Clone, Debug)]
pub(crate) struct Measured {
    footprint: Arc<Footprint>,
    search: String,
    snapshot: Arc<Snapshot>,
}

impl Measured {
    pub(crate) const fn footprint(&self) -> &Arc<Footprint> {
        &self.footprint
    }

    pub(crate) const fn search(&self) -> &str {
        self.search.as_str()
    }

    pub(crate) const fn snapshot(&self) -> &Arc<Snapshot> {
        &self.snapshot
    }
}

// Measures the footprint of the listed rows away from the window, so that a listing of millions
// never holds a frame, and wakes the window when it is done. One listing is measured at a time:
// one asked for meanwhile waits until it is done, and only the last one asked for is measured
// next. Until it is, the last footprint shows.
#[derive(Debug)]
pub(crate) struct Measurer {
    done: Option<(Listing, Measured)>,
    measuring: Option<Listing>,
    receiver: Receiver<Done>,
    sender: Sender<Done>,
    spawner: Box<dyn Spawner>,
    wake: Wake,
}

impl Measurer {
    // Asks for the footprint of a listing; the caller asks again on every frame, so a listing that
    // had to wait is started then.
    pub(crate) fn measure(
        &mut self,
        listing: Listing,
        snapshot: &Arc<Snapshot>,
        rows: &[EntryId],
    ) -> Result<(), String> {
        self.receive();
        let done = self.done.as_ref().map(|(done, _)| done);
        if self.measuring.is_some() || done == Some(&listing) {
            return Ok(());
        }
        let (sender, shown, listed) = (self.sender.clone(), Arc::clone(snapshot), rows.to_vec());
        let (key, wake) = (listing.clone(), self.wake.clone());
        let job = move || {
            let footprint = Footprint::of(&shown, &listed);
            let _sent = sender.send((key, shown, footprint));
            wake.wake();
        };
        self.spawner
            .spawn(Box::new(job))
            .map_err(|error| format!("could not measure the listed rows: {error}"))?;
        self.measuring = Some(listing);
        Ok(())
    }

    // The footprint last measured, if any.
    pub(crate) fn measured(&mut self) -> Option<Measured> {
        self.receive();
        self.done.as_ref().map(|(_, map)| map.clone())
    }

    pub(crate) fn new(spawner: Box<dyn Spawner>, wake: Wake) -> Self {
        let (sender, receiver) = mpsc::channel();
        Self { done: None, measuring: None, receiver, sender, spawner, wake }
    }

    // One listing is measured at a time, so what comes is the footprint of the one being measured.
    fn receive(&mut self) {
        for (listing, snapshot, footprint) in self.receiver.try_iter() {
            self.measuring = None;
            let search = listing.1.clone();
            let map = Measured { footprint: Arc::new(footprint), search, snapshot };
            self.done = Some((listing, map));
        }
    }
}
