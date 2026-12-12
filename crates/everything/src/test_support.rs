mod clock;
mod fakes;
mod files;
mod indexes;
mod model;

pub(crate) use clock::FakeClock;
pub(crate) use fakes::{
    FailingSpawner, FakeAutostart, FakeFeed, FakeSummons, FakeTray, FakeWatcher, FixedScanner,
    HeldSpawner, InlineSpawner, RecordingDesktop, RecordingRemover,
};
pub(crate) use files::{
    Locked, dated_then_changed, hidden, junction, set_times, short_path, tree, verbatim,
    write_file, write_tree,
};
pub(crate) use indexes::{flat_index, index_of, random_tree, sorted_paths};
pub(crate) use model::{Step, build, changed, initial, listing, relists, root};
