use alloc::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[cfg(test)]
mod tests;

/// What a watcher saw since it was last asked: the folders whose listings
/// changed, the paths that appeared in them (created or renamed into place, so
/// a folder known at such a path now holds other contents), and whether
/// changes were lost.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Changes {
    arrivals: BTreeSet<PathBuf>,
    folders: BTreeSet<PathBuf>,
    lost: bool,
}

impl Changes {
    pub(crate) fn arrival(path: PathBuf) -> Self {
        let mut changes = Self::entry(&path);
        let _new: bool = changes.arrivals.insert(path);
        changes
    }

    pub(crate) fn arrived(&self, path: &Path) -> bool {
        self.arrivals.contains(path)
    }

    pub(crate) fn entry(path: &Path) -> Self {
        Self::listing(path.parent().unwrap_or(path).to_path_buf())
    }

    pub(crate) fn folders(&self) -> impl Iterator<Item = &Path> {
        self.folders.iter().map(PathBuf::as_path)
    }

    pub(crate) fn listing(folder: PathBuf) -> Self {
        Self { folders: BTreeSet::from([folder]), ..Self::default() }
    }

    pub(crate) fn lost() -> Self {
        Self { lost: true, ..Self::default() }
    }

    pub(crate) fn merge(&mut self, other: Self) {
        self.arrivals.extend(other.arrivals);
        self.folders.extend(other.folders);
        self.lost = self.lost || other.lost;
    }

    pub(crate) const fn was_lost(&self) -> bool {
        self.lost
    }
}

impl FromIterator<Self> for Changes {
    fn from_iter<I>(iter: I) -> Self
    where
        I: IntoIterator<Item = Self>,
    {
        iter.into_iter().fold(Self::default(), |mut all, change| {
            all.merge(change);
            all
        })
    }
}
