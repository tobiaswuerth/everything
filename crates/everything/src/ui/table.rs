use alloc::borrow::Cow;
use alloc::sync::Arc;

use eframe::egui::accesskit::Role;
use eframe::egui::containers::scroll_area::ScrollAreaOutput;
use eframe::egui::emath::Rangef;
use eframe::egui::scroll_area::ScrollBarVisibility;
use eframe::egui::{
    Align, Button, Checkbox, FontSelection, Id, Layout as Flow, Rect, Response, Sense, Ui,
    WidgetInfo, pos2, vec2,
};
use egui_extras::{Column as Width, TableBuilder, TableRow};

use super::cells::{header_cell, text_cell};
use crate::app::results::Results;
use crate::app::selection::{Pick, Selection};
use crate::ui::format::{Formatter, kind, size};
use crate::ui::strip::{Body, Scroll};
use crate::ui::widest::widest;

use crate::domain::bits::Bits;
use crate::domain::columns::{Columns, MIN_WIDTH, Mark, Side, fit_content};
use crate::domain::fit::trimmed;
use crate::domain::index::EntryId;
use crate::domain::layout::Layout;
use crate::domain::order::{Column, Direction};
use crate::domain::pixels::{points, whole};
use crate::domain::snapshot::{self, Snapshot};

#[cfg(test)]
mod tests;

const HEADER_HEIGHT: f32 = 22.0;
// A column drawn this much wider or narrower than it was shown at was resized by hand.
const MOVED: f32 = 0.5;
const ROW_HEIGHT: f32 = 18.0;
// What the Status column says of a folder the scan could not read.
const UNREADABLE: &str = "Unreadable";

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
    // The folders the scan could not read, by slot.
    unreadable: &'view Bits,
}

// What a column's header showed: how wide it was drawn and where it ends, how wide its title is in
// the one frame egui fits the column to its content, after a double-click on its border, and
// whether it was clicked or its menu asked to fit the columns now.
struct Header {
    clicked: bool,
    content: Option<f32>,
    fit_now: bool,
    right: f32,
    width: f32,
}

// What a row shows in a column; the Status of a folder the scan could not read says so.
fn cell_text<'view>(context: &RowContext<'view>, id: EntryId, column: Column) -> Cow<'view, str> {
    let (entries, formatter) = (context.snapshot, context.formatter);
    let meta = entries.meta(id);
    match column {
        Column::Name => Cow::Borrowed(entries.name(id)),
        Column::Path => Cow::Owned(snapshot::folder(entries, id)),
        Column::Size => Cow::Owned(size(meta)),
        Column::Modified => Cow::Owned(formatter.modified(meta)),
        Column::Created => Cow::Owned(formatter.created(meta)),
        Column::Type => Cow::Owned(kind(entries.name(id), meta.is_dir())),
        Column::Status if context.unreadable.contains(id.slot()) => Cow::Borrowed(UNREADABLE),
        Column::Status => Cow::Borrowed(""),
    }
}

