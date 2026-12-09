use eframe::egui::accesskit::Role;
use eframe::egui::containers::scroll_area::ScrollAreaOutput;
use eframe::egui::{
    Align, Button, Checkbox, Label, Layout as Flow, Response, RichText, Sense, Shape, Stroke, Ui,
    Vec2, WidgetInfo, vec2,
};
use egui_extras::{Column as Width, TableBuilder, TableRow};

use crate::app::results::Results;
use crate::app::selection::{Pick, Selection};
use crate::ui::format::{Formatter, size};

use crate::domain::index::EntryId;
use crate::domain::layout::{Layout, MIN_WIDTH, Side};
use crate::domain::order::{Column, Direction};
use crate::domain::snapshot::{self, Snapshot};

const ARROW_SIZE: Vec2 = vec2(8.0, 6.0);
const HEADER_HEIGHT: f32 = 22.0;
const ROW_HEIGHT: f32 = 18.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RowAction {
    CopyNames,
    CopyPaths,
    Open(EntryId),
    Reveal(EntryId),
}

struct RowContext<'view> {
    columns: &'view [(Column, f32)],
    formatter: &'view Formatter,
    rows: &'view [EntryId],
    snapshot: &'view Snapshot,
}

fn cell_text(entries: &Snapshot, id: EntryId, column: Column, formatter: &Formatter) -> String {
    let meta = entries.meta(id);
    match column {
        Column::Name => entries.name(id).to_owned(),
        Column::Path => snapshot::folder(entries, id),
        Column::Size => size(meta),
        Column::Modified => formatter.modified(meta),
    }
}

fn column_menu(ui: &mut Ui, layout: &mut Layout, clicked: Column) {
    for column in Column::ALL {
        let mut shown = layout.is_visible(column);
        let toggle = Checkbox::new(&mut shown, column.label());
        if ui.add_enabled(layout.can_hide(column), toggle).changed() {
            layout.toggle(column);
        }
    }
    drop(ui.separator());
    for (side, text) in [(Side::Left, "Move left"), (Side::Right, "Move right")] {
        if ui.add_enabled(layout.can_shift(clicked, side), Button::new(text)).clicked() {
            layout.shift(clicked, side);
            ui.close();
        }
    }
    if ui.button("Reset columns").clicked() {
        *layout = Layout::default();
        ui.close();
    }
}

fn body_row(
    row: &mut TableRow<'_, '_>,
    context: &RowContext<'_>,
    selection: &mut Selection,
    action: &mut Option<RowAction>,
) {
    let Some(&id) = context.rows.get(row.index()) else { return };
    row.set_selected(selection.contains(id));
    for &(column, _) in context.columns {
        text_cell(row, column, &cell_text(context.snapshot, id, column, context.formatter));
    }
    let response = row.response();
    let opened = response.double_clicked() && selection.picked() == Some(id);
    match (opened, response.clicked()) {
        (true, _) => *action = Some(RowAction::Open(id)),
        (false, true) => selection.click(id, pick(&response), context.rows),
        (false, false) => {}
    }
    if response.secondary_clicked() {
        selection.ensure(id, context.rows);
    }
    drop(response.context_menu(|menu| row_menu(menu, id, action)));
}

fn pick(response: &Response) -> Pick {
    let modifiers = response.ctx.input(|input| input.modifiers);
    if modifiers.shift {
        Pick::Range
    } else if modifiers.command {
        Pick::Toggle
    } else {
        Pick::Only
    }
}

fn row_menu(ui: &mut Ui, id: EntryId, action: &mut Option<RowAction>) {
    let choices = [
        ("Open", RowAction::Open(id)),
        ("Open in Explorer", RowAction::Reveal(id)),
        ("Copy name", RowAction::CopyNames),
        ("Copy full path", RowAction::CopyPaths),
    ];
    for (label, choice) in choices {
        if ui.button(label).clicked() {
            *action = Some(choice);
            ui.close();
        }
    }
}

pub(super) fn show(
    ui: &mut Ui,
    results: &mut Results,
    layout: &mut Layout,
    formatter: &Formatter,
) -> (Option<Column>, Option<RowAction>) {
    let (sorted_by, direction) = results.sort();
    let (snapshot, rows, selection) = results.view();
    let columns: Vec<(Column, f32)> = layout.visible().collect();
    let mut builder = TableBuilder::new(ui)
        .id_salt(layout.signature())
        .striped(true)
        .sense(Sense::click())
        .cell_layout(Flow::left_to_right(Align::Center));
    for &(_, width) in &columns {
        builder = builder.column(Width::initial(width).at_least(MIN_WIDTH).resizable(true));
    }
    let context = RowContext { columns: &columns, formatter, rows, snapshot };
    let mut sort = None;
    let mut action = None;
    let mut measured = Vec::with_capacity(columns.len());
    let _: ScrollAreaOutput<()> = builder
        .header(HEADER_HEIGHT, |mut header| {
            for &(column, _) in &columns {
                let mut width = MIN_WIDTH;
                let (_, response) = header.col(|cell| {
                    width = cell.max_rect().width();
                    header_cell(cell, column, sorted_by, direction);
                });
                let description = header_description(column, sorted_by, direction);
                response.widget_info(|| {
                    WidgetInfo::labeled(Role::ColumnHeader, true, description.as_str())
                });
                measured.push((column, width));
                if response.clicked() {
                    sort = Some(column);
                }
                drop(response.context_menu(|menu| column_menu(menu, layout, column)));
            }
        })
        .body(|body| {
            body.rows(ROW_HEIGHT, rows.len(), |mut row| {
                body_row(&mut row, &context, selection, &mut action);
            });
        });
    for (column, width) in measured {
        layout.set_width(column, width);
    }
    (sort, action)
}

fn header_description(column: Column, sorted_by: Column, direction: Direction) -> String {
    let order = match direction {
        _ if column != sorted_by => return column.label().to_owned(),
        Direction::Ascending => "ascending",
        Direction::Descending => "descending",
    };
    format!("{}, sorted {order}", column.label())
}

fn header_cell(ui: &mut Ui, column: Column, sorted_by: Column, direction: Direction) {
    let title = Label::new(RichText::new(column.label()).strong()).selectable(false).truncate();
    drop(ui.with_layout(Flow::right_to_left(Align::Center), |inner| {
        if column == sorted_by {
            sort_arrow(inner, direction);
        }
        drop(inner.with_layout(Flow::left_to_right(Align::Center), |rest| rest.add(title)));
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

fn text_cell(row: &mut TableRow<'_, '_>, column: Column, text: &str) {
    let flow = match column {
        Column::Size => Flow::right_to_left(Align::Center),
        Column::Name | Column::Path | Column::Modified => Flow::left_to_right(Align::Center),
    };
    drop(row.col(|cell| {
        let label = Label::new(text).selectable(false).truncate();
        drop(cell.with_layout(flow, |inner| inner.add(label)));
    }));
}
