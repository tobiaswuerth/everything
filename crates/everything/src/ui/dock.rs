use core::fmt;

use eframe::egui::{Context, Popup, ViewportCommand};

use crate::system::tray::{Tray, TrayCommand};

const SHOW: [ViewportCommand; 3] =
    [ViewportCommand::Visible(true), ViewportCommand::Minimized(false), ViewportCommand::Focus];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Window {
    Exiting,
    Hidden,
    Shown,
}

pub(super) struct Dock {
    allowed: bool,
    tray: Option<Box<dyn Tray>>,
    visible: bool,
    wanted: Option<bool>,
    window: Window,
}

impl Dock {
    // Returns the outcome of showing or removing the icon whenever that was tried.
    pub(super) fn follow(
        &mut self,
        ctx: &Context,
        close_to_tray: bool,
    ) -> Option<Result<(), String>> {
        let tray = self.tray.as_ref()?;
        while let Some(command) = tray.next() {
            match command {
                TrayCommand::Show => {
                    self.window = Window::Shown;
                    reveal(ctx);
                }
                TrayCommand::Exit => {
                    self.window = Window::Exiting;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
        let wanted = close_to_tray && self.allowed && self.window != Window::Exiting;
        let outcome = (self.wanted != Some(wanted)).then(|| {
            self.wanted = Some(wanted);
            let shown = tray.set_visible(wanted);
            self.visible = wanted && shown.is_ok();
            shown
        });
        if self.visible && ctx.input(|input| input.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            let _hidden = self.hide(ctx);
        }
        outcome
    }

    // Whether the window is hidden in the tray: eframe then runs only the app's logic, on the
    // input of the last frame shown.
    pub(super) fn hidden(&self) -> bool {
        self.window == Window::Hidden
    }

    // Hides the window in the tray where its icon shows, and tells whether it did. Its menus close:
    // one left open in a hidden window would hold the list still until the window is shown again.
    pub(super) fn hide(&mut self, ctx: &Context) -> bool {
        if self.visible {
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            Popup::close_all(ctx);
            self.window = Window::Hidden;
        }
        self.visible
    }

    pub(super) const fn new(tray: Option<Box<dyn Tray>>, allowed: bool) -> Self {
        Self { allowed, tray, visible: false, wanted: None, window: Window::Shown }
    }

    // Whether the window is out of sight on purpose: hidden in the tray, or started off screen for
    // automated checks, which it never leaves.
    pub(super) fn out_of_sight(&self) -> bool {
        self.hidden() || !self.allowed
    }

    // A second start asks for the window; a window started hidden for automated checks stays so.
    pub(super) fn show(&mut self, ctx: &Context) {
        if self.allowed {
            self.window = Window::Shown;
            reveal(ctx);
        }
    }
}

impl fmt::Debug for Dock {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Dock")
            .field("allowed", &self.allowed)
            .field("tray", &self.tray.is_some())
            .field("visible", &self.visible)
            .field("wanted", &self.wanted)
            .field("window", &self.window)
            .finish()
    }
}

fn reveal(ctx: &Context) {
    for step in SHOW {
        ctx.send_viewport_cmd(step);
    }
}
