use alloc::collections::BTreeSet;
use core::time::Duration;

use super::{Roots, Settings, SettingsDraft, Theme};

fn owned(items: &[&str]) -> Vec<String> {
    items.iter().map(|&item| item.to_owned()).collect()
}

fn excluding(names: &str, paths: &str) -> Result<Settings, String> {
    let mut draft = SettingsDraft::new(&Settings::default());
    *draft.exclude_names_mut() = names.to_owned();
    *draft.exclude_paths_mut() = paths.to_owned();
    draft.parse().map_err(|error| error.to_string())
}

fn scanning(roots: &[&str], names: &[&str], paths: &[&str], theme: Theme) -> Settings {
    Settings {
        exclude_names: owned(names),
        exclude_paths: owned(paths),
        roots: Roots(owned(roots)),
        theme,
        ..Settings::default()
    }
}

#[test]
fn defaults_index_every_drive_and_skip_tool_caches() {
    let settings = Settings::default();
    assert_eq!(settings.roots().len(), 0);
    let rules = settings.rules().expect("defaults are valid");
    assert!(rules.excludes_name(".venv"));
    assert!(rules.excludes_name("__pycache__"));
    assert!(rules.excludes_name("node_modules"));
    assert!(!rules.has_path_rules());
}

#[test]
fn a_draft_edits_one_entry_per_line() {
    let mut draft = SettingsDraft::new(&Settings::default());
    *draft.roots_mut() = "  C:\\Users \n\n D:\\ ".to_owned();
    draft.exclude_names_mut().push_str("\n*.tmp");
    *draft.exclude_paths_mut() = "C:\\Windows".to_owned();
    let settings = draft.parse().expect("valid draft");
    assert_eq!(settings.roots(), ["C:\\Users", "D:\\"]);
    let rules = settings.rules().expect("valid");
    assert!(rules.excludes_name("x.tmp"));
    assert!(rules.excludes_name(".venv"));
    assert!(rules.excludes_path("C:\\Windows"));
    assert_eq!(SettingsDraft::new(&settings).parse(), Ok(settings));
}

#[test]
fn an_invalid_draft_is_rejected() {
    let mut draft = SettingsDraft::new(&Settings::default());
    *draft.exclude_names_mut() = "[".to_owned();
    drop(draft.parse().expect_err("unclosed class"));
}

#[test]
fn the_theme_defaults_to_light_and_survives_a_draft() {
    assert_eq!(Settings::default().theme(), Theme::Light);
    let mut draft = SettingsDraft::new(&Settings::default());
    *draft.theme_mut() = Theme::Dark;
    let settings = draft.parse().expect("valid");
    assert_eq!(settings.theme(), Theme::Dark);
    assert_eq!(SettingsDraft::new(&settings).parse(), Ok(settings));
}

#[test]
fn only_roots_and_exclusions_decide_whether_a_rescan_is_needed() {
    let base = Settings::default();
    let changed = |edit: fn(&mut SettingsDraft)| {
        let mut draft = SettingsDraft::new(&base);
        edit(&mut draft);
        draft.parse().expect("valid")
    };
    assert!(base.scans_like(&changed(|draft| *draft.theme_mut() = Theme::Dark)));
    assert!(!base.scans_like(&changed(|draft| *draft.roots_mut() = "X:\\other".to_owned())));
    assert!(!base.scans_like(&changed(|draft| draft.exclude_names_mut().push_str("\n*.tmp"))));
    assert!(!base.scans_like(&changed(|draft| *draft.exclude_paths_mut() = "X:\\tmp".to_owned())));
}

#[test]
fn the_scan_key_changes_exactly_when_what_is_scanned_changes() {
    let base = scanning(&["C:\\a"], &[".venv"], &[], Theme::Light);
    let restyled = scanning(&["C:\\a"], &[".venv"], &[], Theme::Dark);
    assert_eq!(base.scan_key(), restyled.scan_key());
    assert!(base.scans_like(&restyled));
    let others = [
        scanning(&["C:\\a", "D:\\"], &[".venv"], &[], Theme::Light),
        scanning(&["C:\\a"], &[], &[".venv"], Theme::Light),
        scanning(&[], &["C:\\a", ".venv"], &[], Theme::Light),
        scanning(&["C:\\a\n1\n5:.venv"], &[], &[], Theme::Light),
        scanning(&["C:\\a"], &[".venv", ""], &[], Theme::Light),
    ];
    let mut keys: Vec<String> = others.iter().map(Settings::scan_key).collect();
    keys.push(base.scan_key());
    assert_eq!(keys.iter().collect::<BTreeSet<_>>().len(), keys.len(), "{keys:?}");
    assert!(others.iter().all(|other| !base.scans_like(other)));
}

