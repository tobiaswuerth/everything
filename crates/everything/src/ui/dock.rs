use core::fmt;

use eframe::egui::{Context, ViewportCommand};

use crate::system::tray::{Tray, TrayCommand};

const SHOW: [ViewportCommand; 3] =
    [ViewportCommand::Visible(true), ViewportCommand::Minimized(false), ViewportCommand::Focus];

pub(super) struct Dock {
    allowed: bool,
    exiting: bool,
    tray: Option<Box<dyn Tray>>,
    visible: bool,
    wanted: Option<bool>,
}

impl Dock {
    pub(super) fn follow(&mut self, ctx: &Context, close_to_tray: bool) -> Option<String> {
        let tray = self.tray.as_ref()?;
        while let Some(command) = tray.next() {
            match command {
                TrayCommand::Show => SHOW.into_iter().for_each(|step| ctx.send_viewport_cmd(step)),
                TrayCommand::Exit => {
                    self.exiting = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
        let wanted = close_to_tray && self.allowed && !self.exiting;
        let mut problem = None;
        if self.wanted != Some(wanted) {
            self.wanted = Some(wanted);
            self.visible = match tray.set_visible(wanted) {
                Ok(()) => wanted,
                Err(error) => {
                    problem = Some(error);
                    false
                }
            };
        }
        if self.visible && ctx.input(|input| input.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        }
        problem
    }

    pub(super) const fn new(tray: Option<Box<dyn Tray>>, allowed: bool) -> Self {
        Self { allowed, exiting: false, tray, visible: false, wanted: None }
    }
}

impl fmt::Debug for Dock {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Dock")
            .field("allowed", &self.allowed)
            .field("exiting", &self.exiting)
            .field("tray", &self.tray.is_some())
            .field("visible", &self.visible)
            .field("wanted", &self.wanted)
            .finish()
    }
}
