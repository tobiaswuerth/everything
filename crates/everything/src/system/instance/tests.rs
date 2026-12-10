use core::time::Duration;
use std::fs;
use std::path::PathBuf;
use std::process;
use std::sync::mpsc;
use std::thread;

use super::{Listener, PATIENCE, Summons as _, claim, name_for};
use crate::system::wake::Wake;

const SOON: Duration = Duration::from_millis(100);
const LONG: Duration = Duration::from_secs(5);

fn unique(tag: &str) -> String {
    format!(r"Local\everything-test-{}-{tag}", process::id())
}

#[test]
fn the_first_start_claims_the_folder_and_a_quiet_second_start_leaves_it() {
    let name = unique("quiet");
    let first = claim(&name, false, SOON).expect("checked");
    assert!(first.is_some());
    assert!(claim(&name, false, SOON).expect("checked").is_none());
    drop(first);
    assert!(claim(&name, false, SOON).expect("checked").is_some(), "free once the first ends");
}

#[test]
fn a_second_start_is_answered_and_the_window_is_asked_for_once() {
    let name = unique("answered");
    let instance = claim(&name, true, SOON).expect("checked").expect("first");
    let (bell, woken) = mpsc::channel();
    let wake = Wake::new(move || {
        let _sent = bell.send(());
    });
    let listener = Listener::start(instance, wake).expect("listening");
    assert!(!listener.asked());
    assert!(claim(&name, true, PATIENCE).expect("answered").is_none());
    woken.recv_timeout(LONG).expect("the window was woken");
    assert!(listener.asked());
    assert!(!listener.asked(), "asked once");
}

#[test]
fn a_start_left_unanswered_by_an_app_that_ends_takes_its_place() {
    let name = unique("ends");
    let quitting = claim(&name, true, SOON).expect("checked").expect("first");
    let ended = thread::spawn(move || {
        let asked = quitting.asked.wait(LONG);
        drop(quitting);
        asked
    });
    assert!(claim(&name, true, PATIENCE).expect("checked").is_some());
    assert!(ended.join().expect("ended"), "the ask arrived");
}

#[test]
fn a_running_app_that_never_answers_is_reported() {
    let name = unique("silent");
    let _silent = claim(&name, true, SOON).expect("checked").expect("first");
    let error = claim(&name, true, SOON).expect_err("no answer");
    assert!(error.contains("does not answer"), "{error}");
    let refused = claim(r"Nowhere\everything", true, SOON).expect_err("no such namespace");
    assert!(refused.starts_with("could not check for a running everything: "), "{refused}");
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
    let instance = claim(&name, true, SOON).expect("checked").expect("first");
    let listener = Listener::start(instance, Wake::new(|| {})).expect("listening");
    drop(listener);
    assert!(claim(&name, true, SOON).expect("checked").is_some(), "nothing holds the folder");
}