#[test]
fn rescans_default_to_every_ten_minutes_and_can_be_changed_or_turned_off() {
    let settings = Settings::default();
    assert_eq!(settings.rescan_interval(), Some(Duration::from_mins(10)));
    let mut draft = SettingsDraft::new(&settings);
    *draft.rescan_minutes_mut() = 1440;
    let daily = draft.parse().expect("valid");
    assert_eq!(daily.rescan_interval(), Some(Duration::from_hours(24)));
    *draft.rescan_mut() = false;
    let off = draft.parse().expect("valid");
    assert_eq!(off.rescan_interval(), None);
    assert!(off.scans_like(&settings), "when to rescan does not change what is scanned");
    assert_eq!(SettingsDraft::new(&off).parse(), Ok(off));
}

#[test]
fn rescan_intervals_outside_one_minute_to_one_day_are_rejected() {
    let mut draft = SettingsDraft::new(&Settings::default());
    for minutes in [0, 1441, u32::MAX] {
        *draft.rescan_minutes_mut() = minutes;
        let error = draft.parse().expect_err("out of range");
        let expected = format!("the rescan interval must be 1 to 1440 minutes, not {minutes}");
        assert_eq!(error.to_string(), expected);
    }
    *draft.rescan_minutes_mut() = 1;
    assert_eq!(
        draft.parse().map(|settings| settings.rescan_interval()),
        Ok(Some(Duration::from_mins(1)))
    );
}

#[test]
fn closing_the_window_keeps_it_running_in_the_tray_by_default_and_can_be_turned_off() {
    let settings = Settings::default();
    assert!(settings.close_to_tray());
    let mut draft = SettingsDraft::new(&settings);
    *draft.close_to_tray_mut() = false;
    let off = draft.parse().expect("valid");
    assert!(!off.close_to_tray());
    assert!(off.scans_like(&settings), "closing behaviour does not change what is scanned");
    assert_eq!(SettingsDraft::new(&off).parse(), Ok(off));
}

#[test]
fn the_scroll_map_shows_by_default_and_can_be_turned_off() {
    let settings = Settings::default();
    assert!(settings.scroll_map());
    let mut draft = SettingsDraft::new(&settings);
    *draft.scroll_map_mut() = false;
    let off = draft.parse().expect("valid");
    assert!(!off.scroll_map());
    assert!(off.scans_like(&settings), "the scroll map does not change what is scanned");
    assert_eq!(SettingsDraft::new(&off).parse(), Ok(off));
}

#[test]
fn exclude_patterns_longer_than_a_thousand_characters_are_rejected() {
    let name = "x".repeat(1000);
    let path = format!("C:\\{}", "x".repeat(997));
    drop(excluding(&name, &path).expect("at the limit"));
    let long_name = "\u{e9}".repeat(1001);
    let long_path = format!("{path}y");
    for (names, paths, pattern) in [(&*long_name, "", &long_name), ("", &*long_path, &long_path)] {
        let expected = format!(
            "invalid pattern \"{pattern}\": it has 1001 characters; shorten it to at most 1000"
        );
        assert_eq!(excluding(names, paths), Err(expected));
    }
}

#[test]
fn more_than_ten_thousand_exclude_patterns_in_a_list_are_rejected() {
    let many = |count: usize| vec!["n"; count].join("\n");
    drop(excluding(&many(10_000), &many(10_000)).expect("at the limit"));
    for (names, paths, list) in [(many(10_001), many(0), "names"), (many(0), many(10_001), "paths")]
    {
        let expected =
            format!("the excluded {list} hold 10001 patterns; remove some, at most 10000 fit");
        assert_eq!(excluding(&names, &paths), Err(expected));
    }
}

#[test]
fn exclude_lists_of_more_than_100_000_characters_are_rejected() {
    let full = vec!["[a-z]".repeat(200); 100].join(
        "
",
    );
    drop(excluding(&full, "").expect("at the limit"));
    let expected = "the excluded names hold 100001 characters; remove some, at most 100000 fit";
    assert_eq!(
        excluding(
            &format!(
                "{full}
x"
            ),
            ""
        ),
        Err(expected.to_owned())
    );
}

#[test]
fn folders_to_index_must_be_full_paths() {
    let parsed = |roots: &str| {
        let mut draft = SettingsDraft::new(&Settings::default());
        *draft.roots_mut() = roots.to_owned();
        draft.parse()
    };
    for wrong in ["docs", "C:relative", "\\rooted", "C:\\a\0b"] {
        let error = parsed(wrong).expect_err("not a full path").to_string();
        assert!(error.contains("must be a full path such as D:\\Data"), "{error}");
        assert!(error.contains(&wrong.escape_debug().to_string()), "{error}");
    }
    let right = parsed("D:\\\nD:\\Data\n\\\\server\\share\\docs\nD:/Data").expect("full paths");
    assert_eq!(right.roots().len(), 4);
}
