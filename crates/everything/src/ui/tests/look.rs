use eframe::egui::{FontFamily, Theme, Visuals};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

use super::{EverythingApp, app, fixture, open, prepare, settle};
use crate::system::fonts::windows_fonts;
use crate::test_support::{InlineSpawner, tree, write_file};
use crate::ui::Start;
use crate::ui::theme;

const NAMES: [&str; 3] = [
    "\u{5831}\u{544a}\u{66f8}.txt",
    "\u{bcf4}\u{ace0}\u{c11c}.txt",
    "\u{930}\u{93f}\u{92a}\u{94b}\u{930}\u{94d}\u{91f}.txt",
];

fn with_names(install: fn(&eframe::CreationContext<'_>)) -> Harness<'static, EverythingApp> {
    let entries: Vec<String> = NAMES.iter().map(|name| format!("data/{name}")).collect();
    let dir = tree(&entries.iter().map(String::as_str).collect::<Vec<_>>());
    prepare(dir.path(), &[&dir.path().join("data")]);
    let app = app(dir.path(), Box::new(InlineSpawner), Start::Normal);
    let mut harness = Harness::new_eframe(move |creation| {
        install(creation);
        let _keep = &dir;
        app
    });
    settle(&mut harness);
    harness
}

#[test]
fn names_in_other_scripts_are_drawn_with_the_windows_fallback_fonts() {
    let harness = with_names(|creation| {
        let (files, problem) = windows_fonts().into_parts();
        assert_eq!(problem, None);
        theme::install_fonts(&creation.egui_ctx, files);
    });
    for name in NAMES {
        assert!(harness.query_by_label(name).is_some(), "{name} is listed");
    }
    let first = harness.ctx.fonts(|fonts| {
        fonts
            .definitions()
            .families
            .get(&FontFamily::Proportional)
            .and_then(|family| family.first())
            .cloned()
    });
    assert_eq!(first.as_deref(), Some("Segoe UI"), "Latin text uses Segoe UI");
}

#[test]
fn both_palettes_are_installed_and_list_text_is_not_selectable() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let harness = open(dir.path());
    for (theme, stock) in [(Theme::Light, Visuals::light()), (Theme::Dark, Visuals::dark())] {
        let style = harness.ctx.style_of(theme);
        assert!(!style.interaction.selectable_labels, "{theme:?}: clicks select rows, not text");
        assert_ne!(style.visuals.panel_fill, stock.panel_fill, "{theme:?}: own palette");
    }
}

#[test]
fn font_and_tray_problems_and_a_damaged_layout_file_are_all_reported() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let fonts = "could not read fonts: segoeui.ttf (access denied)";
    let tray = "could not create the tray icon: no shell";
    let started = || {
        let fresh = app(dir.path(), Box::new(InlineSpawner), Start::Normal);
        let noticed = fresh.with_problems(Some(fonts.to_owned()), Some(tray.to_owned()));
        let mut harness = Harness::new_eframe(move |_creation| noticed);
        settle(&mut harness);
        harness
    };
    assert!(started().query_by_label_contains(&format!("{fonts} | {tray}")).is_some());
    write_file(&dir.path().join("appdata").join("layout.toml"), b"columns = 5\n");
    let damaged = started();
    for problem in [fonts, "layout.toml is not valid", tray] {
        assert!(damaged.query_by_label_contains(problem).is_some(), "{problem}");
    }
}
