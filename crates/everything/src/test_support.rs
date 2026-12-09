mod fakes;
mod files;
mod indexes;

pub(crate) use fakes::{
    FakeFeed, FakeTray, FakeWatcher, HeldSpawner, InlineSpawner, RecordingDesktop,
};
pub(crate) use files::{hidden, tree, write_file, write_tree};
pub(crate) use indexes::{flat_index, index_of, random_tree, sorted_paths};
