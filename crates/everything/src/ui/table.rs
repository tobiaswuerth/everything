use eframe::egui::accesskit::Role;
use eframe::egui::containers::scroll_area::ScrollAreaOutput;
use eframe::egui::scroll_area::ScrollBarVisibility;
use eframe::egui::style::ScrollStyle;
use eframe::egui::{
    Align, Align2, Button, Checkbox, Id, Label, Layout as Flow, Rect, Response, RichText, Sense,
    Shape, Stroke, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use egui_extras::{Column as Width, TableBuilder, TableRow};

use crate::app::results::Results;
use crate::app::selection::{Pick, Selection};
use crate::ui::format::{Formatter, kind, size, unit};
use crate::ui::scrubber;

use crate::domain::index::EntryId;
use crate::domain::layout::{Columns, Layout, MIN_WIDTH, Side};
use crate::domain::order::{Column, Direction};
use crate::domain::pixels::whole;
use crate::domain::snapshot::{self, Snapshot};

#[cfg(test)]
mod tests;

const ARROW_SIZE: Vec2 = vec2(8.0, 6.0);
// Wide enough to grab, and a handle long enough to grab even in a list of millions of rows.
const BAR_WIDTH: f32 = 14.0;
const HANDLE_MIN_LENGTH: f32 = 48.0;
const HEADER_HEIGHT: f32 = 22.0;
const ROW_HEIGHT: f32 = 18.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RowAction {
    CopyNames,
    CopyPaths,
    Open(EntryId),
    // A row was clicked: the list takes the keys, so Delete acts on the selected rows.
    Picked,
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
        Column::Created => formatter.created(meta),
        Column::Type => kind(entries.name(id), meta.is_dir()),
    }
}

// The columns' menu; whether it asks to fit the columns to the list now.
fn column_menu(ui: &mut Ui, layout: &mut Layout, clicked: Column) -> bool {
    let columns = layout.columns_mut();
    for column in Column::ALL {
        let mut shown = columns.is_visible(column);
        let toggle = Checkbox::new(&mut shown, column.label());
        if ui.add_enabled(columns.can_hide(column), toggle).changed() {
            columns.toggle(column);
        }
    }
    drop(ui.separator());
    for (side, text) in [(Side::Left, "Move left"), (Side::Right, "Move right")] {
        if ui.add_enabled(columns.can_shift(clicked, side), Button::new(text)).clicked() {
            columns.shift(clicked, side);
            ui.close();
        }
    }
    if ui.button("Reset columns").clicked() {
        *columns = Columns::default();
        ui.close();
    }
    drop(ui.separator());
    let mut always = layout.fit_columns();
    if ui.checkbox(&mut always, "Fit columns to window").changed() {
        layout.set_fit_columns(always);
    }
    let now = ui.button("Fit columns now").clicked();
    if now {
        ui.close();
    }
    now
}

// The table of the shown columns; it forgets the widths it kept once the columns were fitted.
fn table<'ui>(
    ui: &'ui mut Ui,
    columns: &[(Column, f32)],
    reveal: Option<usize>,
    refit: Id,
) -> TableBuilder<'ui> {
    let refitted = ui.data_mut(|data| data.remove_temp::<bool>(refit)).is_some();
    let mut builder = TableBuilder::new(ui)
        .id_salt(signature(columns))
        .auto_shrink([false, false])
        .scroll_bar_visibility(ScrollBarVisibility::AlwaysVisible)
        .striped(true)
        .sense(Sense::click())
        .cell_layout(Flow::left_to_right(Align::Center));
    if let Some(row) = reveal {
        builder = builder.scroll_to_row(row, Some(Align::Center));
    }
    if refitted {
        builder.reset();
    }
    for &(_, width) in columns {
        builder = builder.column(Width::initial(width).at_least(MIN_WIDTH).resizable(true));
    }
    builder
}

// Keeps the widths the table drew, and fits the columns to the list when asked to now, or always
// when chosen, but not while a column is being dragged.
fn follow(
    ui: &Ui,
    layout: &mut Layout,
    measured: Vec<(Column, f32)>,
    (drawn, fit_now): (f32, bool),
    (area, refit): (Rect, Id),
) {
    for (column, width) in measured {
        layout.columns_mut().set_width(column, width);
    }
    let dragging = ui.input(|input| input.pointer.any_down());
    if fit_now || (layout.fit_columns() && !dragging) {
        let list = Align2::RIGHT_TOP.anchor_size(area.right_top(), vec2(BAR_WIDTH, 0.0)).left();
        fit(ui, layout.columns_mut(), (drawn, list), refit);
    }
}

// Names the table by its shown columns, so that showing or hiding one starts it afresh.
fn signature(columns: &[(Column, f32)]) -> String {
    columns.iter().map(|&(column, _)| column.label()).collect::<Vec<_>>().join("|")
}

// Fits the shown columns to the list: their widths change by the gap between where the table drew
// the last cell up to, with its margin, and where the list ends. The table takes the new widths
// from the next frame on.
fn fit(ui: &Ui, columns: &mut Columns, (drawn, list): (f32, f32), refit: Id) {
    let widths =
        columns.visible().fold(0_u32, |total, (_, width)| total.saturating_add(whole(width)));
    let margin = u32::try_from(ui.visuals().table.cell_margin.right).unwrap_or_default();
    let used = whole(drawn).saturating_add(margin);
    let room = widths.saturating_add(whole(list)).saturating_sub(used);
    if columns.fit(room) {
        let _stored = ui.data_mut(|data| data.insert_temp(refit, true));
        ui.ctx().request_repaint();
    }
}

