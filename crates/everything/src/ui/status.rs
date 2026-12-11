// The status bar: how many rows are listed and how a scan goes, the folders that cannot be read
// (a click sorts them first, hovering names them), and the problems to know of.

use eframe::egui::{Frame, Panel, Ui};

use super::Concern;
use super::format::count;
use crate::app::controller::Controller;
use crate::app::notes::Notes;
use crate::domain::columns::Mark;
use crate::domain::layout::Layout;
use crate::domain::order::{Column, Direction};

// The most unreadable folders hovering the count names, and the longest a message shows.
const MAX_LISTED_UNREADABLE: usize = 20;
const MAX_MESSAGE_CHARS: usize = 300;

// The status bar along the bottom of the window.
pub(super) fn show(
    ui: &mut Ui,
    frame: Frame,
    (controller, concerns, layout): (&mut Controller, &Notes<Concern>, &mut Layout),
) {
    drop(
        Panel::bottom("status")
            .frame(frame)
            .show(ui, |bottom| bar(bottom, controller, concerns, layout)),
    );
}

// The counts and the problems to know of, then the folders that cannot be read (a click lists
// them first, hovering names them).
fn bar(ui: &mut Ui, controller: &mut Controller, concerns: &Notes<Concern>, layout: &mut Layout) {
    let results = controller.results();
    let shown = format!("{} objects", count(results.rows().len()));
    let mut parts = match (controller.indexer().scanned(), results.generations().0) {
        (None, _) => vec![shown],
        (Some(entries), 0) => {
            vec![format!("Indexing\u{2026} {} entries so far", count(entries))]
        }
        (Some(entries), _) => {
            vec![shown, format!("updating the index\u{2026} {} entries so far", count(entries))]
        }
    };
    parts.extend(controller.notes().map(clipped).chain(concerns.lines().map(clipped)));
    let unreadable = controller.unreadable();
    let listed: Vec<&str> =
        unreadable.iter().take(MAX_LISTED_UNREADABLE).map(String::as_str).collect();
    let link = format!("{} not readable", count(unreadable.len()));
    let clicked = ui
        .horizontal(|row| {
            drop(row.label(parts.join(" | ")));
            if listed.is_empty() {
                return false;
            }
            drop(row.label("|"));
            row.link(link).on_hover_text(listed.join("\n")).clicked()
        })
        .inner;
    if clicked {
        let by_status = (Column::Status, Direction::Ascending);
        controller.results_mut().sort_as(by_status);
        if !layout.columns_mut().is(Column::Status, Mark::Shown) {
            layout.columns_mut().toggle(Column::Status, Mark::Shown);
        }
        layout.sort_as(by_status);
    }
}

pub(super) fn clipped(text: &str) -> String {
    let mut characters = text.chars();
    let mut shown: String = characters.by_ref().take(MAX_MESSAGE_CHARS).collect();
    if characters.next().is_some() {
        shown.push('\u{2026}');
    }
    shown
}
