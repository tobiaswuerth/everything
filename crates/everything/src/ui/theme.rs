use alloc::sync::Arc;

use eframe::egui::style::{Selection, WidgetVisuals};
use eframe::egui::{
    self, Button, Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, Frame,
    Margin, RichText, Stroke, Ui, Visuals, vec2,
};

use crate::domain::settings::Theme;
use crate::system::fonts::FontFile;

const BAR_MARGIN: Margin = Margin::symmetric(8, 5);
// No margin on the right, where the list's scroll bar meets the window's edge.
const LIST_MARGIN: Margin = Margin { left: 8, right: 0, top: 8, bottom: 8 };
const CONTROL_RADIUS: CornerRadius = CornerRadius::same(4);
const MENU_RADIUS: CornerRadius = CornerRadius::same(6);
const WINDOW_RADIUS: CornerRadius = CornerRadius::same(8);

const LIGHT: Palette = Palette {
    accent: Color32::from_rgb(9, 105, 218),
    background: Color32::from_rgb(255, 255, 255),
    bar: Color32::from_rgb(246, 248, 250),
    border: Color32::from_rgb(208, 215, 222),
    dark: false,
    error: Color32::from_rgb(207, 34, 46),
    field: Color32::from_rgb(255, 255, 255),
    good: Color32::from_rgb(26, 127, 55),
    handle: Color32::from_rgb(128, 137, 147),
    header: Color32::from_rgb(240, 243, 246),
    hover: Color32::from_rgb(234, 238, 242),
    pressed: Color32::from_rgb(221, 227, 234),
    row_hover: Color32::from_rgb(243, 246, 249),
    selection: Color32::from_rgb(207, 228, 255),
    stripe: Color32::from_rgb(250, 251, 252),
    text: Color32::from_rgb(31, 35, 40),
    weak: Color32::from_rgb(89, 99, 110),
};

const DARK: Palette = Palette {
    accent: Color32::from_rgb(31, 111, 235),
    background: Color32::from_rgb(30, 34, 40),
    bar: Color32::from_rgb(37, 42, 49),
    border: Color32::from_rgb(58, 65, 74),
    dark: true,
    error: Color32::from_rgb(248, 113, 113),
    field: Color32::from_rgb(22, 25, 30),
    good: Color32::from_rgb(63, 185, 80),
    handle: Color32::from_rgb(110, 118, 128),
    header: Color32::from_rgb(42, 48, 56),
    hover: Color32::from_rgb(50, 57, 66),
    pressed: Color32::from_rgb(60, 68, 79),
    row_hover: Color32::from_rgb(38, 44, 51),
    selection: Color32::from_rgb(31, 58, 95),
    stripe: Color32::from_rgb(34, 39, 46),
    text: Color32::from_rgb(214, 220, 226),
    weak: Color32::from_rgb(139, 148, 158),
};

#[derive(Clone, Copy, Debug)]
struct Palette {
    accent: Color32,
    background: Color32,
    bar: Color32,
    border: Color32,
    dark: bool,
    error: Color32,
    field: Color32,
    good: Color32,
    // The scroll bar's handle at rest, which stands out from its track by at least 3 to 1.
    handle: Color32,
    header: Color32,
    hover: Color32,
    pressed: Color32,
    row_hover: Color32,
    selection: Color32,
    stripe: Color32,
    text: Color32,
    weak: Color32,
}

pub(super) fn apply(context: &Context, theme: Theme) {
    let wanted = match theme {
        Theme::Dark => egui::Theme::Dark,
        Theme::Light => egui::Theme::Light,
    };
    if context.theme() != wanted {
        context.set_theme(wanted);
    }
}

pub(super) fn bar(ui: &Ui) -> Frame {
    Frame::NONE.fill(ui.visuals().faint_bg_color).inner_margin(BAR_MARGIN)
}

// The scroll bar's track, and its handle at rest and while hovered or held.
pub(super) fn scroll(ui: &Ui) -> (Color32, Color32, Color32) {
    let palette = if ui.visuals().dark_mode { &DARK } else { &LIGHT };
    (palette.bar, palette.handle, palette.weak)
}

// The green of a healthy state, such as live updates.
pub(super) fn good(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode { DARK.good } else { LIGHT.good }
}

pub(super) fn install(context: &Context) {
    context.set_visuals_of(egui::Theme::Light, visuals(&LIGHT));
    context.set_visuals_of(egui::Theme::Dark, visuals(&DARK));
    context.all_styles_mut(|style| {
        style.interaction.selectable_labels = false;
        style.spacing.item_spacing = vec2(8.0, 5.0);
        style.spacing.button_padding = vec2(10.0, 3.0);
    });
}

pub(super) fn install_fonts(context: &Context, fonts: Vec<FontFile>) {
    let mut definitions = FontDefinitions::default();
    let mut preferred = Vec::with_capacity(fonts.len());
    for font in fonts {
        let (name, bytes) = font.into_parts();
        let _previous =
            definitions.font_data.insert(name.to_owned(), Arc::new(FontData::from_owned(bytes)));
        preferred.push(name.to_owned());
    }
    let family = definitions.families.entry(FontFamily::Proportional).or_default();
    drop(family.splice(0..0, preferred));
    context.set_fonts(definitions);
}

pub(super) fn list(ui: &Ui) -> Frame {
    Frame::central_panel(ui.style()).inner_margin(LIST_MARGIN)
}

pub(super) fn primary(ui: &Ui, text: &str) -> Button<'static> {
    Button::new(RichText::new(text).color(Color32::WHITE)).fill(ui.visuals().hyperlink_color)
}

const fn widget(fill: Color32, stroke: Color32, text: Color32) -> WidgetVisuals {
    WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: fill,
        bg_stroke: Stroke { width: 1.0, color: stroke },
        corner_radius: CONTROL_RADIUS,
        fg_stroke: Stroke { width: 1.0, color: text },
        expansion: 0.0,
    }
}

fn visuals(palette: &Palette) -> Visuals {
    let mut visuals = if palette.dark { Visuals::dark() } else { Visuals::light() };
    visuals.override_text_color = Some(palette.text);
    visuals.weak_text_color = Some(palette.weak);
    visuals.panel_fill = palette.background;
    visuals.window_fill = palette.background;
    visuals.window_stroke = Stroke::new(1.0, palette.border);
    visuals.window_corner_radius = WINDOW_RADIUS;
    visuals.menu_corner_radius = MENU_RADIUS;
    visuals.extreme_bg_color = palette.field;
    visuals.text_edit_bg_color = Some(palette.field);
    visuals.faint_bg_color = palette.bar;
    visuals.error_fg_color = palette.error;
    visuals.hyperlink_color = palette.accent;
    visuals.selection =
        Selection { bg_fill: palette.selection, stroke: Stroke::new(1.0, palette.accent) };
    visuals.widgets.noninteractive = widget(palette.background, palette.border, palette.text);
    visuals.widgets.inactive = widget(palette.bar, palette.border, palette.text);
    visuals.widgets.hovered = widget(palette.hover, palette.accent, palette.text);
    visuals.widgets.active = widget(palette.pressed, palette.accent, palette.text);
    visuals.widgets.open = widget(palette.hover, palette.border, palette.text);
    visuals.table.header_fill = palette.header;
    visuals.table.stripe_fill = Some(palette.stripe);
    visuals.table.hovered_row_fill = Some(palette.row_hover);
    visuals.table.selected_row_fill = Some(palette.selection);
    visuals.table.header_stroke = Stroke::new(1.0, palette.border);
    visuals.table.resize_stroke = Some(Stroke::new(1.0, palette.border));
    visuals
}
