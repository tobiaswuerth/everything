use alloc::sync::Arc;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};

use super::jobs::Spawner;
use crate::system::remove::{Removal, Remover};
use crate::system::wake::Wake;

#[cfg(test)]
mod tests;

// How a removal went: what was asked, of how many paths, and the remover's answer.
pub(crate) type Removed = (Removal, usize, Result<(), String>);

// Deletes away from the window, which stays responsive while the shell works and shows its own
// progress; each removal reports once when it is done and wakes the window to read it, as a
// failed one changes nothing on disk that live updates would report.
#[derive(Debug)]
pub(crate) struct Removals {
    receiver: Receiver<Removed>,
    remover: Arc<dyn Remover>,
    sender: Sender<Removed>,
    spawner: Box<dyn Spawner>,
    wake: Wake,
}

impl Removals {
    pub(crate) fn finished(&self) -> Option<Removed> {
        self.receiver.try_recv().ok()
    }

    pub(crate) fn new(remover: Arc<dyn Remover>, spawner: Box<dyn Spawner>, wake: Wake) -> Self {
        let (sender, receiver) = mpsc::channel();
        Self { receiver, remover, sender, spawner, wake }
    }

    pub(crate) fn start(&self, paths: Vec<PathBuf>, how: Removal) -> Result<(), String> {
        let (remover, sender) = (Arc::clone(&self.remover), self.sender.clone());
        let wake = self.wake.clone();
        let job = move || {
            let answer = remover.remove(&paths, how).map_err(|error| error.to_string());
            let _sent = sender.send((how, paths.len(), answer));
            wake.wake();
        };
        self.spawner
            .spawn(Box::new(job))
            .map_err(|error| format!("could not start deleting: {error}"))
    }
}
