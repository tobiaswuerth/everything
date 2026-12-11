use super::{Formatter, count, kind, round_size, size};
use crate::domain::index::Meta;

#[test]
fn folders_show_no_size() {
    assert_eq!(size(Meta::dir(0)), "");
}

fn sized(bytes: u64) -> String {
    size(Meta::file(bytes, 0))
}

#[test]
fn small_sizes_are_shown_in_bytes() {
    assert_eq!(sized(0), "0 B");
    assert_eq!(sized(1), "1 B");
    assert_eq!(sized(999), "999 B");
}

#[test]
fn larger_sizes_use_the_unit_that_keeps_three_significant_digits() {
    assert_eq!(sized(1000), "0.98 KB");
    assert_eq!(sized(1024), "1.00 KB");
    assert_eq!(sized(1536), "1.50 KB");
    assert_eq!(sized(10_234), "9.99 KB");
    assert_eq!(sized(10_235), "10.0 KB");
    assert_eq!(sized(1_023_590), "0.98 MB");
    assert_eq!(sized(16_043_213), "15.3 MB");
    assert_eq!(sized(153 * 1024 * 1024 * 1024), "153 GB");
    assert_eq!(sized(5 * 1024 * 1024 * 1024 * 1024), "5.00 TB");
    assert_eq!(sized(u64::MAX), "16.0 EB");
}

#[test]
fn counts_group_thousands_with_apostrophes() {
    assert_eq!(count(0_u64), "0");
    assert_eq!(count(999_u64), "999");
    assert_eq!(count(1000_usize), "1'000");
    assert_eq!(count(7_170_316_u64), "7'170'316");
    assert_eq!(count(u64::MAX), "18'446'744'073'709'551'615");
}

#[test]
fn modification_time_is_shown_in_the_given_zone() {
    let formatter = Formatter::utc();
    assert_eq!(formatter.modified(Meta::file(0, 1_700_000_000)), "2023-11-14 22:13");
    assert_eq!(formatter.modified(Meta::file(0, -86_400)), "1969-12-31 00:00");
}

#[test]
fn times_that_are_no_date_show_nothing() {
    for seconds in [0, -11_644_473_600, i64::MAX] {
        assert_eq!(Formatter::utc().modified(Meta::file(0, seconds)), "", "{seconds}");
    }
}

#[test]
fn the_system_zone_formats_like_utc_up_to_its_offset() {
    let text = Formatter::system().modified(Meta::file(0, 1_700_000_000));
    assert!(text.starts_with("2023-11-1"), "{text}");
}

#[test]
fn the_time_made_shows_where_it_is_known() {
    let formatter = Formatter::utc();
    assert_eq!(formatter.created(Meta::file(0, 5).with_created(1_700_000_000)), "2023-11-14 22:13");
    assert_eq!(formatter.created(Meta::file(0, 5).with_created(-86_400)), "1969-12-31 00:00");
    assert_eq!(formatter.created(Meta::file(0, 5)), "", "unknown, as in an index of 0.5.0");
}

#[test]
fn the_scroll_map_dates_go_from_the_year_to_the_day_and_say_when_none_is_known() {
    let formatter = Formatter::utc();
    let levels = [0, 1, 2, 9].map(|level| formatter.date(1_700_000_000, level));
    assert_eq!(levels, ["2023", "2023-11", "2023-11-14", "2023-11-14"], "past the finest: days");
    assert_eq!(formatter.date(0, 1), "No date");
    assert_eq!(formatter.date(i64::MAX, 0), "No date", "out of range");
}

#[test]
fn round_sizes_step_by_one_two_and_five_and_tell_folders_and_empty_files() {
    let file = |bytes| Meta::file(bytes, 0);
    assert_eq!(round_size(Meta::dir(0), false), "Folders");
    assert_eq!(round_size(file(0), false), "0 B");
    assert_eq!(round_size(file(100), false), "100 B");
    assert_eq!(
        [round_size(file(7 * 1024), false), round_size(file(7 * 1024), true)],
        ["5 KB", "1 KB"]
    );
    assert_eq!(round_size(file(5_400_000), false), "5 MB");
    assert_eq!(round_size(file(u64::MAX), false), "10 EB");
}

#[test]
fn the_type_is_the_extension_in_capitals_or_says_folder_or_file() {
    assert_eq!(kind("Report.txt", false), "TXT");
    assert_eq!(kind("pack.tar.gz", false), "GZ");
    assert_eq!(kind("\u{dc}n\u{ef}c\u{f6}d\u{e9}.Stra\u{df}e", false), "STRASSE");
    assert_eq!(kind("notes", false), "File");
    assert_eq!(kind("trailing.", false), "File");
    assert_eq!(kind(".gitignore", false), "GITIGNORE");
    assert_eq!(kind("photos.d", true), "Folder");
}
