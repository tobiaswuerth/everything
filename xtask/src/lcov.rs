use std::collections::HashSet;
use std::path::Path;

#[cfg(test)]
mod tests;

// Checks that an LCOV report took every side of every branch; otherwise names each line with a
// side never taken, relative to the root, in the report's order. A report without any branch was
// not measured: the app has branches.
pub(crate) fn every_branch_taken(report: &str, root: &Path) -> Result<(), String> {
    let mut file: Option<String> = None;
    let (mut sides, mut untaken) = (0_usize, 0_usize);
    let mut missed: Vec<String> = Vec::new();
    let mut listed: HashSet<String> = HashSet::new();
    for record in report.lines() {
        match record.split_once(':') {
            Some(("SF", path)) => file = Some(relative(path, root)),
            Some(("BRDA", fields)) => {
                let (line, taken) = side(fields).ok_or_else(|| {
                    format!("the branch report holds an unreadable record: {record}")
                })?;
                let within = file
                    .as_deref()
                    .ok_or_else(|| format!("the branch report names no file for: {record}"))?;
                sides = sides.saturating_add(1);
                if !taken {
                    untaken = untaken.saturating_add(1);
                    let place = format!("{within}:{line}");
                    if listed.insert(place.clone()) {
                        missed.push(place);
                    }
                }
            }
            Some(_) | None => {}
        }
    }
    if sides == 0 {
        return Err(
            "the branch report holds no branch; was it made with branch coverage?".to_owned()
        );
    }
    if missed.is_empty() {
        return Ok(());
    }
    Err(format!("{untaken} of {sides} branch sides were never taken:\n  {}", missed.join("\n  ")))
}

fn relative(path: &str, root: &Path) -> String {
    Path::new(path)
        .strip_prefix(root)
        .map_or_else(|_| path.to_owned(), |inner| inner.display().to_string())
}

// A BRDA record's line and whether its side was taken: `line,block,branch,count`, where a count of
// `-` means the code holding the branch never ran.
fn side(fields: &str) -> Option<(u32, bool)> {
    let parts: Vec<&str> = fields.split(',').collect();
    let [line, _block, _branch, count] = parts.as_slice() else { return None };
    let taken = match *count {
        "-" => false,
        number => number.parse::<u64>().ok()? > 0,
    };
    Some((line.parse().ok()?, taken))
}