fn body_row(
    row: &mut TableRow<'_, '_>,
    context: &RowContext<'_>,
    selection: &mut Selection,
    action: &mut Option<RowAction>,
) {
    // The table asks for the rows of the list only, so this is the one row at that position.
    for &id in context.rows.iter().skip(row.index()).take(1) {
        row_cells(row, id, context, selection, action);
    }
}

fn row_cells(
    row: &mut TableRow<'_, '_>,
    id: EntryId,
    context: &RowContext<'_>,
    selection: &mut Selection,
    action: &mut Option<RowAction>,
) {
    row.set_selected(selection.contains(id));
    for &(column, _) in context.columns {
        text_cell(row, column, &cell_text(context.snapshot, id, column, context.formatter));
    }
    let response = row.response();
    let opened = response.double_clicked() && selection.picked() == Some(id);
    match (opened, response.clicked()) {
        (true, _) => *action = Some(RowAction::Open(id)),
        (false, true) => {
            selection.click(id, pick(&response), context.rows);
            *action = Some(RowAction::Picked);
        }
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
    reveal: Option<usize>,
) -> (Option<Column>, Option<RowAction>) {
    let (sorted_by, direction) = results.sort();
    let (snapshot, rows, selection) = results.view();
    let columns: Vec<(Column, f32)> = layout.columns_mut().visible().collect();
    let refit = ui.scope_id().with("fit columns");
    let area = scroll_bar(ui);
    let builder = table(ui, &columns, reveal, refit);
    let context = RowContext { columns: &columns, formatter, rows, snapshot };
    let mut sort = None;
    let mut action = None;
    let mut fit_now = false;
    let mut drawn = area.left();
    let mut measured = Vec::with_capacity(columns.len());
    let scrolled: ScrollAreaOutput<()> = builder
        .header(HEADER_HEIGHT, |mut header| {
            for &(column, _) in &columns {
                let mut width = MIN_WIDTH;
                let (_, response) = header.col(|cell| {
                    width = cell.max_rect().width();
                    drawn = drawn.max(cell.max_rect().right());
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
                drop(response.context_menu(|menu| fit_now |= column_menu(menu, layout, column)));
            }
        })
        .body(|body| {
            body.rows(ROW_HEIGHT, rows.len(), |mut row| {
                body_row(&mut row, &context, selection, &mut action);
            });
        });
    follow(ui, layout, measured, (drawn, fit_now), (area, refit));
    scroll_map(ui, area, &scrolled, &context, sorted_by);
    (sort, action)
}

// Labels the scroll bar, which spans the list's body at the right edge of its space. A list that
// fits its view does not scroll, so there is nothing to map.
fn scroll_map(
    ui: &Ui,
    area: Rect,
    scrolled: &ScrollAreaOutput<()>,
    context: &RowContext<'_>,
    sorted_by: Column,
) {
    let body = scrolled.inner_rect;
    if scrolled.content_size.y <= body.height() {
        return;
    }
    let edge = pos2(area.right(), body.top());
    let track = Align2::RIGHT_TOP.anchor_size(edge, vec2(BAR_WIDTH, body.height()));
    let named = |row: usize| {
        context.rows.get(row).map_or_else(String::new, |&id| {
            landmark(sorted_by, context.snapshot, id, context.formatter)
        })
    };
    scrubber::show(ui, track, context.rows.len(), &named);
}

// A solid scroll bar at the right edge of the space the list takes, which it returns.
fn scroll_bar(ui: &mut Ui) -> Rect {
    ui.spacing_mut().scroll = ScrollStyle {
        bar_width: BAR_WIDTH,
        handle_min_length: HANDLE_MIN_LENGTH,
        ..ScrollStyle::solid()
    };
    ui.available_rect_before_wrap()
}

// What the scroll bar labels for a row of a list sorted by the column.
fn landmark(column: Column, snapshot: &Snapshot, id: EntryId, formatter: &Formatter) -> String {
    match column {
        Column::Name => initial(snapshot.name(id)),
        Column::Path => top_folder(snapshot, id),
        Column::Size => unit(snapshot.meta(id)),
        Column::Modified => formatter.year(snapshot.meta(id).modified()),
        Column::Created => formatter.year(snapshot.meta(id).created()),
        Column::Type => kind(snapshot.name(id), snapshot.meta(id).is_dir()),
    }
}

// The folder directly below the indexed folder that holds the entry. The list sorted by path runs
// through them in turn, after the indexed folder's own entries, which carry its name.
fn top_folder(snapshot: &Snapshot, id: EntryId) -> String {
    let mut folder = snapshot.parent(id).unwrap_or(id);
    while let Some(parent) = snapshot.parent(folder) {
        if snapshot.parent(parent).is_none() {
            break;
        }
        folder = parent;
    }
    snapshot.name(folder).to_owned()
}

fn initial(name: &str) -> String {
    name.chars()
        .next()
        .filter(|first| first.is_alphabetic())
        .map_or_else(|| "#".to_owned(), |first| first.to_uppercase().collect())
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
        Column::Name | Column::Path | Column::Modified | Column::Created | Column::Type => {
            Flow::left_to_right(Align::Center)
        }
    };
    drop(row.col(|cell| {
        let label = Label::new(text).selectable(false).truncate();
        drop(cell.with_layout(flow, |inner| inner.add(label)));
    }));
}
