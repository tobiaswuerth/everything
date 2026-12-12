use core::time::Duration;

use eframe::egui::Context;

use crate::domain::layout::Layout;
use crate::domain::placement::Placement;
use crate::system::store::{LayoutStore, StoreError};

// How long the window must hold still before its place is saved, so that dragging an edge writes
// the layout once.
const SETTLE: Duration = Duration::from_millis(500);

// The layout store and what it held when the app started, which the window opens with.
#[derive(Debug)]
pub(crate) struct Layouts {
    loaded: Result<Layout, StoreError>,
    store: LayoutStore,
}

impl Layouts {
    pub(crate) fn load(store: LayoutStore) -> Self {
        Self { loaded: store.load(), store }
    }

    pub(super) fn window(&self) -> Placement {
        self.loaded.as_ref().map_or_else(|_| Placement::default(), Layout::window)
    }
}

// The window's layout as shown and as last saved: a change is saved once no button is held and
// the window has held still, and at exit. Each save reports whether it failed; a layout that
// failed to save is tried again with the next change and at exit, not on every frame.
#[derive(Debug)]
pub(super) struct SavedLayout {
    failed: Option<Layout>,
    layout: Layout,
    // When the window last moved or changed size, while that is not saved yet.
    moved: Option<Duration>,
    saved: Layout,
    store: LayoutStore,
}

impl SavedLayout {
    pub(super) const fn current(&self) -> &Layout {
        &self.layout
    }

    pub(super) const fn current_mut(&mut self) -> &mut Layout {
        &mut self.layout
    }

    // Saves what is not saved yet, as the window closes.
    pub(super) fn flush(&mut self) -> Option<Result<(), String>> {
        (self.layout != self.saved).then(|| self.save())
    }

    // Follows where the window is shown and how big, as Windows reports it: not while it is
    // minimized or out of sight, in the tray or off screen, where it keeps the place it had shown.
    pub(super) fn follow_window(&mut self, context: &Context, now: Duration, hidden: bool) {
        let shown = context.input(|input| {
            let info = input.viewport();
            let state = (info.minimized != Some(true) && !hidden, info.maximized == Some(true));
            info.outer_rect.zip(info.inner_rect).zip(Some(state))
        });
        let Some(((outer, inner), (normal, maximized))) = shown else { return };
        if !normal {
            return;
        }
        let before = self.layout.window();
        let window = self.layout.window_mut();
        window.follow([outer.min.x, outer.min.y], [inner.width(), inner.height()], maximized);
        if *window != before {
            self.moved = Some(now);
        }
    }

    // The layout loaded at the start, or the default one and why the file did not load.
    pub(super) fn new(layouts: Layouts) -> (Self, Option<String>) {
        let (layout, problem) = match layouts.loaded {
            Ok(layout) => (layout, None),
            Err(error) => (Layout::default(), Some(error.to_string())),
        };
        let saved =
            Self { failed: None, saved: layout.clone(), layout, moved: None, store: layouts.store };
        (saved, problem)
    }

    // Saves a changed layout once no button is held and the window has held still.
    pub(super) fn persist(
        &mut self,
        context: &Context,
        now: Duration,
    ) -> Option<Result<(), String>> {
        let unchanged = self.layout == self.saved || self.failed.as_ref() == Some(&self.layout);
        if unchanged || context.input(|input| input.pointer.any_down()) {
            return None;
        }
        let due = self.moved.map(|at| at.saturating_add(SETTLE));
        if let Some(left) = due.and_then(|at| at.checked_sub(now)).filter(|left| !left.is_zero()) {
            context.request_repaint_after(left);
            return None;
        }
        Some(self.save())
    }

    fn save(&mut self) -> Result<(), String> {
        self.moved = None;
        match self.store.save(&self.layout) {
            Ok(()) => {
                self.saved = self.layout.clone();
                self.failed = None;
                Ok(())
            }
            Err(error) => {
                self.failed = Some(self.layout.clone());
                Err(error.to_string())
            }
        }
    }
}
