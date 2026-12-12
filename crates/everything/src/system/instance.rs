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
const RUNNING: &str = "everything already runs for this data folder.\n\nStart a second everything anyway? No shows the one that runs.";
const SILENT: &str =
    "everything already runs for this data folder but does not answer; end it and start again";
const TITLE: &str = "everything";
const UNREACHABLE: &str = "everything already runs for this data folder, but this start cannot reach it, probably because one of the two runs as administrator.\n\nStart a second everything anyway?";

// Asks the user a question with the answers Yes and No.
pub(crate) trait Ask: fmt::Debug {
    fn ask(&self, question: &str) -> io::Result<bool>;
}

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

// What a start finds for its data folder.
#[derive(Debug)]
enum Claim {
    Held(Instance),
    Running(Running),
    // An app that this start may not reach runs for the folder, such as one started as
    // administrator.
    Unreachable,
}

// Asks in a message box, as a start that has no window yet must.
#[derive(Debug)]
pub(crate) struct Dialog;

// What a start does about its data folder: run the app, holding the folder or beside the app that
// holds it, or leave the folder to that app.
#[derive(Debug)]
pub(crate) enum Next {
    Leave,
    Run(Option<Instance>),
}

// The app that runs for a data folder, as a second start sees it.
#[derive(Debug)]
struct Running {
    answered: Event,
    asked: Event,
}

impl Ask for Dialog {
    fn ask(&self, question: &str) -> io::Result<bool> {
        win32::ask(TITLE, question)
    }
}

impl Running {
    // Asks the app for its window; false when it does not answer in time, as one that is quitting.
    fn summon(&self, patience: Duration) -> bool {
        win32::lend_foreground();
        self.asked.set();
        self.answered.wait(patience)
    }
}

// Forwards the asks of second starts to the window and answers them.
#[derive(Debug)]
pub(crate) struct Listener {
    asked: Receiver<()>,
    held: Option<Arc<Instance>>,
    running: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Listener {
    // A second app that runs beside the one holding the folder is never asked.
    pub(crate) fn start(instance: Option<Instance>, wake: Wake) -> io::Result<Self> {
        let (sender, asked) = mpsc::channel();
        let running = Arc::new(AtomicBool::new(true));
        let Some(held) = instance else {
            return Ok(Self { asked, held: None, running, thread: None });
        };
        let (listening, shared) = (Arc::clone(&running), Arc::new(held));
        let listened = Arc::clone(&shared);
        let body = move || listen(&listened, &listening, &sender, &wake, LISTENING);
        let thread = thread::Builder::new().name("summons".to_owned()).spawn(body)?;
        Ok(Self { asked, held: Some(shared), running, thread: Some(thread) })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Release);
        if let Some(held) = &self.held {
            held.asked.set();
        }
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
fn listen(
    instance: &Instance,
    listening: &AtomicBool,
    sender: &Sender<()>,
    wake: &Wake,
    patience: Duration,
) {
    loop {
        let woken = instance.asked.wait(patience);
        let running = listening.load(Ordering::Acquire);
        if woken && running {
            // The receiver is held by the listener, which joins this thread before it drops.
            let _sent: Option<()> = sender.send(()).ok();
            instance.answered.set();
            wake.wake();
        }
        if !running {
            return;
        }
    }
}

fn claim(name: &str) -> Result<Claim, String> {
    let named = |part: &str| Event::named(&format!("{name}-{part}"));
    let opened =
        named("asked").and_then(|(asked, existed)| Ok((asked, existed, named("answered")?.0)));
    match opened {
        Ok((asked, false, answered)) => Ok(Claim::Held(Instance { answered, asked })),
        Ok((asked, true, answered)) => Ok(Claim::Running(Running { answered, asked })),
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => Ok(Claim::Unreachable),
        Err(error) => Err(checking(&error)),
    }
}

const fn answered(yes: bool) -> Next {
    if yes { Next::Run(None) } else { Next::Leave }
}

fn asked(ask: &dyn Ask, question: &str) -> Result<bool, String> {
    ask.ask(question)
        .map_err(|error| format!("could not ask whether to start a second everything: {error}"))
}

// What a start does about its claim; nothing yet when the app that runs does not answer.
fn decided(
    claimed: Claim,
    unanswered: bool,
    summon: bool,
    ask: &dyn Ask,
    patience: Duration,
) -> Option<Result<Next, String>> {
    match claimed {
        Claim::Held(held) => Some(Ok(Next::Run(Some(held)))),
        Claim::Running(_) | Claim::Unreachable if unanswered => Some(Err(SILENT.to_owned())),
        Claim::Running(_) | Claim::Unreachable if !summon => Some(Ok(Next::Leave)),
        Claim::Unreachable => Some(asked(ask, UNREACHABLE).map(answered)),
        Claim::Running(running) => match asked(ask, RUNNING) {
            Ok(true) => Some(Ok(Next::Run(None))),
            Ok(false) => running.summon(patience).then_some(Ok(Next::Leave)),
            Err(error) => Some(Err(error)),
        },
    }
}

// One app runs for a data folder. A start that should show the window asks the user before it
// starts a second app beside one that runs, and otherwise asks that app for its window; a start
// in the background, minimized or hidden leaves quietly. An app that does not answer, as one that
// is just quitting, leaves the folder to this start, which claims it again once.
pub(crate) fn settle(
    name: &str,
    summon: bool,
    ask: &dyn Ask,
    patience: Duration,
) -> Result<Next, String> {
    let mut unanswered = false;
    loop {
        if let Some(done) = decided(claim(name)?, unanswered, summon, ask, patience) {
            return done;
        }
        unanswered = true;
    }
}

// Named by the data folder's identity, so that every spelling of its path gets the same name.
pub(crate) fn name_for(dir: &Path) -> Result<String, String> {
    let (volume, file) = win32::identity(dir).map_err(|error| checking(&error))?;
    Ok(format!(r"Local\everything-index-{volume:016x}-{file:032x}"))
}
