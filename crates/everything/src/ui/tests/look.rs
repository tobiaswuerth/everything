use eframe::App as _;
use eframe::egui::epaint::Shape;
use eframe::egui::{Color32, FontFamily, Theme, Visuals};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

use super::{EverythingApp, app, fixture, open, prepare, settle, store};
use crate::domain::settings::{Settings, SettingsDraft, Theme as StoredTheme};
use crate::system::fonts::windows_fonts;
use crate::system::win32::HiddenWindow;
use crate::test_support::{InlineSpawner, tree, write_file};
use crate::ui::Start;
use crate::ui::start::title_bar;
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

fn rect_fills(shapes: &[Shape]) -> Vec<Color32> {
    shapes
        .iter()
        .flat_map(|shape| {
            if let Shape::Vec(inner) = shape {
                rect_fills(inner)
            } else if let Shape::Rect(rect) = shape {
                vec![rect.fill]
            } else {
                Vec::new()
            }
        })
        .collect()
}

#[test]
fn the_first_frame_is_painted_in_the_stored_theme_whatever_the_system_uses() {
    for (system, stored, wanted) in [
        (Theme::Dark, StoredTheme::Light, Theme::Light),
        (Theme::Light, StoredTheme::Dark, Theme::Dark),
    ] {
        let dir = fixture();
        let mut draft = SettingsDraft::new(&Settings::default());
        *draft.roots_mut() = dir.path().join("data").display().to_string();
        *draft.theme_mut() = stored;
        store(dir.path())
            .save(&Settings::default(), &draft.parse().expect("valid"))
            .expect("saves");
        let app = app(dir.path(), Box::new(InlineSpawner), Start::Normal);
        let harness = Harness::builder()
            .with_theme(system)
            .with_max_steps(0)
            .build_eframe(move |_creation| app);
        let shapes: Vec<Shape> =
            harness.output().shapes.iter().map(|clipped| clipped.shape.clone()).collect();
        let painted = rect_fills(&shapes);
        let own = harness.ctx.style_of(wanted).visuals.panel_fill;
        let stock = if system == Theme::Dark { Visuals::dark() } else { Visuals::light() };
        assert!(painted.contains(&own), "{wanted:?}: the stored theme's palette");
        assert!(!painted.contains(&stock.panel_fill), "{wanted:?}: not the system's stock palette");
        assert!(!painted.contains(&harness.ctx.style_of(system).visuals.panel_fill), "{wanted:?}");
    }
}

#[test]
fn what_no_frame_covers_shows_the_background_of_the_theme() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let harness = open(dir.path());
    for theme in [Theme::Light, Theme::Dark] {
        let visuals = &harness.ctx.style_of(theme).visuals;
        let cleared = harness.state().clear_color(visuals);
        assert_eq!(cleared, visuals.panel_fill.to_normalized_gamma_f32(), "{theme:?}");
    }
}

#[test]
fn the_title_bar_takes_the_stored_theme() {
    let window = HiddenWindow::new();
    title_bar(&window, StoredTheme::Dark);
    assert!(window.dark());
    title_bar(&window, StoredTheme::Light);
    assert!(!window.dark());
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let started = app(dir.path(), Box::new(InlineSpawner), Start::Normal);
    let mut windowless = Harness::new_eframe(move |creation| {
        title_bar(creation, StoredTheme::Dark);
        started
    });
    settle(&mut windowless);
    assert!(
        windowless.query_by_label("Settings").is_some(),
        "a window without one starts as usual"
    );
}
