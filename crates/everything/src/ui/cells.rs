// The cells of the list: a header's title and sort arrow, and a row's text, each laid out as wide
// as it is in the sizing pass of a fit to the content.

use eframe::egui::{Align, Label, Layout as Flow, RichText, Sense, Shape, Stroke, Ui, Vec2, vec2};
use egui_extras::TableRow;

use crate::domain::order::{Column, Direction};

const ARROW_SIZE: Vec2 = vec2(8.0, 6.0);
const UNREADABLE_TIP: &str = "This folder cannot be read, so what it holds is not indexed";

pub(super) fn header_cell(ui: &mut Ui, column: Column, sorted_by: Column, direction: Direction) {
    let title = Label::new(RichText::new(column.label()).strong()).selectable(false);
    // Measured for a fit of the column to its content (a sizing pass, the one frame of a
    // double-click on its border): the whole title and its arrow side by side, as wide as they are.
    if ui.is_sizing_pass() {
        drop(ui.add(title.extend()));
        if column == sorted_by {
            sort_arrow(ui, direction);
        }
        return;
    }
    drop(ui.with_layout(Flow::right_to_left(Align::Center), |inner| {
        if column == sorted_by {
            sort_arrow(inner, direction);
        }
        let shown = title.truncate();
        drop(inner.with_layout(Flow::left_to_right(Align::Center), |rest| rest.add(shown)));
    }));
}

fn sort_arrow(ui: &mut Ui, direction: Direction) {
    let (rect, _) = ui.allocate_exact_size(ARROW_SIZE, Sense::hover());
    let points = match direction {
        Direction::Ascending => vec![rect.center_top(), rect.left_bottom(), rect.right_bottom()],
        Direction::Descending => vec![rect.left_top(), rect.right_top(), rect.center_bottom()],
    };
    let color = ui.visuals().strong_text_color();
    let _shape = ui.painter().add(Shape::convex_polygon(points, color, Stroke::NONE));
}

// A cell's text; the name of a folder that cannot be read in the error colour, with a tip why.
pub(super) fn text_cell(row: &mut TableRow<'_, '_>, column: Column, (text, warned): (&str, bool)) {
    let flow = match column {
        Column::Size => Flow::right_to_left(Align::Center),
        Column::Name
        | Column::Path
        | Column::Modified
        | Column::Created
        | Column::Type
        | Column::Status => Flow::left_to_right(Align::Center),
    };
    drop(row.col(|cell| {
        let shown = if warned {
            RichText::new(text).color(cell.visuals().error_fg_color)
        } else {
            RichText::new(text)
        };
        let label = Label::new(shown).selectable(false);
        // Measured for a fit of the column to its content: the whole text, from the left.
        let response = if cell.is_sizing_pass() {
            cell.add(label.extend())
        } else {
            cell.with_layout(flow, |inner| inner.add(label.truncate())).inner
        };
        if warned {
            drop(response.on_hover_text(UNREADABLE_TIP));
        }
    }));
}
