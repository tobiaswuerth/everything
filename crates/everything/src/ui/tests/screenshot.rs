// The README's screenshot: a window over a made-up folder, so that it shows nothing of a real disk.
// Run with UPDATE_SNAPSHOTS=1 to write docs/screenshot.png again after the window changed.

use alloc::sync::Arc;
use std::collections::HashMap;
use std::path::Path;

use eframe::App as _;
use eframe::egui::{Color32, Theme, ecolor};
use egui_kittest::{Harness, SnapshotOptions, image_snapshot_options};

use super::{EverythingApp, app_with, layouts, platform, store};
use crate::app::indexer::Indexer;
use crate::domain::index::{EntryId, Index, IndexBuilder, Meta, NAMES_BUDGET, SEPARATOR};
use crate::domain::layout::{Layout, MapChange};
use crate::domain::settings::{Settings, SettingsDraft, Theme as StoredTheme};
use crate::system::cache::IndexCache;
use crate::system::fonts::windows_fonts;
use crate::test_support::{FakeClock, FakeWatcher, FixedScanner, InlineSpawner, RecordingDesktop};
use crate::ui::Start;
use crate::ui::theme;

const ROOT: &str = r"D:\everything-demo";
// 2026-11-01 00:00 UTC.
const NOVEMBER: i64 = 1_793_491_200;
const KB: u64 = 1024;
const MB: u64 = 1024 * 1024;

// Folders before what they hold, each with the day of November and the hour it was last changed.
const DEMO: [(&str, u64, i64, i64); 33] = [
    ("Documents", 0, 30, 18),
    (r"Documents\Budget 2026.xlsx", 47 * KB, 2, 9),
    (r"Documents\Meeting notes.docx", 18 * KB, 3, 14),
    (r"Documents\Project plan.pdf", 1_380 * KB, 4, 10),
    (r"Documents\Contracts", 0, 6, 0),
    (r"Documents\Contracts\Lease agreement.pdf", 393 * KB, 6, 0),
    (r"Documents\Contracts\Service contract.pdf", 512 * KB, 5, 16),
    ("Downloads", 0, 20, 12),
    (r"Downloads\installer.zip", 81 * MB, 19, 7),
    (r"Downloads\manual.pdf", 891 * KB, 20, 12),
    (r"Downloads\dataset.csv", 24 * MB, 17, 21),
    ("Music", 0, 13, 6),
    (r"Music\Album", 0, 13, 6),
    (r"Music\Album\01 Intro.mp3", 5_400 * KB, 12, 1),
    (r"Music\Album\02 Morning.mp3", 7_650 * KB, 13, 6),
    (r"Music\Album\03 Evening.mp3", 6_270 * KB, 13, 6),
    ("Photos", 0, 10, 20),
    (r"Photos\Holiday", 0, 8, 10),
    (r"Photos\Holiday\beach-001.jpg", 3_720 * KB, 7, 5),
    (r"Photos\Holiday\beach-002.jpg", 3_570 * KB, 8, 10),
    (r"Photos\Holiday\beach-003.jpg", 3_800 * KB, 8, 10),
    (r"Photos\Holiday\sunset.jpg", 4_300 * KB, 8, 19),
    (r"Photos\Family", 0, 10, 20),
    (r"Photos\Family\birthday.jpg", 2_880 * KB, 10, 20),
    (r"Photos\Family\garden.jpg", 2_460 * KB, 9, 15),
    ("Projects", 0, 18, 2),
    (r"Projects\notes.md", 2 * KB, 18, 2),
    (r"Projects\website", 0, 16, 21),
    (r"Projects\website\app.js", 15 * KB, 16, 21),
    (r"Projects\website\index.html", 6 * KB, 14, 11),
    (r"Projects\game", 0, 15, 8),
    (r"Projects\game\assets.pak", 38 * MB, 15, 8),
    (r"Projects\game\game.exe", 12 * MB, 15, 8),
];

