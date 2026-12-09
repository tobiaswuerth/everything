use std::path::{self, Component, Path, PathBuf};

#[cfg(test)]
mod tests;

fn covered(roots: &[(PathBuf, Vec<String>)], position: usize, key: &[String]) -> bool {
    roots.iter().enumerate().any(|(other, (_, outer))| {
        other != position && key.starts_with(outer) && (key.len() > outer.len() || other < position)
    })
}

fn distinct(roots: Vec<PathBuf>) -> Vec<PathBuf> {
    let keyed: Vec<(PathBuf, Vec<String>)> = roots
        .into_iter()
        .map(|root| {
            let full = path::absolute(&root).unwrap_or(root);
            let key = key_of(&full);
            (full, key)
        })
        .collect();
    keyed
        .iter()
        .enumerate()
        .filter(|&(position, (_, key))| !covered(&keyed, position, key))
        .map(|(_, (full, _))| full.clone())
        .collect()
}

fn key_of(path: &Path) -> Vec<String> {
    path.components()
        .filter(|component| !matches!(component, Component::CurDir))
        .map(|component| component.as_os_str().to_string_lossy().to_lowercase())
        .collect()
}

pub(crate) fn roots_or_drives(configured: &[String]) -> Vec<PathBuf> {
    if configured.is_empty() {
        (b'C'..=b'Z')
            .map(|letter| PathBuf::from(format!("{}:\\", char::from(letter))))
            .filter(|root| Path::is_dir(root))
            .collect()
    } else {
        distinct(configured.iter().map(PathBuf::from).collect())
    }
}
