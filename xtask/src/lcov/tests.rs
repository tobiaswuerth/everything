use std::path::Path;

use super::every_branch_taken;

const ROOT: &str = "D:\\repo";

fn report(records: &[&str]) -> String {
    let mut text = records.join("\n");
    text.push('\n');
    text
}

#[test]
fn a_report_with_every_side_taken_passes() {
    let taken = report(&[
        "SF:D:\\repo\\src\\a.rs",
        "BRDA:3,0,0,5",
        "BRDA:3,0,1,1",
        "BRF:2",
        "BRH:2",
        "end_of_record",
    ]);
    assert_eq!(every_branch_taken(&taken, Path::new(ROOT)), Ok(()));
}

// A build without branch counting, or a report cut short, holds no branch to check.
#[test]
fn a_report_without_any_branch_fails() {
    let unmeasured = report(&["SF:D:\\repo\\src\\a.rs", "DA:3,1", "end_of_record"]);
    for text in ["", unmeasured.as_str()] {
        let outcome = every_branch_taken(text, Path::new(ROOT));
        let expected = "the branch report holds no branch; was it made with branch coverage?";
        assert_eq!(outcome, Err(expected.to_owned()), "{text:?}");
    }
}

#[test]
fn every_line_with_a_side_never_taken_is_named_once_per_file() {
    let missed = report(&[
        "SF:D:\\repo\\src\\a.rs",
        "BRDA:3,0,0,5",
        "BRDA:3,0,1,0",
        "BRDA:9,0,0,-",
        "BRDA:9,0,1,-",
        "end_of_record",
        "SF:D:\\repo\\src\\b.rs",
        "BRDA:4,0,0,1",
        "BRDA:4,0,1,2",
        "BRDA:7,0,0,0",
        "BRDA:7,0,1,1",
        "end_of_record",
    ]);
    let expected =
        "4 of 8 branch sides were never taken:\n  src\\a.rs:3\n  src\\a.rs:9\n  src\\b.rs:7";
    assert_eq!(every_branch_taken(&missed, Path::new(ROOT)), Err(expected.to_owned()));
}

#[test]
fn a_branch_record_that_cannot_be_read_is_an_error() {
    for record in ["BRDA:3,0,0", "BRDA:x,0,0,1", "BRDA:3,0,0,many"] {
        let damaged = report(&["SF:D:\\repo\\src\\a.rs", record, "end_of_record"]);
        let outcome = every_branch_taken(&damaged, Path::new(ROOT));
        assert_eq!(outcome, Err(format!("the branch report holds an unreadable record: {record}")));
    }
}

#[test]
fn a_branch_outside_any_file_is_an_error() {
    let stray = report(&["BRDA:3,0,0,1"]);
    let outcome = every_branch_taken(&stray, Path::new(ROOT));
    assert_eq!(outcome, Err("the branch report names no file for: BRDA:3,0,0,1".to_owned()));
}

#[test]
fn a_line_is_named_once_however_its_untaken_sides_are_spread() {
    let spread = report(&[
        "SF:D:\\repo\\a.rs",
        "BRDA:3,0,0,0",
        "BRDA:9,0,0,0",
        "BRDA:3,0,1,0",
        "end_of_record",
        "SF:D:\\repo\\a.rs",
        "BRDA:9,1,0,0",
        "end_of_record",
    ]);
    let expected = "4 of 4 branch sides were never taken:\n  a.rs:3\n  a.rs:9";
    assert_eq!(every_branch_taken(&spread, Path::new(ROOT)), Err(expected.to_owned()));
}
