use alloc::sync::Arc;
use core::fmt;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::io;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};

use super::wake::Wake;
use super::win32::{self, Event};

#[cfg(test)]
mod tests;

// How long a second start waits for the running app to answer.
pub(crate) const PATIENCE: Duration = Duration::from_secs(2);
// The listener also wakes when it is stopped; this only bounds each wait.
const LISTENING: Duration = Duration::from_secs(10);

pub(crate) trait Summons: fmt::Debug {
    // Whether a second start asked for the window since the last call.
    fn asked(&self) -> bool;
}

// The claim of the app that runs for a data folder.
#[derive(Debug)]
pub(crate) struct Instance {
    answered: Event,
    asked: Event,
}

// Forwards the asks of second starts to the window and answers them.
#[derive(Debug)]
pub(crate) struct Listener {
    asked: Receiver<()>,
    running: Arc<AtomicBool>,
    stop: Event,
    thread: Option<JoinHandle<()>>,
}

impl Listener {
    pub(crate) fn start(instance: Instance, wake: Wake) -> io::Result<Self> {
        let (sender, asked) = mpsc::channel();
        let running = Arc::new(AtomicBool::new(true));
        let stop = instance.asked.try_clone()?;
        let listening = Arc::clone(&running);
        let body = move || listen(&instance, &listening, &sender, &wake);
        let thread = thread::Builder::new().name("summons".to_owned()).spawn(body)?;
        Ok(Self { asked, running, stop, thread: Some(thread) })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Release);
        self.stop.set();
        let _ended = self.thread.take().map(JoinHandle::join);
    }
}

impl Summons for Listener {
    fn asked(&self) -> bool {
        self.asked.try_iter().count() > 0
    }
}

fn checking(error: &io::Error) -> String {
    format!("could not check for a running everything: {error}")
}

// Waits before it looks whether to stop: stopping sets the event, so the wait always ends then.
fn listen(instance: &Instance, listening: &AtomicBool, sender: &Sender<()>, wake: &Wake) {
    loop {
        let woken = instance.asked.wait(LISTENING);
        let running = listening.load(Ordering::Acquire);
        if woken && running && sender.send(()).is_ok() {
            instance.answered.set();
            wake.wake();
        }
        if !running {
            return;
        }
    }
}

// Claims the data folder for this app. A second start that should show the window asks the
// running app to and leaves; one that gets no answer, from an app that is just quitting, claims
// the folder once more.
pub(crate) fn claim(
    name: &str,
    summon: bool,
    patience: Duration,
) -> Result<Option<Instance>, String> {
    let named =
        |part: &str| Event::named(&format!("{name}-{part}")).map_err(|error| checking(&error));
    for _attempt in 0..2_u8 {
        let (asked, existed) = named("asked")?;
        let (answered, _) = named("answered")?;
        if !existed {
            return Ok(Some(Instance { answered, asked }));
        }
        if !summon {
            return Ok(None);
        }
        win32::lend_foreground();
        asked.set();
        if answered.wait(patience) {
            return Ok(None);
        }
    }
    Err("everything already runs for this data folder but does not answer; end it and start again"
        .to_owned())
}

// Named by the data folder's identity, so that every spelling of its path gets the same name.
pub(crate) fn name_for(dir: &Path) -> Result<String, String> {
    let (volume, file) = win32::identity(dir).map_err(|error| checking(&error))?;
    Ok(format!(r"Local\everything-index-{volume:016x}-{file:032x}"))
}
