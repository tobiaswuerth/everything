use std::path::PathBuf;

use eframe::egui::{Context, Id, Key, Modal, Ui};

use super::Concern;
use super::format::count;
use super::theme;
use crate::app::notes::Notes;
use crate::app::removal::Removals;
use crate::app::results::Results;
use crate::domain::outermost::outermost;
use crate::system::remove::Removal;

const NAMED: usize = 5;

// What the dialog asks about: the selected rows, without what a selected folder holds.
#[derive(Debug)]
struct Asking {
    how: Removal,
    names: Vec<String>,
    // The frame that opened the question: a window that lags gets several keys in one frame, and
    // an Enter that came with the Delete would answer a question never seen.
    opened: u64,
    paths: Vec<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    Cancel,
    Delete,
}

// Delete asks before it moves the selected rows to the Recycle Bin and Shift+Delete before it
// deletes them for good, unless a text field has the keys. The rows go once the deletion is
// reported, as with any change on disk; how a deletion went shows in the status bar.
#[derive(Debug)]
pub(super) struct Removing {
    asking: Option<Asking>,
    removals: Removals,
}

impl Removing {
    // Whether the question is open: it holds the keys like any dialog.
    pub(super) const fn asking(&self) -> bool {
        self.asking.is_some()
    }

    pub(super) const fn new(removals: Removals) -> Self {
        Self { asking: None, removals }
    }

    // Before the frame is drawn, so that the status bar shows how the deletions went. One that went
    // through clears what an earlier one said, but not what one that finished alongside it said.
    pub(super) fn report(&self, notes: &mut Notes<Concern>) {
        let mut reported = None;
        while let Some((how, _count, answer)) = self.removals.finished() {
            let problem = answer.err().map(|error| failed(how, &error));
            reported = Some(problem.or_else(|| reported.flatten()));
        }
        if let Some(problem) = reported {
            notes.set(Concern::Removal, problem);
        }
    }

    // The list has the keys once a row was clicked, until the search box has them again.
    pub(super) fn show(
        &mut self,
        ctx: &Context,
        list_keys: bool,
        results: &mut Results,
        notes: &mut Notes<Concern>,
    ) {
        if self.asking.is_none() {
            let opened = ctx.cumulative_frame_nr();
            self.asking = pressed(ctx, list_keys).and_then(|how| asked(results, how, opened));
        }
        let Some(asking) = self.asking.as_ref() else { return };
        let Some(answer) = dialog(ctx, asking) else { return };
        if answer == Answer::Delete {
            let started = self.removals.start(asking.paths.clone(), asking.how);
            notes.set(Concern::Removal, started.err());
        }
        self.asking = None;
    }
}

fn pressed(ctx: &Context, list_keys: bool) -> Option<Removal> {
    let keys = list_keys && !ctx.egui_wants_keyboard_input();
    ctx.input(|input| {
        let how = if input.modifiers.shift { Removal::Permanent } else { Removal::Recycle };
        (keys && input.key_pressed(Key::Delete)).then_some(how)
    })
}

fn asked(results: &mut Results, how: Removal, opened: u64) -> Option<Asking> {
    let (snapshot, rows, selection) = results.view();
    let chosen = outermost(snapshot, &selection.ordered(rows));
    let names = chosen.iter().take(NAMED).map(|&id| snapshot.name(id).to_owned()).collect();
    let paths: Vec<PathBuf> = chosen.iter().map(|&id| PathBuf::from(snapshot.path(id))).collect();
    (!paths.is_empty()).then_some(Asking { how, names, opened, paths })
}

fn dialog(ctx: &Context, asking: &Asking) -> Option<Answer> {
    let shown = Modal::new(Id::unique("removal")).show(ctx, |ui| {
        drop(ui.label(question(asking)));
        listed(ui, asking);
        drop(ui.separator());
        ui.horizontal(|row| buttons(row, asking.how)).inner
    });
    let recycling = asking.how == Removal::Recycle && ctx.cumulative_frame_nr() > asking.opened;
    let entered = recycling && ctx.input(|input| input.key_pressed(Key::Enter));
    let closed = shown.should_close().then_some(Answer::Cancel);
    shown.inner.or_else(|| entered.then_some(Answer::Delete)).or(closed)
}

fn question(asking: &Asking) -> String {
    let one = asking.names.first().filter(|_| asking.paths.len() == 1);
    let what =
        one.map_or_else(|| format!("these {} items", count(asking.paths.len())), Clone::clone);
    match asking.how {
        Removal::Recycle => format!("Move {what} to the Recycle Bin?"),
        Removal::Permanent => format!("Delete {what} permanently? This cannot be undone."),
    }
}

fn listed(ui: &mut Ui, asking: &Asking) {
    if asking.paths.len() == 1 {
        return;
    }
    for name in &asking.names {
        drop(ui.label(name));
    }
    let more = asking.paths.len().saturating_sub(asking.names.len());
    if more > 0 {
        drop(ui.label(format!("and {} more", count(more))));
    }
}

fn buttons(row: &mut Ui, how: Removal) -> Option<Answer> {
    let text = match how {
        Removal::Recycle => "Move to Recycle Bin",
        Removal::Permanent => "Delete permanently",
    };
    let delete = row.add(theme::primary(row, text)).clicked();
    let cancel = row.button("Cancel").clicked();
    delete.then_some(Answer::Delete).or_else(|| cancel.then_some(Answer::Cancel))
}

fn failed(how: Removal, error: &str) -> String {
    match how {
        Removal::Recycle => format!("could not move to the Recycle Bin: {error}"),
        Removal::Permanent => format!("could not delete: {error}"),
    }
}
