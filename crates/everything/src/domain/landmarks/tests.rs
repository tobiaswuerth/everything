use proptest::prelude::*;

use core::cell::Cell;

use super::{Mark, marks, row_seen, seen_row};
use crate::domain::lens::Lens;

// Level 0 reads a text's first letter, level 1 all of it.
fn by_letter(given: &[&str]) -> impl Fn(usize, u8) -> String {
    let texts: Vec<String> = given.iter().map(|&text| text.to_owned()).collect();
    move |row, level| {
        let text = texts.get(row).cloned().unwrap_or_default();
        if level == 0 { text.chars().take(1).collect() } else { text }
    }
}

fn seen(found: &[Mark]) -> Vec<(u32, u8, usize, &str)> {
    found.iter().map(|mark| (mark.at(), mark.level(), mark.row(), mark.text())).collect()
}

fn tops(found: &[Mark]) -> Vec<(u32, &str)> {
    found.iter().map(|mark| (mark.top(), mark.text())).collect()
}

#[test]
fn coarse_marks_come_first_and_finer_ones_fill_the_room_between() {
    let label = by_letter(&["Ab", "Ab", "Ac", "Ba", "Ba", "Bb", "Bb", "Bb"]);
    let found = marks(8, (Lens::flat(160), 16), 2, label);
    assert_eq!(
        seen(&found),
        [(0, 0, 0, "A"), (40, 1, 2, "Ac"), (60, 0, 3, "B"), (100, 1, 5, "Bb")],
        "Ab and Ba begin where A and B do, so only those are marked"
    );
}

#[test]
fn marks_never_overlap_and_coarse_ones_win_the_room() {
    let label = |row: usize, level: u8| -> String {
        let hundred = row.div_euclid(100);
        if level == 0 { format!("{hundred}") } else { format!("{hundred}.{}", row.rem_euclid(100)) }
    };
    let found = marks(1000, (Lens::flat(400), 16), 2, label);
    let coarse: Vec<usize> = found.iter().filter(|mark| mark.level() == 0).map(Mark::row).collect();
    assert_eq!(coarse, (0..10).map(|tenth| tenth * 100).collect::<Vec<_>>(), "every hundred");
    for (earlier, later) in found.iter().zip(found.iter().skip(1)) {
        assert!(later.top() >= earlier.top().saturating_add(16), "{earlier:?} {later:?}");
    }
    assert!(found.len() > 10, "finer marks between them");
}

#[test]
fn a_lens_brings_finer_marks_around_its_focus() {
    let label = |row: usize, level: u8| -> String {
        if level == 0 {
            format!("{}", row.div_euclid(100))
        } else {
            format!("{}.{}", row.div_euclid(100), row.div_euclid(10).rem_euclid(10))
        }
    };
    let near =
        |found: &[Mark]| found.iter().filter(|mark| (400..600).contains(&mark.row())).count();
    let flat = marks(1000, (Lens::flat(400), 16), 2, label);
    let focused = marks(1000, (Lens::focused(400, 200, 4), 16), 2, label);
    assert!(
        near(&focused) > near(&flat).saturating_mul(2),
        "{} vs {}",
        near(&focused),
        near(&flat)
    );
    let lens = Lens::focused(400, 200, 4);
    let place = |row: usize| u32::try_from(row.saturating_mul(400).div_euclid(1000)).unwrap_or(0);
    assert!(focused.iter().all(|mark| mark.at() == lens.seen(place(mark.row()))));
}

#[test]
fn a_label_with_no_room_where_it_begins_moves_up_to_half_its_height() {
    let label = by_letter(&["#1", "#2", "Ab", "Ab", "Bc", "Bc", "Bc", "Bc", "Bc", "Bc"]);
    let found = marks(10, (Lens::flat(100), 16), 1, label);
    assert_eq!(seen(&found), [(0, 0, 0, "#"), (20, 0, 2, "A"), (40, 0, 4, "B")]);
    assert_eq!(tops(&found), [(0, "#"), (16, "A"), (32, "B")], "A below #, B below A");
    let crowded = by_letter(&["#", "A", "B", "C", "D", "E", "F", "G", "H", "I"]);
    let packed = marks(10, (Lens::flat(100), 16), 1, crowded);
    for (earlier, later) in packed.iter().zip(packed.iter().skip(1)) {
        assert!(later.top() >= earlier.top().saturating_add(16), "{packed:?}");
    }
    assert!(packed.iter().all(|mark| mark.top().abs_diff(mark.at().saturating_sub(8)) <= 8));
}

