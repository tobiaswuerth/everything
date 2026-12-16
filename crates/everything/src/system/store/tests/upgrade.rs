use core::time::Duration;

use super::super::{LayoutStore, SettingsStore};
use crate::domain::columns::{Mark, Side};
use crate::domain::footprint::Measure;
use crate::domain::layout::{Layout, MapChange};
use crate::domain::order::{Column, Direction};
use crate::domain::settings::{Settings, SettingsDraft, Theme};
use crate::test_support::{tree, write_file};

// The default layout with the widths that files of earlier releases hold for the sizes and dates:
// the defaults when they were written.
fn as_written() -> Layout {
    let mut layout = Layout::default();
    layout.columns_mut().set_width(Column::Size, 90.0);
    layout.columns_mut().set_width(Column::Modified, 130.0);
    layout
}

// The settings and the layout loaded from the files an earlier release wrote.
fn released(settings: &[u8], layout: &[u8]) -> (Settings, Layout) {
    let dir = tree(&[]);
    write_file(&dir.path().join("settings.toml"), settings);
    write_file(&dir.path().join("layout.toml"), layout);
    let loaded = SettingsStore::in_dir(dir.path()).load().expect("settings load");
    (loaded, LayoutStore::in_dir(dir.path()).load().expect("layout loads"))
}

#[test]
fn a_settings_file_written_by_version_0_1_0_loads_with_the_new_defaults() {
    let dir = tree(&[]);
    write_file(
        &dir.path().join("settings.toml"),
        include_bytes!("../fixtures/settings-0.1.0.toml"),
    );
    let loaded = SettingsStore::in_dir(dir.path()).load().expect("loads");
    assert_eq!(loaded.roots(), ["D:\\Projects", "E:\\"]);
    assert_eq!(loaded.theme(), Theme::Dark);
    assert!(loaded.rules().expect("valid").excludes_path("C:\\Windows"));
    assert_eq!(loaded.rescan_interval(), Some(Duration::from_mins(10)));
    assert!(loaded.close_to_tray());
}

#[test]
fn settings_and_layout_files_written_by_version_0_2_0_load_unchanged() {
    let (settings, loaded) = released(
        include_bytes!("../fixtures/settings-0.2.0.toml"),
        include_bytes!("../fixtures/layout-0.2.0.toml"),
    );
    let mut draft = SettingsDraft::new(&Settings::default());
    *draft.roots_mut() = "D:\\Data\nE:\\Archive".to_owned();
    *draft.exclude_names_mut() = ".venv\n*.tmp".to_owned();
    *draft.exclude_paths_mut() = "D:\\Data\\cache\n**\\.git".to_owned();
    *draft.rescan_mut() = false;
    *draft.rescan_minutes_mut() = 45;
    *draft.close_to_tray_mut() = false;
    *draft.theme_mut() = Theme::Dark;
    assert_eq!(settings, draft.parse().expect("valid"));
    let mut layout = as_written();
    layout.columns_mut().toggle(Column::Path, Mark::Shown);
    layout.columns_mut().set_width(Column::Name, 322.0);
    // The width 0.2.0 gave the Path column, which the file holds.
    layout.columns_mut().set_width(Column::Path, 380.0);
    layout.columns_mut().shift(Column::Size, Side::Left);
    assert_eq!(loaded, layout);
}

#[test]
fn settings_and_layout_files_written_by_version_0_4_0_load_with_the_map_hidden() {
    let (settings, loaded) = released(
        include_bytes!("../fixtures/settings-0.4.0.toml"),
        include_bytes!("../fixtures/layout-0.4.0.toml"),
    );
    let mut draft = SettingsDraft::new(&Settings::default());
    *draft.roots_mut() = "C:\\Users\\Example\\\u{dc}bersicht\nF:\\".to_owned();
    *draft.exclude_names_mut() = "node_modules\n[old]".to_owned();
    *draft.exclude_paths_mut() = "F:\\{GUID}\n**\\target".to_owned();
    *draft.rescan_minutes_mut() = 90;
    *draft.theme_mut() = Theme::Light;
    assert_eq!(settings, draft.parse().expect("valid"));
    let mut layout = as_written();
    layout.columns_mut().toggle(Column::Modified, Mark::Shown);
    layout.columns_mut().set_width(Column::Path, 512.0);
    layout.columns_mut().shift(Column::Name, Side::Right);
    assert_eq!(loaded, layout);
    assert!(!loaded.map().shown(), "the map stays closed until it is opened");
}

