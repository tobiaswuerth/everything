use core::cell::RefCell;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process;
use std::sync::mpsc;
use std::thread;

use super::{
    Ask, Dialog, Instance, Listener, Next, PATIENCE, RUNNING, Summons as _, TITLE, UNREACHABLE,
    listen, name_for, settle,
};
use crate::system::wake::Wake;
use crate::system::win32::{Event, Press, press};

const SOON: Duration = Duration::from_millis(100);
const LONG: Duration = Duration::from_secs(5);

// Answers every question alike, or cannot show any, and remembers them.
#[derive(Debug)]
struct Answers {
    asked: RefCell<Vec<String>>,
    shown: bool,
    yes: bool,
}

impl Answers {
    fn asked(&self) -> Vec<String> {
        self.asked.borrow().clone()
    }

    const fn new(yes: bool) -> Self {
        Self { asked: RefCell::new(Vec::new()), shown: true, yes }
    }

    const fn unshown() -> Self {
        Self { asked: RefCell::new(Vec::new()), shown: false, yes: false }
    }
}

impl Ask for Answers {
    fn ask(&self, question: &str) -> io::Result<bool> {
        self.asked.borrow_mut().push(question.to_owned());
        if self.shown { Ok(self.yes) } else { Err(io::Error::other("no desktop")) }
    }
}

fn unique(tag: &str) -> String {
    format!(r"Local\everything-test-{}-{tag}", process::id())
}

fn holding(next: Next) -> Option<Instance> {
    match next {
        Next::Run(held) => held,
        Next::Leave => None,
    }
}

fn first(name: &str) -> Instance {
    holding(settle(name, true, &Answers::new(false), SOON).expect("checked")).expect("the first")
}

#[test]
fn a_second_start_that_cannot_ask_ends_with_why() {
    let name = unique("unshown");
    let held = first(&name);
    let unshown = Answers::unshown();
    let outcome = settle(&name, true, &unshown, SOON).map(drop);
    let why = "could not ask whether to start a second everything: no desktop";
    assert_eq!(outcome, Err(why.to_owned()));
    assert_eq!(unshown.asked(), [RUNNING]);
    drop(held);
}

#[test]
fn the_first_start_holds_the_folder_and_a_quiet_second_start_leaves_without_asking() {
    let name = unique("quiet");
    let held = first(&name);
    let never = Answers::new(true);
    assert!(matches!(settle(&name, false, &never, SOON).expect("checked"), Next::Leave));
    assert_eq!(never.asked(), Vec::<String>::new());
    drop(held);
    let again = settle(&name, false, &never, SOON).expect("checked");
    assert!(holding(again).is_some(), "free once the first ends");
}

#[test]
fn a_second_start_told_no_shows_the_running_window_once() {
    let name = unique("shown");
    let (bell, woken) = mpsc::channel();
    let wake = Wake::new(move || {
        let _sent = bell.send(());
    });
    let listener = Listener::start(Some(first(&name)), wake).expect("listening");
    assert!(!listener.asked());
    let no = Answers::new(false);
    assert!(matches!(settle(&name, true, &no, PATIENCE).expect("answered"), Next::Leave));
    assert_eq!(no.asked(), [RUNNING]);
    woken.recv_timeout(LONG).expect("the window was woken");
    assert!(listener.asked());
    assert!(!listener.asked(), "asked once");
}

#[test]
fn a_second_start_told_yes_runs_beside_the_first_without_its_claim() {
    let name = unique("beside");
    let (bell, woken) = mpsc::channel();
    let wake = Wake::new(move || {
        let _sent = bell.send(());
    });
    let listener = Listener::start(Some(first(&name)), wake).expect("listening");
    let yes = Answers::new(true);
    let second = settle(&name, true, &yes, SOON).expect("checked");
    assert!(matches!(second, Next::Run(None)), "{second:?}");
    assert_eq!(yes.asked(), [RUNNING]);
    assert!(woken.recv_timeout(SOON).is_err(), "the first is not asked for its window");
    let beside = Listener::start(holding(second), Wake::new(|| {})).expect("without a claim");
    assert!(!beside.asked());
    drop(listener);
    let again = settle(&name, false, &yes, SOON).expect("checked");
    assert!(holding(again).is_some(), "the second never held the folder");
}