#[test]
fn a_larger_group_wins_the_room_over_a_smaller_one_beside_it() {
    let mut texts = vec!["Folder"];
    texts.extend(["1 KB"; 29]);
    let found = marks(30, (Lens::flat(160), 16), 1, by_letter(&texts));
    assert_eq!(tops(&found), [(0, "1")], "the folder alone loses to the 29 files of 1 KB");
}

#[test]
fn nothing_is_marked_without_rows_or_room() {
    let label = |_: usize, _: u8| "A".to_owned();
    assert_eq!(marks(0, (Lens::flat(400), 16), 2, label), Vec::new());
    assert_eq!(marks(10, (Lens::flat(10), 16), 2, label), Vec::new(), "shorter than a label");
    assert_eq!(marks(10, (Lens::flat(400), 0), 2, label), Vec::new());
    assert_eq!(seen(&marks(10, (Lens::flat(400), 16), 2, label)), [(0, 0, 0, "A")]);
    let blank = |row: usize, _: u8| if row < 5 { String::new() } else { "B".to_owned() };
    assert_eq!(
        seen(&marks(10, (Lens::flat(400), 16), 1, blank)),
        [(200, 0, 5, "B")],
        "no empty label"
    );
}

#[test]
fn marking_reads_a_bounded_number_of_rows_however_long_the_list() {
    let reads = Cell::new(0_usize);
    let rows = 1_000_000_000_000_usize;
    let found = marks(rows, (Lens::focused(600, 300, 4), 16), 1, |row, _| {
        reads.set(reads.get().saturating_add(1));
        format!("{row:013}")
    });
    assert_ne!(found, Vec::new());
    assert!(reads.get() <= 76 * 84, "a label changing every row: {} reads", reads.get());
}

proptest! {
    #[test]
    fn marks_begin_their_labels_lie_apart_and_follow_the_lens(
        mut texts in prop::collection::vec("[A-C][a-c]", 0..300),
        length in 0_u32..800,
        focus in 0_u32..800,
        distortion in 0_u32..6,
    ) {
        texts.sort();
        let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
        let label = by_letter(&refs);
        let lens = Lens::focused(length, focus, distortion);
        let found = marks(texts.len(), (lens, 16), 2, &label);
        for (earlier, later) in found.iter().zip(found.iter().skip(1)) {
            prop_assert!(later.top() >= earlier.top(), "in order along the strip");
        }
        let ideal = |mark: &Mark| mark.at().saturating_sub(8).min(length.saturating_sub(16));
        for (index, mark) in found.iter().enumerate() {
            prop_assert!(mark.top().abs_diff(ideal(mark)) <= 8, "near its tick: {mark:?}");
            prop_assert!(mark.top().saturating_add(16) <= length, "within the strip: {mark:?}");
            prop_assert_eq!(label(mark.row(), mark.level()), mark.text());
            let before = mark.row().checked_sub(1);
            prop_assert!(before.is_none_or(|row| label(row, mark.level()) != mark.text()), "a label's first row");
            for other in found.iter().skip(index.saturating_add(1)) {
                prop_assert!(mark.top().abs_diff(other.top()) >= 16, "apart: {mark:?} {other:?}");
            }
            if mark.level() == 1 {
                let previous = mark.row().checked_sub(1);
                prop_assert!(previous.is_none_or(|row| label(row, 0) == label(mark.row(), 0)), "not where a coarser one begins");
            }
        }
    }
}

#[test]
fn rows_and_places_map_onto_each_other_through_the_lens() {
    let lens = Lens::focused(400, 200, 3);
    assert_eq!(
        [seen_row(lens, 1000, 0), seen_row(lens, 1000, 500), seen_row(lens, 1000, 1000)],
        [0, 200, 400]
    );
    assert_eq!(
        [row_seen(lens, 1000, 0), row_seen(lens, 1000, 200), row_seen(lens, 1000, 400)],
        [0, 500, 999]
    );
    assert_eq!(row_seen(lens, 1000, 234), 522, "34 points from the focus are 9 of the strip");
    assert_eq!(row_seen(lens, 0, 100), 0, "no rows");
    assert_eq!(seen_row(Lens::flat(0), 0, 5), 0, "no strip");
}
