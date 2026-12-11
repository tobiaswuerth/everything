use eframe::egui::accesskit::Role;
use eframe::egui::containers::scroll_area::ScrollAreaOutput;
use eframe::egui::emath::Rangef;
use eframe::egui::scroll_area::ScrollBarVisibility;
use eframe::egui::{
    Align, Button, Checkbox, Id, Label, Layout as Flow, Rect, Response, RichText, Sense, Shape,
    Stroke, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use egui_extras::{Column as Width, TableBuilder, TableRow};

use crate::app::results::Results;
use crate::app::selection::{Pick, Selection};
use crate::ui::format::{Formatter, kind, size};
use crate::ui::strip::{Body, Scroll};

use crate::domain::columns::{Columns, MIN_WIDTH, Mark, Side};
use crate::domain::fit::trimmed;
use crate::domain::index::EntryId;
use crate::domain::layout::Layout;
use crate::domain::order::{Column, Direction};
use crate::domain::pixels::{points, whole};
use crate::domain::snapshot::{self, Snapshot};

#[cfg(test)]
mod tests;

const ARROW_SIZE: Vec2 = vec2(8.0, 6.0);
const HEADER_HEIGHT: f32 = 22.0;
// A column drawn this much wider or narrower than it was shown at was resized by hand.
const MOVED: f32 = 0.5;
const ROW_HEIGHT: f32 = 18.0;

// A shown column and its width.
type Shown = (Column, f32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RowAction {
    CopyNames,
    CopyPaths,
    // Lists only what lies in the folder the entry is, or lies in.
    Filter(EntryId),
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
        let mut shown = columns.is(column, Mark::Shown);
        let toggle = Checkbox::new(&mut shown, column.label());
        if ui.add_enabled(columns.can_hide(column), toggle).changed() {
            columns.toggle(column, Mark::Shown);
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
    let mut locked = columns.is(clicked, Mark::Locked);
    let lock = ui.checkbox(&mut locked, "Lock width");
    if lock.on_hover_text("Fitting the columns leaves this one as wide as it is").changed() {
        columns.toggle(clicked, Mark::Locked);
    }
    let mut always = layout.list().fit_columns();
    if ui.checkbox(&mut always, "Fit columns to window").changed() {
        layout.list_mut().set_fit_columns(always);
    }
    let now = ui.button("Fit columns now").clicked();
    if now {
        ui.close();
    }
    now
}

// The table of the shown columns, scrolled as asked: it forgets the widths it kept once the
// columns were fitted, and leaves its scroll bar to the strip beside it.
fn table<'ui>(
    ui: &'ui mut Ui,
    columns: &[(Column, f32)],
    (reveal, scroll): (Option<usize>, Option<Scroll>),
    refit: Id,
) -> TableBuilder<'ui> {
    let refitted = ui.data_mut(|data| data.remove_temp::<bool>(refit)).is_some();
    let spare = ui.data(|data| data.get_temp::<f32>(refit.with("spare"))).unwrap_or(f32::INFINITY);
    let mut builder = TableBuilder::new(ui)
        .id_salt(signature(columns))
        .auto_shrink([false, false])
        .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
        .striped(true)
        .sense(Sense::click())
        .cell_layout(Flow::left_to_right(Align::Center));
    builder = match (reveal, scroll) {
        (Some(row), _) => builder.scroll_to_row(row, Some(Align::Center)),
        (None, Some(Scroll::Row(row))) => builder.scroll_to_row(row, Some(Align::Min)),
        (None, Some(Scroll::Offset(offset))) => builder.vertical_scroll_offset(offset),
        (None, None) => builder,
    };
    if refitted {
        builder.reset();
    }
    // A column grows at most by the room left after the last one, so that no drag pushes the
    // columns past the list's end.
    for &(_, width) in columns {
        let most = Rect::from_min_size(pos2(width, 0.0), vec2(spare.max(0.0), 0.0)).max.x;
        builder = builder
            .column(Width::initial(width).range(MIN_WIDTH..=most.max(MIN_WIDTH)).resizable(true));
    }
    builder
}

// Keeps the widths of the columns resized by hand (drawn at another width than they were shown
// at), and the room the list had. Fits the columns to the list when asked to now, or always when
// chosen; otherwise has the table show them cut down to the room where they no longer fit. Not
// while a column is being dragged.
fn follow(
    ui: &Ui,
    layout: &mut Layout,
    (measured, given): (Vec<Shown>, &[Shown]),
    (drawn, fit_now): (f32, bool),
    (area, refit): (Rect, Id),
) {
    for (&(column, width), &(_, was)) in measured.iter().zip(given) {
        if Rangef::new(was, width).span().abs() >= MOVED {
            layout.columns_mut().set_width(column, width);
        }
    }
    let widths =
        measured.iter().fold(0_u32, |total, &(_, width)| total.saturating_add(whole(width)));
    let margin = u32::try_from(ui.visuals().table.cell_margin.right).unwrap_or_default();
    let used = whole(drawn).saturating_add(margin);
    let room = widths.saturating_add(whole(area.right())).saturating_sub(used);
    let _stored = ui.data_mut(|data| data.insert_temp(refit.with("room"), room));
    let dragging = ui.input(|input| input.pointer.any_down());
    if fit_now || (layout.list().fit_columns() && !dragging) {
        let _fitted = layout.columns_mut().fit(room);
    }
    let next = shown(layout.columns_mut(), Some(room));
    let differs = next.iter().zip(&measured).any(|(&(_, to), &(_, at))| whole(to) != whole(at));
    if differs && !dragging {
        let _asked = ui.data_mut(|data| data.insert_temp(refit, true));
        ui.ctx().request_repaint();
    }
}

// The shown columns at the widths chosen, cut down to the room where it is known, the last first.
fn shown(columns: &Columns, known: Option<u32>) -> Vec<Shown> {
    let chosen: Vec<Shown> = columns.visible().collect();
    let Some(room) = known else { return chosen };
    let widths: Vec<u32> = chosen.iter().map(|&(_, width)| whole(width)).collect();
    let cut = trimmed(&widths, room, whole(MIN_WIDTH));
    chosen
        .iter()
        .zip(cut)
        .map(
            |(&(column, width), to)| {
                if to < whole(width) { (column, points(to)) } else { (column, width) }
            },
        )
        .collect()
}

// Names the table by its shown columns, so that showing or hiding one starts it afresh.
fn signature(columns: &[(Column, f32)]) -> String {
    columns.iter().map(|&(column, _)| column.label()).collect::<Vec<_>>().join("|")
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
        ("Filter", RowAction::Filter(id)),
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
    asked: (Option<usize>, Option<Scroll>),
) -> (Option<Column>, Option<RowAction>, Body) {
    let (sorted_by, direction) = results.sort();
    let (snapshot, rows, selection) = results.view();
    let refit = ui.scope_id().with("fit columns");
    // The widths chosen, cut down to the room the list had last frame: a narrow window shows the
    // columns narrower but keeps the widths chosen.
    let room = ui.data(|data| data.get_temp::<u32>(refit.with("room")));
    let columns = shown(layout.columns_mut(), room);
    let area = ui.available_rect_before_wrap();
    let builder = table(ui, &columns, asked, refit);
    let context = RowContext { columns: &columns, formatter, rows, snapshot };
    let mut sort = None;
    let mut action = None;
    let mut fit_now = false;
    let mut shown: Option<(usize, usize)> = None;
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
                let index = row.index();
                shown =
                    Some(shown.map_or((index, index), |(first, last)| {
                        (first.min(index), last.max(index))
                    }));
                body_row(&mut row, &context, selection, &mut action);
            });
        });
    follow(ui, layout, (measured, &columns), (drawn, fit_now), (area, refit));
    (sort, action, Body::new(&scrolled, shown.unwrap_or_default()))
}

// The folder directly below the indexed folder that holds the entry. The list sorted by path runs
// through them in turn, after the indexed folder's own entries, which carry its name.
fn header_description(column: Column, sorted_by: Column, direction: Direction) -> String {
    let order = match direction {
        _ if column != sorted_by => return column.label().to_owned(),
        Direction::Ascending => "ascending",
        Direction::Descending => "descending",
    };
    format!("{}, sorted {order}", column.label())
}

fn header_cell(ui: &mut Ui, column: Column, sorted_by: Column, direction: Direction) {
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

fn text_cell(row: &mut TableRow<'_, '_>, column: Column, text: &str) {
    let flow = match column {
        Column::Size => Flow::right_to_left(Align::Center),
        Column::Name | Column::Path | Column::Modified | Column::Created | Column::Type => {
            Flow::left_to_right(Align::Center)
        }
    };
    drop(row.col(|cell| {
        let label = Label::new(text).selectable(false);
        // Measured for a fit of the column to its content: the whole text, from the left.
        if cell.is_sizing_pass() {
            drop(cell.add(label.extend()));
        } else {
            drop(cell.with_layout(flow, |inner| inner.add(label.truncate())));
        }
    }));
}
