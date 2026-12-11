mod dock;
mod edge;
mod format;
mod indexing;
mod map;
mod removal;
mod saved;
mod scale;
mod settings;
mod start;
mod strip;
mod table;
mod theme;
mod tile;

use alloc::sync::Arc;
use std::path::Path;

use eframe::egui::{
    Button, CentralPanel, Context, Event, Memory, Panel, Popup, Response, TextEdit, Ui,
    ViewportCommand, Visuals,
};

use crate::app::clock::Clock;
use crate::app::controller::Controller;
use crate::app::indexer::BUSY_POLL;
use crate::app::measure::Measurer;
use crate::app::notes::Notes;
use crate::app::removal::Removals;
use crate::domain::index::EntryId;
use crate::domain::layout::MapChange;
use crate::domain::order;
use crate::domain::search;
use crate::domain::snapshot::Snapshot;
use crate::system::desktop::Desktop;
use crate::system::instance::Summons;
use crate::system::tray::Tray;
use dock::Dock;
use format::{Formatter, count};
use map::Map;
use removal::Removing;
pub(crate) use saved::Layouts;
use saved::SavedLayout;
use settings::Draft;
use strip::Scroll;
use table::RowAction;

#[cfg(test)]
mod tests;

pub(crate) use start::launch;

const APP_NAME: &str = "everything";
const LINE_BREAK: &str = "\r\n";
const MAX_LISTED_UNREADABLE: usize = 20;
const MAX_MESSAGE_CHARS: usize = 300;
const OFF_SCREEN: [f32; 2] = [-32_000.0, -32_000.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Start {
    Hidden,
    Minimized,
    Normal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Startup {
    FirstFrame,
    Minimize,
    Shown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Concern {
    Fonts,
    Layout,
    Removal,
    Shell,
    Tray,
}

pub(crate) struct Platform {
    clock: Arc<dyn Clock>,
    desktop: Box<dyn Desktop>,
    measurer: Measurer,
    removals: Removals,
    summons: Box<dyn Summons>,
    tray: Option<Box<dyn Tray>>,
}

#[derive(Debug)]
pub(crate) struct EverythingApp {
    clock: Arc<dyn Clock>,
    controller: Controller,
    desktop: Box<dyn Desktop>,
    dock: Dock,
    draft: Option<Draft>,
    formatter: Formatter,
    list_keys: bool,
    map: Map,
    notes: Notes<Concern>,
    query: String,
    removing: Removing,
    saved: SavedLayout,
    // What the strip beside the list asked it to do on the next frame.
    scroll: Option<Scroll>,
    startup: Startup,
    styled: bool,
    summons: Box<dyn Summons>,
}

impl EverythingApp {
    pub(crate) fn new(
        mut controller: Controller,
        layouts: Layouts,
        formatter: Formatter,
        start: Start,
        platform: Platform,
    ) -> Self {
        let startup = match start {
            Start::Minimized => Startup::FirstFrame,
            Start::Hidden | Start::Normal => Startup::Shown,
        };
        let (saved, problem) = SavedLayout::new(layouts);
        let mut notes = Notes::default();
        notes.set(Concern::Layout, problem);
        controller.results_mut().sort_as(saved.current().sort());
        Self {
            clock: platform.clock,
            controller,
            desktop: platform.desktop,
            dock: Dock::new(platform.tray, start != Start::Hidden),
            draft: None,
            formatter,
            saved,
            scroll: None,
            list_keys: false,
            map: Map::new(platform.measurer),
            notes,
            query: String::new(),
            removing: Removing::new(platform.removals),
            startup,
            styled: false,
            summons: platform.summons,
        }
    }

    fn perform(&mut self, context: &Context, action: RowAction) {
        if let RowAction::Filter(id) = action {
            filter_to(&mut self.controller, &mut self.query, id);
            return;
        }
        let (snapshot, rows, selection) = self.controller.results_mut().view();
        let lines = |part: fn(&Snapshot, EntryId) -> String| {
            let selected = selection.ordered(rows);
            selected.into_iter().map(|id| part(snapshot, id)).collect::<Vec<_>>().join(LINE_BREAK)
        };
        let started = match action {
            RowAction::CopyNames => {
                context.copy_text(lines(|entries, id| entries.name(id).to_owned()));
                None
            }
            RowAction::CopyPaths => {
                context.copy_text(lines(|entries, id| search::quoted(entries.path(id))));
                None
            }
            RowAction::Open(id) => Some(self.desktop.open(Path::new(&snapshot.path(id)))),
            RowAction::Picked => {
                self.list_keys = true;
                context.memory_mut(Memory::stop_text_input);
                None
            }
            RowAction::Reveal(id) => Some(self.desktop.reveal(Path::new(&snapshot.path(id)))),
            RowAction::Filter(_) => None,
        };
        if let Some(outcome) = started {
            let problem = outcome.err().map(|error| format!("could not start Explorer: {error}"));
            self.notes.set(Concern::Shell, problem);
        }
    }

    fn search_bar(&mut self, ui: &mut Ui) {
        if ui.button("Settings").clicked() {
            let settings = self.controller.settings();
            let _open: &mut Draft = self.draft.get_or_insert_with(|| Draft::new(settings));
        }
        indexing::show(ui, &mut self.controller);
        let map = self.saved.current().map().shown();
        if ui.add(Button::selectable(map, "Size map").frame_when_inactive(true)).clicked() {
            self.saved.current_mut().map_mut().change(MapChange::Shown(!map));
        }
        let dialog = self.draft.is_some() || self.removing.asking();
        let (response, list_keys) = search_field(ui, &mut self.query, self.list_keys, dialog);
        self.list_keys = list_keys;
        if response.changed() {
            self.controller.results_mut().set_query(&self.query);
        }
    }

    fn settings_window(&mut self, context: &Context) {
        if let Some(draft) = self.draft.as_mut()
            && settings::show(context, draft, &mut self.controller)
        {
            self.draft = None;
        }
    }

    fn status_bar(&self, ui: &mut Ui) {
        let results = self.controller.results();
        let shown = format!("{} objects", count(results.rows().len()));
        let mut parts = match (self.controller.indexer().scanned(), results.generation()) {
            (None, _) => vec![shown],
            (Some(entries), 0) => {
                vec![format!("Indexing\u{2026} {} entries so far", count(entries))]
            }
            (Some(entries), _) => {
                vec![shown, format!("updating the index\u{2026} {} entries so far", count(entries))]
            }
        };
        let unreadable = self.controller.unreadable();
        if !unreadable.is_empty() {
            parts.push(format!("{} not readable", count(unreadable.len())));
        }
        parts.extend(self.controller.notes().map(clipped));
        parts.extend(self.notes.lines().map(clipped));
        let listed: Vec<&str> =
            unreadable.iter().take(MAX_LISTED_UNREADABLE).map(String::as_str).collect();
        let label = ui.label(parts.join(" | "));
        if !listed.is_empty() {
            drop(label.on_hover_text(listed.join("\n")));
        }
    }

    fn with_problems(mut self, fonts: Option<String>, tray: Option<String>) -> Self {
        self.notes.set(Concern::Fonts, fonts);
        self.notes.set(Concern::Tray, tray);
        self
    }
}

impl eframe::App for EverythingApp {
    // eframe's near-black would show wherever a frame does not cover the window, such as while it
    // is resized.
    fn clear_color(&self, visuals: &Visuals) -> [f32; 4] {
        visuals.panel_fill.to_normalized_gamma_f32()
    }

    // The time comes from the clock: eframe runs only this logic for a minimized or hidden
    // window, without a frame that would advance egui's own input time.
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        let close_to_tray = self.controller.settings().close_to_tray();
        if let Some(outcome) = self.dock.follow(ctx, close_to_tray) {
            self.notes.set(Concern::Tray, outcome.err());
        }
        if self.summons.asked() {
            self.dock.show(ctx);
        }
        self.removing.report(&mut self.notes);
        let held = held(ctx, self.dock.hidden());
        let next = if held { Some(BUSY_POLL) } else { self.controller.poll(self.clock.now()) };
        if let Some(wait) = next {
            ctx.request_repaint_after(wait);
        }
    }

    // A window closed while it was still moving keeps its last place.
    fn on_exit(&mut self) {
        if let Some(outcome) = self.saved.flush() {
            self.notes.set(Concern::Layout, outcome.err());
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.startup = started(self.startup, ui.ctx());
        if !self.styled {
            theme::install(ui.ctx());
            self.styled = true;
        }
        theme::apply(ui.ctx(), self.controller.settings().theme());
        let bar = theme::bar(ui);
        drop(
            Panel::top("search")
                .frame(bar)
                .show(ui, |top| top.horizontal(|row| self.search_bar(row))),
        );
        drop(Panel::bottom("status").frame(bar).show(ui, |bottom| self.status_bar(bottom)));
        let mapped = self.controller.settings().scroll_map();
        let layout = self.saved.current_mut();
        let shown = (&mut self.query, self.clock.now(), strip::room_for_map(ui, mapped));
        let reveal = self.map.show(ui, layout.map_mut(), self.controller.results_mut(), shown);
        let place = strip::reserve(ui, mapped, layout.list_mut());
        let (sort, action, body) = CentralPanel::default()
            .frame(theme::list(ui))
            .show(ui, |central| {
                table::show(
                    central,
                    self.controller.results_mut(),
                    self.saved.current_mut(),
                    &self.formatter,
                    (reveal, self.scroll.take()),
                )
            })
            .inner;
        self.scroll = scale::strip(ui, (place, &body), self.controller.results(), &self.formatter);
        if self.scroll.is_some() {
            ui.ctx().request_repaint();
        }
        if let Some(column) = sort {
            let next = order::clicked(self.controller.results().sort(), column);
            self.controller.results_mut().sort_as(next);
            self.saved.current_mut().sort_as(next);
        }
        if let Some(chosen) = action {
            self.perform(&ui.ctx().clone(), chosen);
        }
        let keys = self.list_keys && self.draft.is_none();
        self.removing.show(&ui.ctx().clone(), keys, self.controller.results_mut(), &mut self.notes);
        let now = self.clock.now();
        self.saved.follow_window(&ui.ctx().clone(), now, self.dock.out_of_sight());
        if let Some(outcome) = self.saved.persist(&ui.ctx().clone(), now) {
            self.notes.set(Concern::Layout, outcome.err());
        }
        self.settings_window(&ui.ctx().clone());
    }
}

// A minimized start shows one frame first, so that the window has drawn something, then minimizes.
fn started(startup: Startup, ctx: &Context) -> Startup {
    match startup {
        Startup::Shown => Startup::Shown,
        Startup::FirstFrame => {
            ctx.request_repaint();
            Startup::Minimize
        }
        Startup::Minimize => {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
            Startup::Shown
        }
    }
}

fn clipped(text: &str) -> String {
    let mut characters = text.chars();
    let mut shown: String = characters.by_ref().take(MAX_MESSAGE_CHARS).collect();
    if characters.next().is_some() {
        shown.push('\u{2026}');
    }
    shown
}

// Searches for what lies in the folder the entry is, or lies in, as if it had been typed.
fn filter_to(controller: &mut Controller, query: &mut String, id: EntryId) {
    *query = search::within(controller.results().snapshot(), id);
    controller.results_mut().set_query(query);
}

// The search box has the keys unless the list, a dialog or another field has them, and typing
// while the list has them goes on with the search, as before a row was clicked. Returns whether the
// list keeps them.
fn search_field(
    ui: &mut Ui,
    query: &mut String,
    list_keys: bool,
    dialog: bool,
) -> (Response, bool) {
    let id = ui.make_persistent_id("search");
    let typed = ui.input(|input| input.events.iter().any(|event| matches!(event, Event::Text(_))));
    if list_keys && typed && !dialog && unfocused(ui) {
        ui.memory_mut(|memory| memory.request_focus(id));
    }
    let field = TextEdit::singleline(query).id(id).hint_text("Search");
    let response = ui.add(field.desired_width(f32::INFINITY));
    let kept = list_keys && !response.has_focus();
    if !dialog && !kept && unfocused(ui) {
        response.request_focus();
    }
    (response, kept)
}

fn unfocused(ui: &Ui) -> bool {
    ui.memory(|memory| memory.focused().is_none())
}

// egui maps a press or release to the row that the frame before showed at that spot, so the list
// holds still while a button is down and in the frame it is released, and while a menu is open.
// A minimized or hidden window takes no clicks, its pointer state may be stale, and a menu left
// open in it would hold the list until the window is shown again.
fn held(ctx: &Context, hidden: bool) -> bool {
    if hidden || ctx.input(|input| input.viewport().minimized == Some(true)) {
        Popup::close_all(ctx);
        return false;
    }
    let pointing = ctx.input(|input| input.pointer.any_down() || input.pointer.any_released());
    pointing || Popup::is_any_open(ctx)
}
