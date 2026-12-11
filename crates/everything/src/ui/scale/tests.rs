use alloc::sync::Arc;

use super::{label, levels};
use crate::domain::index::{EntryId, Meta, NAMES_BUDGET};
use crate::domain::order::{Catalog, Column};
use crate::domain::snapshot::Snapshot;
use crate::test_support::index_of;
use crate::ui::format::Formatter;

fn snapshot() -> Snapshot {
    let index = index_of(&[
        ("D:", Meta::dir(0)),
        ("D:\\alpha", Meta::dir(0)),
        ("D:\\alpha\\deep", Meta::dir(0)),
        ("D:\\alpha\\deep\\Report.txt", Meta::file(7 * 1024, 1_700_000_000)),
        ("D:\\1st.txt", Meta::file(0, 0)),
        ("D:\\\u{fc}ber.md", Meta::file(100, 0).with_created(1_700_000_000)),
    ]);
    Snapshot::new(Arc::new(Catalog::new(index)), NAMES_BUDGET)
}

fn labels(column: Column, id: u32) -> Vec<String> {
    let entries = snapshot();
    let formatter = Formatter::utc();
    (0..levels(column))
        .map(|level| label(column, (&entries, EntryId::from_raw(id)), level, &formatter))
        .collect()
}

#[test]
fn names_are_marked_by_their_first_letters_one_more_per_level() {
    assert_eq!(labels(Column::Name, 3), ["R", "Re", "Rep"]);
    assert_eq!(labels(Column::Name, 5), ["\u{dc}", "\u{dc}b", "\u{dc}be"]);
    assert_eq!(labels(Column::Name, 4), ["#", "#", "#"], "no letter first");
}

#[test]
fn paths_are_marked_by_the_folders_below_the_indexed_one_level_by_level() {
    assert_eq!(labels(Column::Path, 3), ["alpha", "deep", ""]);
    assert_eq!(labels(Column::Path, 4), ["D:", "", ""], "directly in the indexed folder");
    assert_eq!(labels(Column::Path, 0), ["", "", ""], "the indexed folder itself lies in none");
}

#[test]
fn sizes_dates_and_types_are_marked_as_their_columns_read() {
    assert_eq!(labels(Column::Size, 3), ["1 KB", "5 KB"]);
    assert_eq!(labels(Column::Size, 1), ["Folders", "Folders"]);
    assert_eq!(labels(Column::Modified, 3), ["2023", "2023-11", "2023-11-14"]);
    assert_eq!(labels(Column::Modified, 4), ["No date", "No date", "No date"]);
    assert_eq!(labels(Column::Created, 5), ["2023", "2023-11", "2023-11-14"]);
    assert_eq!(labels(Column::Type, 3), ["TXT"]);
}
