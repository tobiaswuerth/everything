use core::time::Duration;
use std::fs;
use std::io::ErrorKind;
use std::os::windows::fs::OpenOptionsExt as _;
use std::path::Path;
use std::sync::Barrier;
use std::thread;

use serde::Serialize;
use serde::ser::{Error as _, Serializer};

use super::{LayoutStore, SettingsStore, StoreError, TomlFile};
use crate::domain::footprint::Measure;
use crate::domain::layout::{Layout, MapChange, Side};
use crate::domain::order::Column;
use crate::domain::settings::{Settings, SettingsDraft, Theme};
use crate::system::data_dir::{random_suffix, resolve};
use crate::test_support::{Locked, tree, write_file};

// A sharing mode as winnt.h defines it.
const FILE_SHARE_READ: u32 = 1;

struct Unwritable;

impl Serialize for Unwritable {
    fn serialize<S>(&self, _serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        Err(S::Error::custom("not serializable"))
    }
}

fn custom() -> Settings {
    let mut draft = SettingsDraft::new(&Settings::default());
    *draft.roots_mut() = "D:\\data".to_owned();
    *draft.exclude_names_mut() = "*.tmp".to_owned();
    draft.parse().expect("valid")
}

fn listed(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .expect("folder exists")
        .map(|entry| entry.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn a_missing_file_means_default_settings() {
    let dir = tree(&[]);
    assert_eq!(
        SettingsStore::in_dir(&dir.path().join("everything")).load().expect("loads"),
        Settings::default()
    );
}

#[test]
fn saved_settings_load_back_and_leave_no_temporary_files() {
    let dir = tree(&[]);
    let store = SettingsStore::in_dir(&dir.path().join("nested").join("everything"));
    store.save(&Settings::default(), &custom()).expect("saves");
    assert_eq!(store.load().expect("loads"), custom());
    let folder = dir.path().join("nested").join("everything");
    assert_eq!(listed(&folder), [".everything-index", "settings.lock", "settings.toml"]);
    let text = fs::read_to_string(folder.join("settings.toml")).expect("readable");
    assert!(text.contains("roots = ['D:\\data']"), "{text}");
}

#[test]
fn a_data_folder_deleted_while_running_is_made_again_with_its_marker_by_the_next_save() {
    let appdata = tree(&[]);
    let dir = resolve(appdata.path(), &mut random_suffix).expect("resolves");
    fs::remove_dir_all(&dir).expect("the user deletes it");
    LayoutStore::in_dir(&dir).save(&Layout::default()).expect("saves");
    assert_eq!(resolve(appdata.path(), &mut random_suffix).expect("found again"), dir);
    fs::remove_dir_all(&dir).expect("the user deletes it again");
    SettingsStore::in_dir(&dir).save(&Settings::default(), &custom()).expect("saves");
    assert_eq!(resolve(appdata.path(), &mut random_suffix).expect("found again"), dir);
    assert_eq!(SettingsStore::in_dir(&dir).load().expect("loads"), custom());
}

#[test]
fn a_settings_file_that_is_not_utf8_names_itself_and_the_fix() {
    let dir = tree(&[]);
    let text = "theme = \"dark\"\n".encode_utf16().flat_map(u16::to_le_bytes);
    let utf16: Vec<u8> = [0xFF, 0xFE].into_iter().chain(text).collect();
    write_file(&dir.path().join("settings.toml"), &utf16);
    let error = SettingsStore::in_dir(dir.path()).load().expect_err("UTF-16").to_string();
    assert!(error.contains("settings.toml is not valid; fix or delete it ("), "{error}");
    assert!(error.contains("save it as UTF-8"), "{error}");
}

#[test]
fn missing_keys_take_their_defaults() {
    let dir = tree(&[]);
    write_file(&dir.path().join("settings.toml"), b"");
    assert_eq!(SettingsStore::in_dir(dir.path()).load().expect("loads"), Settings::default());
}

#[test]
fn a_corrupt_file_names_itself_and_the_fix() {
    let dir = tree(&["settings.toml"]);
    let error = SettingsStore::in_dir(dir.path()).load().expect_err("not TOML").to_string();
    assert!(error.contains("settings.toml is not valid; fix or delete it ("), "{error}");
}

#[test]
fn unreadable_and_unwritable_locations_are_io_errors() {
    let dir = tree(&["settings.toml/", "blocker"]);
    let store = SettingsStore::in_dir(dir.path());
    let read = store.load().expect_err("a folder is not a file").to_string();
    assert!(read.starts_with("could not access "), "{read}");
    let write = store
        .save(&Settings::default(), &custom())
        .expect_err("cannot replace a folder")
        .to_string();
    assert!(write.starts_with("could not access "), "{write}");
    assert_eq!(listed(dir.path()), ["blocker", "settings.lock", "settings.toml"]);
    let below_file = SettingsStore::in_dir(&dir.path().join("blocker").join("everything"));
    assert!(below_file.save(&Settings::default(), &custom()).is_err());
}

#[test]
fn the_theme_is_stored_by_name_and_unknown_names_are_rejected() {
    let dir = tree(&[]);
    let store = SettingsStore::in_dir(dir.path());
    let mut draft = SettingsDraft::new(&Settings::default());
    *draft.theme_mut() = Theme::Dark;
    store.save(&Settings::default(), &draft.parse().expect("valid")).expect("saves");
    let text = fs::read_to_string(dir.path().join("settings.toml")).expect("readable");
    assert!(text.contains("theme = \"dark\""), "{text}");
    write_file(&dir.path().join("settings.toml"), b"theme = \"purple\"\n");
    let error = store.load().expect_err("unknown theme").to_string();
    assert!(error.contains("fix or delete it"), "{error}");
}

#[test]
fn a_file_that_does_not_load_is_never_overwritten() {
    let dir = tree(&[]);
    let store = SettingsStore::in_dir(dir.path());
    let path = dir.path().join("settings.toml");
    let broken = b"# my notes\nroots = [\"D:\\\\x\"\ntheme = \"dark\"\n";
    write_file(&path, broken);
    let error = store
        .save(&Settings::default(), &custom())
        .expect_err("saving would lose the file")
        .to_string();
    assert!(error.contains("settings.toml is not valid; fix or delete it"), "{error}");
    assert_eq!(fs::read(&path).expect("kept"), broken);
    fs::remove_file(&path).expect("the user deletes it");
    store.save(&Settings::default(), &custom()).expect("saves once the file is gone");
    assert_eq!(store.load().expect("loads"), custom());
}

#[test]
fn unknown_keys_are_reported_by_name() {
    let dir = tree(&[]);
    write_file(&dir.path().join("settings.toml"), b"exclude_name = [\"*.tmp\"]\n");
    let error = SettingsStore::in_dir(dir.path()).load().expect_err("a typo").to_string();
    assert!(error.contains("unknown field `exclude_name`"), "{error}");
}

#[test]
fn a_read_only_file_is_reported_and_left_as_it_was() {
    let dir = tree(&[]);
    let store = SettingsStore::in_dir(dir.path());
    store.save(&Settings::default(), &Settings::default()).expect("saves");
    let path = dir.path().join("settings.toml");
    let before = fs::read(&path).expect("saved");
    let set_read_only = |read_only: bool| {
        let mut permissions = fs::metadata(&path).expect("exists").permissions();
        permissions.set_readonly(read_only);
        fs::set_permissions(&path, permissions).expect("attribute");
    };
    set_read_only(true);
    let outcome = store.save(&Settings::default(), &custom());
    set_read_only(false);
    let error = outcome.expect_err("read-only").to_string();
    assert!(error.starts_with("could not access "), "{error}");
    assert_eq!(fs::read(&path).expect("kept"), before);
    let kept = [".everything-index", "settings.lock", "settings.toml"];
    assert_eq!(listed(dir.path()), kept, "no temporary file");
}

#[test]
fn a_file_changed_since_it_was_loaded_is_not_overwritten() {
    let dir = tree(&[]);
    let store = SettingsStore::in_dir(dir.path());
    store.save(&Settings::default(), &custom()).expect("saves");
    let path = dir.path().join("settings.toml");
    write_file(&path, b"theme = \"dark\"\n");
    let error = store.save(&custom(), &Settings::default()).expect_err("changed").to_string();
    assert!(error.contains("settings.toml was changed by another program"), "{error}");
    assert_eq!(fs::read(&path).expect("kept"), b"theme = \"dark\"\n");
}

#[test]
fn a_saved_layout_loads_back_and_a_missing_one_is_the_default() {
    let dir = tree(&[]);
    let store = LayoutStore::in_dir(dir.path());
    assert_eq!(store.load().expect("default"), Layout::default());
    let mut layout = Layout::default();
    layout.columns_mut().toggle(Column::Path);
    layout.columns_mut().set_width(Column::Name, 321.5);
    layout.columns_mut().shift(Column::Size, Side::Left);
    for change in
        [MapChange::Measure(Measure::Entries), MapChange::Shown(true), MapChange::Levels(5)]
    {
        layout.map_mut().change(change);
    }
    store.save(&layout).expect("saves");
    assert_eq!(store.load().expect("loads"), layout);
}

#[test]
fn a_partial_layout_file_is_completed_and_a_damaged_one_reported() {
    let dir = tree(&[]);
    let store = LayoutStore::in_dir(dir.path());
    let path = dir.path().join("layout.toml");
    write_file(&path, b"[[columns]]\ncolumn = \"size\"\nvisible = true\nwidth = 99.0\n");
    let order: Vec<Column> =
        store.load().expect("loads").columns_mut().visible().map(|(column, _)| column).collect();
    assert_eq!(order, [Column::Size, Column::Name, Column::Path, Column::Modified]);
    write_file(&path, b"columns = 5\n");
    let error = store.load().expect_err("damaged").to_string();
    assert!(error.contains("layout.toml is not valid; fix or delete it"), "{error}");
}

#[test]
fn a_settings_file_written_by_version_0_1_0_loads_with_the_new_defaults() {
    let dir = tree(&[]);
    write_file(&dir.path().join("settings.toml"), include_bytes!("fixtures/settings-0.1.0.toml"));
    let loaded = SettingsStore::in_dir(dir.path()).load().expect("loads");
    assert_eq!(loaded.roots(), ["D:\\Projects", "E:\\"]);
    assert_eq!(loaded.theme(), Theme::Dark);
    assert!(loaded.rules().expect("valid").excludes_path("C:\\Windows"));
    assert_eq!(loaded.rescan_interval(), Some(Duration::from_mins(10)));
    assert!(loaded.close_to_tray());
}

#[test]
fn a_rescan_interval_out_of_range_in_the_file_is_reported() {
    let dir = tree(&[]);
    write_file(&dir.path().join("settings.toml"), b"rescan = false\nrescan_minutes = 0\n");
    let error = SettingsStore::in_dir(dir.path()).load().expect_err("out of range");
    let message = error.to_string();
    assert!(message.contains("the rescan interval must be 1 to 1440 minutes, not 0"), "{message}");
}

#[test]
fn a_folder_to_index_that_is_no_full_path_in_the_file_is_reported() {
    let dir = tree(&[]);
    write_file(&dir.path().join("settings.toml"), b"roots = ['docs']\n");
    let error = SettingsStore::in_dir(dir.path()).load().expect_err("relative").to_string();
    assert!(error.contains("fix or delete it"), "{error}");
    assert!(error.contains("must be a full path such as D:\\Data"), "{error}");
}

#[test]
fn settings_and_layout_files_written_by_version_0_2_0_load_unchanged() {
    let dir = tree(&[]);
    write_file(&dir.path().join("settings.toml"), include_bytes!("fixtures/settings-0.2.0.toml"));
    write_file(&dir.path().join("layout.toml"), include_bytes!("fixtures/layout-0.2.0.toml"));
    let mut draft = SettingsDraft::new(&Settings::default());
    *draft.roots_mut() = "D:\\Data\nE:\\Archive".to_owned();
    *draft.exclude_names_mut() = ".venv\n*.tmp".to_owned();
    *draft.exclude_paths_mut() = "D:\\Data\\cache\n**\\.git".to_owned();
    *draft.rescan_mut() = false;
    *draft.rescan_minutes_mut() = 45;
    *draft.close_to_tray_mut() = false;
    *draft.theme_mut() = Theme::Dark;
    let settings = SettingsStore::in_dir(dir.path()).load().expect("loads");
    assert_eq!(settings, draft.parse().expect("valid"));
    let mut layout = Layout::default();
    layout.columns_mut().toggle(Column::Path);
    layout.columns_mut().set_width(Column::Name, 322.0);
    layout.columns_mut().shift(Column::Size, Side::Left);
    assert_eq!(LayoutStore::in_dir(dir.path()).load().expect("loads"), layout);
}

#[test]
fn two_saves_started_at_once_never_both_succeed() {
    let dir = tree(&[]);
    let store = SettingsStore::in_dir(dir.path());
    let dark = {
        let mut draft = SettingsDraft::new(&Settings::default());
        *draft.theme_mut() = Theme::Dark;
        draft.parse().expect("valid")
    };
    // Both differ from the file and from each other: a save that wrote what the file already held
    // would lose nothing.
    let quitting = {
        let mut draft = SettingsDraft::new(&Settings::default());
        *draft.close_to_tray_mut() = false;
        draft.parse().expect("valid")
    };
    for _round in 0..100_u32 {
        store.save(&store.load().expect("loads"), &Settings::default()).expect("reset");
        let start = Barrier::new(2);
        let saved = thread::scope(|scope| {
            let saving = |next: Settings| {
                let (saver, barrier) = (&store, &start);
                scope.spawn(move || {
                    let _ready = barrier.wait();
                    saver.save(&Settings::default(), &next).is_ok()
                })
            };
            let (first, second) = (saving(dark.clone()), saving(quitting.clone()));
            [first.join().expect("saved"), second.join().expect("saved")]
        });
        assert_ne!(saved, [true, true], "one of two saves from the same settings was lost");
    }
}

#[test]
fn a_save_while_another_instance_saves_is_refused_and_says_so() {
    let dir = tree(&[]);
    let store = SettingsStore::in_dir(dir.path());
    let held = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.path().join("settings.lock"))
        .expect("opened by another instance");
    held.lock().expect("locked by another instance");
    let refused = store.save(&Settings::default(), &custom()).expect_err("busy").to_string();
    assert!(refused.contains("is being saved by another instance; try again"), "{refused}");
    drop(held);
    store.save(&Settings::default(), &custom()).expect("free again");
    fs::create_dir_all(dir.path().join("other").join("settings.lock")).expect("blocks the lock");
    let blocked = SettingsStore::in_dir(&dir.path().join("other"));
    let error = blocked.save(&Settings::default(), &custom()).expect_err("no lock").to_string();
    assert!(error.starts_with("could not access") && error.contains("settings.lock"), "{error}");
}

#[test]
fn saves_succeed_while_another_program_has_the_lock_file_open() {
    let dir = tree(&[]);
    let store = SettingsStore::in_dir(dir.path());
    store.save(&Settings::default(), &custom()).expect("saved before");
    // As a virus scanner opens a file it scans: every kind of sharing allowed.
    let scanner = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.path().join("settings.lock"))
        .expect("opened beside the app");
    store.save(&custom(), &Settings::default()).expect("saved while it is open");
    drop(scanner);
    // A reader that lets others read the file but not write it.
    let reader = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(dir.path().join("settings.lock"))
        .expect("opened for reading");
    store.save(&Settings::default(), &custom()).expect("saved while it is read");
    drop(reader);
}

#[test]
fn a_value_that_cannot_be_serialized_or_a_folder_that_cannot_be_made_is_an_io_error() {
    let dir = tree(&["file"]);
    let error = TomlFile::in_dir(dir.path(), "x.toml").write(&Unwritable).expect_err("refused");
    assert!(error.to_string().contains("not serializable"), "{error}");
    assert!(!dir.path().join("x.toml").exists());
    let below_a_file = LayoutStore::in_dir(&dir.path().join("file").join("below"));
    let blocked = below_a_file.save(&Layout::default()).expect_err("no folder below a file");
    assert!(blocked.to_string().starts_with("could not access "), "{blocked}");
}

#[test]
fn a_lock_file_that_cannot_be_created_is_an_io_error() {
    let dir = tree(&["kept.txt"]);
    let no_files = Locked::denying(dir.path(), "(WD)");
    let saved = SettingsStore::in_dir(dir.path()).save(&Settings::default(), &custom());
    drop(no_files);
    let Err(StoreError::Io { path, source }) = saved else { panic!("an I/O error: {saved:?}") };
    assert!(path.ends_with("settings.lock"), "{}", path.display());
    assert_eq!(source.kind(), ErrorKind::PermissionDenied);
}
