#[cfg(test)]
mod tests;

// Where a new label begins along a sorted list, found by reading at most `samples` evenly spaced
// rows, so that labelling a scroll bar of that many places costs the same for a list of any
// length. With room for every row the result is exact; otherwise each landmark is the first
// sampled row of its label.
pub(crate) fn landmarks<F>(len: usize, samples: usize, label: F) -> Vec<(usize, String)>
where
    F: Fn(usize) -> String,
{
    let read = samples.min(len);
    let mut found: Vec<(usize, String)> = Vec::new();
    for sample in 0..read {
        let row = sample.saturating_mul(len).div_euclid(read);
        let text = label(row);
        if found.last().is_none_or(|(_, last)| *last != text) {
            found.push((row, text));
        }
    }
    found
}