#[test]
fn settings_and_layout_files_written_by_version_0_5_0_load_with_their_boxes_as_tiles_and_no_levels()
{
    let (settings, loaded) = released(
        include_bytes!("../fixtures/settings-0.5.0.toml"),
        include_bytes!("../fixtures/layout-0.5.0.toml"),
    );
    let mut draft = SettingsDraft::new(&Settings::default());
    *draft.roots_mut() = "C:\\Users\\Example\\Projekte\nE:\\".to_owned();
    *draft.exclude_names_mut() = "*.tmp\n.git".to_owned();
    *draft.exclude_paths_mut() = "E:\\$RECYCLE.BIN".to_owned();
    *draft.close_to_tray_mut() = false;
    *draft.theme_mut() = Theme::Dark;
    assert_eq!(settings, draft.parse().expect("valid"));
    let mut layout = as_written();
    layout.columns_mut().toggle(Column::Size, Mark::Shown);
    layout.columns_mut().set_width(Column::Name, 300.0);
    // The width 0.5.0 gave the Path column, which the file holds.
    layout.columns_mut().set_width(Column::Path, 380.0);
    layout.columns_mut().shift(Column::Modified, Side::Left);
    let map = [
        MapChange::Shown(true),
        MapChange::Tiles(450),
        MapChange::Measure(Measure::Entries),
        MapChange::Width(520.0),
    ];
    for change in map {
        layout.map_mut().change(change);
    }
    assert_eq!(loaded, layout);
}

#[test]
fn a_layout_file_written_by_version_0_6_0_loads_with_its_fit_under_the_list() {
    let dir = tree(&[]);
    write_file(&dir.path().join("layout.toml"), include_bytes!("../fixtures/layout-0.6.0.toml"));
    let loaded = LayoutStore::in_dir(dir.path()).load().expect("layout loads");
    let mut layout = as_written();
    layout.columns_mut().set_width(Column::Created, 130.0);
    layout.columns_mut().toggle(Column::Created, Mark::Shown);
    layout.columns_mut().set_width(Column::Name, 280.0);
    layout.list_mut().set_fit_columns(true);
    layout.sort_as((Column::Size, Direction::Descending));
    layout.map_mut().change(MapChange::Shown(true));
    layout.map_mut().change(MapChange::Width(420.0));
    assert_eq!(loaded, layout);
}

#[test]
fn settings_and_a_layout_written_by_version_0_7_0_load_unchanged() {
    let (settings, layout) = released(
        include_bytes!("../fixtures/settings-0.7.0.toml"),
        include_bytes!("../fixtures/layout-0.7.0.toml"),
    );
    let mut draft = SettingsDraft::new(&Settings::default());
    *draft.roots_mut() = "C:\\Users\\Example\\Dokumente\nG:\\".to_owned();
    *draft.exclude_names_mut() = "*.bak\nnode_modules".to_owned();
    *draft.exclude_paths_mut() = "G:\\$RECYCLE.BIN".to_owned();
    *draft.theme_mut() = Theme::Dark;
    *draft.scroll_map_mut() = false;
    assert_eq!(settings, draft.parse().expect("valid"));
    let mut expected = Layout::default();
    expected.columns_mut().toggle(Column::Status, Mark::Shown);
    expected.columns_mut().toggle(Column::Size, Mark::Locked);
    expected.columns_mut().toggle(Column::Name, Mark::Locked);
    expected.columns_mut().set_width(Column::Name, 300.0);
    expected.list_mut().set_scroll_map_width(150.0);
    expected.sort_as((Column::Status, Direction::Ascending));
    expected.map_mut().change(MapChange::Shown(true));
    expected.map_mut().change(MapChange::Measure(Measure::Entries));
    assert_eq!(layout, expected);
}

#[test]
fn settings_and_a_layout_written_by_version_1_0_0_load_unchanged() {
    let (settings, layout) = released(
        include_bytes!("../fixtures/settings-1.0.0.toml"),
        include_bytes!("../fixtures/layout-1.0.0.toml"),
    );
    let mut draft = SettingsDraft::new(&Settings::default());
    *draft.roots_mut() = "C:\\Users\\Example\\Bilder\nH:\\".to_owned();
    *draft.exclude_names_mut() = "*.tmp\n.git".to_owned();
    *draft.exclude_paths_mut() = "H:\\$RECYCLE.BIN".to_owned();
    *draft.close_to_tray_mut() = false;
    *draft.rescan_mut() = false;
    *draft.rescan_minutes_mut() = 45;
    assert_eq!(settings, draft.parse().expect("valid"));
    let mut expected = Layout::default();
    expected.columns_mut().toggle(Column::Type, Mark::Shown);
    expected.columns_mut().toggle(Column::Path, Mark::Locked);
    expected.columns_mut().toggle(Column::Size, Mark::Locked);
    expected.columns_mut().set_width(Column::Path, 410.0);
    expected.columns_mut().shift(Column::Type, Side::Left);
    expected.list_mut().set_fit_columns(true);
    expected.sort_as((Column::Modified, Direction::Descending));
    expected.map_mut().change(MapChange::Shown(true));
    expected.map_mut().change(MapChange::Width(380.0));
    assert_eq!(layout, expected);
}
