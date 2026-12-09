use super::{Settings, SettingsDraft, Theme};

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
