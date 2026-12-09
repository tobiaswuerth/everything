use alloc::collections::BTreeSet;

use super::{Settings, SettingsDraft, Theme};

fn owned(items: &[&str]) -> Vec<String> {
    items.iter().map(|&item| item.to_owned()).collect()
}

fn scanning(roots: &[&str], names: &[&str], paths: &[&str], theme: Theme) -> Settings {
    Settings {
        exclude_names: owned(names),
        exclude_paths: owned(paths),
        roots: owned(roots),
        theme,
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
