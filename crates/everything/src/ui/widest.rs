// The width the widest of many texts takes as a label lays it out, for fitting a column to every row
// of a list. Laying out each row would take seconds in a list of millions, so each text is measured
// by the advances of its characters, kept as they are first measured, and only the widest few are
// laid out in full. Laid out, a text takes its characters' advances less what kerning tucks in, and
// more only where shaping joins or reorders them, as some scripts do.

use alloc::borrow::Cow;
use std::collections::HashMap;

use eframe::egui::epaint::text::FontsView;
use eframe::egui::{Color32, FontId, Ui};

// How many of the widest texts by their advances are laid out in full.
const LAID_OUT: usize = 8;

// The advances of the characters measured so far: ASCII by its code, the rest by character.
struct Advances<'fonts, 'view> {
    ascii: [Option<f32>; 128],
    font: &'fonts FontId,
    fonts: &'fonts mut FontsView<'view>,
    other: HashMap<char, f32>,
}

impl Advances<'_, '_> {
    fn advance(&mut self, character: char) -> f32 {
        let slot =
            usize::try_from(u32::from(character)).ok().and_then(|code| self.ascii.get_mut(code));
        match slot {
            Some(Some(known)) => *known,
            Some(unknown) => *unknown.insert(self.fonts.glyph_width(self.font, character)),
            None => *self
                .other
                .entry(character)
                .or_insert_with(|| self.fonts.glyph_width(self.font, character)),
        }
    }

    fn of(&mut self, text: &str) -> f32 {
        text.chars().map(|character| self.advance(character)).sum()
    }
}

pub(super) fn widest<'text>(
    ui: &Ui,
    font: &FontId,
    texts: impl Iterator<Item = Cow<'text, str>>,
) -> f32 {
    ui.ctx().fonts_mut(|fonts| {
        let mut advances = Advances { ascii: [None; 128], font, fonts, other: HashMap::new() };
        // The widest texts by their advances, widest first.
        let mut widest: Vec<(f32, Cow<'text, str>)> =
            Vec::with_capacity(LAID_OUT.saturating_add(1));
        for text in texts {
            let width = advances.of(&text);
            let place = widest.partition_point(|&(wider, _)| wider >= width);
            if place < LAID_OUT {
                widest.insert(place, (width, text));
                widest.truncate(LAID_OUT);
            }
        }
        let laid_out = widest.iter().map(|(_, text)| {
            advances
                .fonts
                .layout_no_wrap(text.clone().into_owned(), font.clone(), Color32::PLACEHOLDER)
                .size()
                .x
        });
        let by_advances = widest.first().map_or(0.0, |&(width, _)| width);
        laid_out.fold(by_advances, f32::max)
    })
}