#[test]
fn a_start_left_unanswered_by_an_app_that_ends_takes_its_place() {
    let name = unique("ends");
    let quitting = first(&name);
    let ended = thread::spawn(move || {
        let asked = quitting.asked.wait(LONG);
        drop(quitting);
        asked
    });
    let taken = settle(&name, true, &Answers::new(false), PATIENCE).expect("checked");
    assert!(holding(taken).is_some());
    assert!(ended.join().expect("ended"), "the ask arrived");
}

#[test]
fn a_running_app_that_never_answers_is_reported() {
    let name = unique("silent");
    let _silent = first(&name);
    let error = settle(&name, true, &Answers::new(false), SOON).expect_err("no answer");
    assert!(error.contains("does not answer"), "{error}");
    let nowhere = settle(r"Nowhere\everything", true, &Answers::new(false), SOON);
    let refused = nowhere.expect_err("no such namespace");
    assert!(refused.starts_with("could not check for a running everything: "), "{refused}");
}

#[test]
fn an_app_this_start_cannot_reach_is_asked_about_and_never_summoned() {
    let name = unique("unreachable");
    let _guarded = Event::denying(&format!("{name}-asked")).expect("made");
    let quiet = Answers::new(true);
    assert!(matches!(settle(&name, false, &quiet, SOON).expect("checked"), Next::Leave));
    assert_eq!(quiet.asked(), Vec::<String>::new());
    for yes in [true, false] {
        let answers = Answers::new(yes);
        let next = settle(&name, true, &answers, SOON).expect("checked");
        assert_eq!(matches!(next, Next::Run(None)), yes, "{next:?}");
        assert_eq!(answers.asked(), [UNREACHABLE]);
    }
}

#[test]
fn the_question_is_asked_in_a_message_box() {
    let asking = thread::spawn(|| Dialog.ask(RUNNING));
    let shown = press(TITLE, Press::Yes, LONG).map(|(text, _)| text);
    assert_eq!(shown.as_deref(), Some(RUNNING.trim_end()));
    assert!(asking.join().expect("answered").expect("shown"));
}

#[test]
fn every_spelling_of_a_data_folder_gets_the_same_name() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let folder = dir.path().join("everything-index");
    let other = dir.path().join("other");
    for made in [&folder, &other] {
        fs::create_dir_all(made).expect("made");
    }
    let name = name_for(&folder).expect("named");
    assert!(name.starts_with(r"Local\everything-index-"), "{name}");
    let slashed = PathBuf::from(folder.display().to_string().replace('\\', "/"));
    for spelling in [folder.join("."), slashed, other.join("..").join("everything-index")] {
        assert_eq!(name_for(&spelling).as_ref(), Ok(&name), "{}", spelling.display());
    }
    assert_ne!(name_for(&other).as_ref(), Ok(&name));
    let missing = name_for(&dir.path().join("missing")).expect_err("no such folder");
    assert!(missing.starts_with("could not check for a running everything: "), "{missing}");
}

#[test]
fn a_stopped_listener_ends_at_once_without_answering() {
    let name = unique("stopped");
    let listener = Listener::start(Some(first(&name)), Wake::new(|| {})).expect("listening");
    drop(listener);
    let again = settle(&name, false, &Answers::new(false), SOON).expect("checked");
    assert!(holding(again).is_some(), "nothing holds the folder");
}

#[test]
fn an_app_whose_answer_event_this_start_cannot_open_is_asked_about_too() {
    let name = unique("unreachable-answer");
    let _guarded = Event::denying(&format!("{name}-answered")).expect("made");
    let answers = Answers::new(false);
    let next = settle(&name, true, &answers, SOON).expect("checked");
    assert!(matches!(next, Next::Leave), "{next:?}");
    assert_eq!(answers.asked(), [UNREACHABLE]);
}

#[test]
fn a_listener_that_is_not_asked_wakes_nobody_and_ends_when_stopped() {
    let held = first(&unique("unasked"));
    let (sender, asked) = mpsc::channel();
    let (bell, woken) = mpsc::channel();
    let wake = Wake::new(move || {
        let _sent = bell.send(());
    });
    let running = AtomicBool::new(true);
    thread::scope(|scope| {
        let listening =
            scope.spawn(|| listen(&held, &running, &sender, &wake, Duration::from_millis(20)));
        assert!(woken.recv_timeout(Duration::from_millis(150)).is_err(), "nobody asked");
        running.store(false, Ordering::Release);
        listening.join().expect("ends once stopped");
    });
    assert!(asked.try_recv().is_err());
}
