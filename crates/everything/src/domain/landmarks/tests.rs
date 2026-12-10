use proptest::prelude::*;

use super::landmarks;

// Where each group of equal labels begins, found by reading every row.
fn group_starts(labels: &[String]) -> Vec<(usize, String)> {
    let mut starts: Vec<(usize, String)> = Vec::new();
    for (row, label) in labels.iter().enumerate() {
        if starts.last().is_none_or(|(_, last)| last != label) {
            starts.push((row, label.clone()));
        }
    }
    starts
}

fn letters(text: &str) -> Vec<String> {
    text.chars().map(String::from).collect()
}

#[test]
fn a_short_list_is_read_row_by_row() {
    let labels = letters("AABCCC");
    let found = landmarks(labels.len(), 10, |row| labels[row].clone());
    assert_eq!(found, [(0, "A".to_owned()), (2, "B".to_owned()), (3, "C".to_owned())]);
    assert_eq!(landmarks(0, 10, |_| String::new()), Vec::new(), "an empty list");
    assert_eq!(landmarks(5, 0, |_| String::new()), Vec::new(), "no room for a label");
}

#[test]
fn a_long_list_is_sampled_evenly_and_never_read_beyond_its_end() {
    let (len, half) = (1_000_000_usize, 500_000_usize);
    let found = landmarks(len, 4, |row| {
        assert!(row < len, "{row}");
        if row < half { "A".to_owned() } else { "B".to_owned() }
    });
    assert_eq!(found, [(0, "A".to_owned()), (half, "B".to_owned())]);
}

proptest! {
    #[test]
    fn landmarks_mark_where_labels_change(
        labels in prop::collection::vec("[A-D]", 0..200),
        samples in 0_usize..300,
    ) {
        let found = landmarks(labels.len(), samples, |row| labels[row].clone());
        prop_assert!(found.len() <= samples);
        prop_assert!(found.first().is_none_or(|(row, _)| *row == 0));
        for (earlier, later) in found.iter().zip(found.iter().skip(1)) {
            prop_assert!(earlier.0 < later.0, "rows increase");
            prop_assert_ne!(&earlier.1, &later.1, "labels change");
        }
        for (row, label) in &found {
            prop_assert_eq!(&labels[*row], label);
        }
        if samples >= labels.len() {
            prop_assert_eq!(found, group_starts(&labels));
        }
    }
}
