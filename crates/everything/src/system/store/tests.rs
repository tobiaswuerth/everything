use std::fs;
use std::io;

use super::SettingsStore;
use crate::domain::settings::{Settings, SettingsDraft, Theme};
use crate::test_support::{tree, write_tree};

fn custom() -> Settings {
    let mut draft = SettingsDraft::new(&Settings::default());
    *draft.roots_mut() = "D:\\data".to_owned();
    *draft.exclude_names_mut() = "*.tmp".to_owned();
    draft.parse().expect("valid")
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
    store.save(&custom()).expect("saves");
    assert_eq!(store.load().expect("loads"), custom());
    let folder = dir.path().join("nested").join("everything");
    let names: Vec<String> = fs::read_dir(&folder)
        .expect("folder exists")
        .map(|entry| entry.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["settings.toml"]);
    let text = fs::read_to_string(folder.join("settings.toml")).expect("readable");
    assert!(text.contains("roots = ['D:\\data']"), "{text}");
}

#[test]
fn missing_keys_take_their_defaults() {
    let dir = tree(&[]);
    write_tree(dir.path(), &["settings.toml"]);
    drop(fs::File::create(dir.path().join("settings.toml")).expect("truncate"));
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
    let write = store.save(&custom()).expect_err("cannot replace a folder").to_string();
    assert!(write.starts_with("could not access "), "{write}");
    assert_eq!(fs::read_dir(dir.path()).expect("listable").count(), 2);
    let below_file = SettingsStore::in_dir(&dir.path().join("blocker").join("everything"));
    assert!(below_file.save(&custom()).is_err());
}

#[test]
fn the_theme_is_stored_by_name_and_unknown_names_are_rejected() {
    let dir = tree(&[]);
    let store = SettingsStore::in_dir(dir.path());
    let mut draft = SettingsDraft::new(&Settings::default());
    *draft.theme_mut() = Theme::Dark;
    store.save(&draft.parse().expect("valid")).expect("saves");
    let text = fs::read_to_string(dir.path().join("settings.toml")).expect("readable");
    assert!(text.contains("theme = \"dark\""), "{text}");
    let mut file = fs::File::create(dir.path().join("settings.toml")).expect("open");
    io::Write::write_all(&mut file, b"theme = \"purple\"\n").expect("write");
    let error = store.load().expect_err("unknown theme").to_string();
    assert!(error.contains("fix or delete it"), "{error}");
}
