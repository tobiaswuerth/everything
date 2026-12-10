use core::time::Duration;
use std::io;
use std::process;

use super::Event;

fn unique(tag: &str) -> String {
    format!(r"Local\everything-test-{}-{tag}", process::id())
}

#[test]
fn a_second_holder_finds_the_event_and_lets_one_waiter_through() {
    let name = unique("through");
    let (first, existed) = Event::named(&name).expect("made");
    assert!(!existed);
    let (second, found) = Event::named(&name).expect("opened");
    assert!(found);
    assert!(!first.wait(Duration::ZERO), "not set yet");
    second.try_clone().expect("another handle").set();
    assert!(first.wait(Duration::MAX));
    assert!(!second.wait(Duration::ZERO), "one waiter went through");
}

#[test]
fn an_event_ends_with_its_last_holder() {
    let name = unique("ends");
    let (first, _) = Event::named(&name).expect("made");
    drop(first);
    assert!(!Event::named(&name).expect("made again").1);
}

#[test]
fn a_name_outside_every_namespace_is_an_error() {
    drop(Event::named(r"Nowhere\everything").expect_err("no such namespace"));
}

#[test]
fn an_event_that_grants_no_access_cannot_be_opened() {
    let name = unique("denied");
    let _guarded = Event::denying(&name).expect("made");
    let refused = Event::named(&name).expect_err("no access");
    assert_eq!(refused.kind(), io::ErrorKind::PermissionDenied);
}
