use super::{Notes, Topic};

fn shown(notes: &Notes<Topic>) -> Vec<&str> {
    notes.lines().collect()
}

#[test]
fn each_topic_replaces_and_clears_only_its_own_lines_shown_in_topic_order() {
    let mut notes = Notes::default();
    notes.set(Topic::Watch, vec!["off for C:".to_owned(), "off for D:".to_owned()]);
    notes.put(Topic::Scan, "stopped".to_owned());
    assert_eq!(shown(&notes), ["stopped", "off for C:", "off for D:"]);
    notes.put(Topic::Scan, "full".to_owned());
    notes.clear(Topic::Live);
    assert_eq!(shown(&notes), ["full", "off for C:", "off for D:"]);
    notes.set(Topic::Watch, Vec::new());
    assert_eq!(shown(&notes), ["full"]);
    notes.clear(Topic::Scan);
    assert_eq!(shown(&notes), Vec::<&str>::new());
}
