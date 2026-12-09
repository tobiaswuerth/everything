use eframe::egui::accesskit::Role;
use eframe::egui::containers::scroll_area::ScrollAreaOutput;
use eframe::egui::{
    Align, Button, Checkbox, Label, Layout as Flow, RichText, Sense, Shape, Stroke, Ui, Vec2,
    WidgetInfo, vec2,
};
use egui_extras::{Column as Width, TableBuilder, TableRow};

use crate::app::format::{Formatter, size};
use crate::app::results::Results;
use crate::domain::index::{EntryId, Index};
use crate::domain::layout::{Layout, MIN_WIDTH, Side};
use crate::domain::order::{Column, Direction};

const ARROW_SIZE: Vec2 = vec2(8.0, 6.0);
const HEADER_HEIGHT: f32 = 22.0;
const ROW_HEIGHT: f32 = 18.0;

fn cell_text(index: &Index, id: EntryId, column: Column, formatter: &Formatter) -> String {
    let meta = index.meta(id);
    match column {
        Column::Name => index.name(id).to_owned(),
        Column::Path => index.folder(id),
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

pub(super) fn show(
    ui: &mut Ui,
    results: &Results,
    layout: &mut Layout,
    formatter: &Formatter,
) -> Option<Column> {
    let (sorted_by, direction) = results.sort();
    let index = results.catalog().index();
    let rows = results.rows();
    let columns: Vec<(Column, f32)> = layout.visible().collect();
    let mut builder = TableBuilder::new(ui)
        .id_salt(layout.signature())
        .striped(true)
        .sense(Sense::click())
        .cell_layout(Flow::left_to_right(Align::Center));
    for &(_, width) in &columns {
        builder = builder.column(Width::initial(width).at_least(MIN_WIDTH).resizable(true));
    }
    let mut sort = None;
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
                let Some(&id) = rows.get(row.index()) else { return };
                for &(column, _) in &columns {
                    text_cell(&mut row, column, &cell_text(index, id, column, formatter));
                }
            });
        });
    for (column, width) in measured {
        layout.set_width(column, width);
    }
    sort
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