// How wide a column must be for the widest of its texts in every row of the list: its title, as
// laid out in a sizing pass, or the widest row.
fn content_width(
    ui: &Ui,
    context: &RowContext<'_>,
    (column, title): (Column, f32),
) -> (Column, f32) {
    let font = FontSelection::Default.resolve(ui.style());
    let rows = context.rows.iter().map(|&id| cell_text(context, id, column));
    (column, title.max(widest(ui, &font, rows)))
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
// at), and the room the list had, and fits a column to its content when its border was
// double-clicked. Fits the columns to the list when asked to now, or always when chosen; otherwise
// has the table show them cut down to the room where they no longer fit. Not while a column is
// being dragged.
fn follow(
    ui: &Ui,
    layout: &mut Layout,
    (measured, given): (Vec<Shown>, &[Shown]),
    (drawn, fit_now, content): (f32, bool, Option<Shown>),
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
    let filling = layout.list().fit_columns();
    if let Some((column, needed)) = content {
        fit_content(layout.columns_mut(), column, whole(needed.ceil()), (room, filling));
    }
    let spare = points(whole(area.right()).saturating_sub(used));
    let _capped = ui.data_mut(|data| data.insert_temp(refit.with("spare"), spare));
    let dragging = pressed_in_list(ui, area, refit);
    if fit_now || (filling && !dragging) {
        let _fitted = layout.columns_mut().fit(room);
    }
    let next = shown(layout.columns_mut(), Some(room));
    let differs = next.iter().zip(&measured).any(|(&(_, to), &(_, at))| whole(to) != whole(at));
    if differs && !dragging {
        let _asked = ui.data_mut(|data| data.insert_temp(refit, true));
        ui.ctx().request_repaint();
    }
}

// Whether a button is held that was pressed in the list, where alone a column's border can be
// dragged. Told when the press begins: a drag elsewhere, such as of the size map's edge, changes the
// list's room like a resized window does, also once the list has grown under the pointer.
fn pressed_in_list(ui: &Ui, area: Rect, refit: Id) -> bool {
    let key = refit.with("pressed in list");
    let (down, pressed, origin) = ui.input(|input| {
        (input.pointer.any_down(), input.pointer.any_pressed(), input.pointer.press_origin())
    });
    if pressed {
        let inside = origin.is_some_and(|at| area.contains(at));
        let _stored = ui.data_mut(|data| data.insert_temp(key, inside));
    }
    down && ui.data(|data| data.get_temp::<bool>(key)).unwrap_or(false)
}

// The shown columns at the widths chosen, cut down to the room where it is known, unlocked ones
// first; the layout keeps widths as whole points, so a width left as chosen comes back as it was.
fn shown(columns: &Columns, known: Option<u32>) -> Vec<Shown> {
    let chosen: Vec<Shown> = columns.visible().collect();
    let Some(room) = known else { return chosen };
    let widths: Vec<(u32, bool)> = chosen
        .iter()
        .map(|&(column, width)| (whole(width), columns.is(column, Mark::Locked)))
        .collect();
    let cut = trimmed(&widths, room, whole(MIN_WIDTH));
    chosen.iter().zip(cut).map(|(&(column, _), to)| (column, points(to))).collect()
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
    let unreadable = context.unreadable.contains(id.slot());
    for &(column, _) in context.columns {
        let text = cell_text(context, id, column);
        text_cell(row, column, (&text, unreadable && column == Column::Name));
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
    let unreadable = Arc::clone(results.unreadable());
    let (snapshot, rows, selection) = results.view();
    let refit = ui.scope_id().with("fit columns");
    // The widths chosen, cut down to the room the list had last frame: a narrow window shows the
    // columns narrower but keeps the widths chosen.
    let room = ui.data(|data| data.get_temp::<u32>(refit.with("room")));
    let columns = shown(layout.columns_mut(), room);
    let area = ui.available_rect_before_wrap();
    let builder = table(ui, &columns, asked, refit);
    let context =
        RowContext { columns: &columns, formatter, rows, snapshot, unreadable: &unreadable };
    let mut sort = None;
    let mut action = None;
    let mut fit_now = false;
    let mut shown: Option<(usize, usize)> = None;
    let mut drawn = area.left();
    let mut measured = Vec::with_capacity(columns.len());
    let mut fitting = None;
    let scrolled: ScrollAreaOutput<()> = builder
        .header(HEADER_HEIGHT, |mut header| {
            for &(column, _) in &columns {
                let title = header_column(&mut header, column, (sorted_by, direction), layout);
                drawn = drawn.max(title.right);
                measured.push((column, title.width));
                sort = sort.or_else(|| title.clicked.then_some(column));
                fit_now |= title.fit_now;
                fitting = fitting.or_else(|| title.content.map(|width| (column, width)));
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
    let fitted = fitting.map(|title| content_width(ui, &context, title));
    follow(ui, layout, (measured, &columns), (drawn, fit_now, fitted), (area, refit));
    (sort, action, Body::new(&scrolled, shown.unwrap_or_default()))
}

fn header_column(
    header: &mut TableRow<'_, '_>,
    column: Column,
    (sorted_by, direction): (Column, Direction),
    layout: &mut Layout,
) -> Header {
    let mut drawn =
        Header { clicked: false, content: None, fit_now: false, right: 0.0, width: MIN_WIDTH };
    let (_, response) = header.col(|cell| {
        (drawn.width, drawn.right) = (cell.max_rect().width(), cell.max_rect().right());
        header_cell(cell, column, sorted_by, direction);
        drawn.content = cell.is_sizing_pass().then(|| cell.min_rect().width());
    });
    let description = header_description(column, sorted_by, direction);
    response.widget_info(|| WidgetInfo::labeled(Role::ColumnHeader, true, description.as_str()));
    drawn.clicked = response.clicked();
    drop(response.context_menu(|menu| drawn.fit_now |= column_menu(menu, layout, column)));
    drawn
}

// A header's text as screen readers and tests find it: the column's name, and the way the list is
// sorted by it.
fn header_description(column: Column, sorted_by: Column, direction: Direction) -> String {
    let order = match direction {
        _ if column != sorted_by => return column.label().to_owned(),
        Direction::Ascending => "ascending",
        Direction::Descending => "descending",
    };
    format!("{}, sorted {order}", column.label())
}