fn at(day: i64, hour: i64) -> i64 {
    NOVEMBER
        .saturating_add(day.saturating_sub(1).saturating_mul(86_400))
        .saturating_add(hour.saturating_mul(3_600))
}

fn demo_index() -> Index {
    let mut builder = IndexBuilder::new(NAMES_BUDGET);
    let root = builder.push(None, ROOT, Meta::dir(at(30, 18))).expect("the root fits");
    let mut folders: HashMap<&str, EntryId> = HashMap::new();
    for (path, size, day, hour) in DEMO {
        let (parent, name) = path.rsplit_once(SEPARATOR).map_or((root, path), |(folder, name)| {
            (*folders.get(folder).expect("folders come before what they hold"), name)
        });
        let meta =
            if size == 0 { Meta::dir(at(day, hour)) } else { Meta::file(size, at(day, hour)) };
        let id = builder.push(Some(parent), name, meta).expect("the demo fits");
        let _earlier = folders.insert(path, id);
    }
    builder.finish()
}

// Settings that index the demo folder, and a layout that shows the size map beside columns as wide
// as the list.
fn prepare_demo(dir: &Path) {
    let mut draft = SettingsDraft::new(&Settings::default());
    *draft.roots_mut() = ROOT.to_owned();
    *draft.theme_mut() = StoredTheme::Light;
    let settings = draft.parse().expect("valid");
    store(dir).save(&Settings::default(), &settings).expect("saves");
    let mut layout = Layout::default();
    layout.map_mut().change(MapChange::Shown(true));
    layout.list_mut().set_fit_columns(true);
    layouts(dir).save(&layout).expect("saves");
}

// The window at rest once its scan has found the made-up folder, following changes live.
fn demo_window(dir: &Path) -> Harness<'static, EverythingApp> {
    let clock = FakeClock::default();
    let (cache, scanner) =
        (IndexCache::in_dir(&dir.join("appdata")), Arc::new(FixedScanner::new(demo_index())));
    let watcher = Box::new(FakeWatcher::default());
    let shared = Arc::new(clock.clone());
    let indexer =
        Indexer::new((cache, scanner), Box::new(InlineSpawner), watcher, shared, NAMES_BUDGET);
    let shown = platform(RecordingDesktop::default(), None, &clock);
    let app = app_with(dir, indexer, Start::Normal, shown);
    let mut harness =
        Harness::builder().with_size([1400.0, 700.0]).with_theme(Theme::Light).wgpu().build_eframe(
            move |creation| {
                let (files, problem) = windows_fonts().into_parts();
                assert_eq!(problem, None);
                theme::install_fonts(&creation.egui_ctx, files);
                app
            },
        );
    for _frame in 0..8_u32 {
        harness.step();
    }
    harness
}

#[test]
fn the_readme_shows_the_window_with_its_size_map() {
    let dir = tempfile::tempdir().expect("temporary folder");
    prepare_demo(dir.path());
    let mut harness = demo_window(dir.path());
    let mut frame = harness.render().expect("renders");
    // The renderer clears to transparent where the window clears to the app's clear colour, which
    // shows wherever no panel paints. The colour is in gamma space already: bytes only scale it.
    let style = harness.ctx.global_style();
    let cleared = harness.state().clear_color(&style.visuals);
    let background = premultiplied(cleared.map(ecolor::linear_u8_from_linear_f32));
    let (pixels, _rest) = frame.as_chunks_mut::<4>();
    for pixel in pixels {
        *pixel = background.blend(premultiplied(*pixel)).to_array();
    }
    assert!(
        frame.pixels().all(|pixel| pixel.0[3] == u8::MAX),
        "the window has no see-through pixel"
    );
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
    image_snapshot_options(&frame, "screenshot", &SnapshotOptions::new().output_path(docs));
}

const fn premultiplied([red, green, blue, alpha]: [u8; 4]) -> Color32 {
    Color32::from_rgba_premultiplied(red, green, blue, alpha)
}
