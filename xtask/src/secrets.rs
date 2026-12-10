use std::fs;
use std::io;
use std::path::Path;

#[cfg(test)]
mod tests;

pub(crate) fn stage(listing: &str, root: &Path, staging: &Path) -> Result<(), String> {
    for name in listing.split('\0').filter(|name| !name.is_empty()) {
        let source = root.join(name);
        if !source.is_file() {
            continue;
        }
        let target = staging.join(name);
        let problem =
            |error: io::Error| format!("could not stage {name} for the secret scan: {error}");
        fs::create_dir_all(target.parent().unwrap_or(staging)).map_err(problem)?;
        let _bytes = fs::copy(&source, &target).map_err(problem)?;
    }
    Ok(())
}
