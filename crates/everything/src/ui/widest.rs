// The width the widest of many texts takes as a label lays it out, for fitting a column to every row
// of a list. Laying out each row would take seconds in a list of millions, so each text is measured
// by the advances of its characters, kept as they are first measured, and the texts are laid out in
// full from the widest by their advances until none left is wider by its advances than the widest
// laid out. Laid out, a text takes its characters' advances less what kerning tucks in or combining
// marks overlap, and more only where shaping joins or reorders them, as some scripts do.

use alloc::borrow::Cow;
use std::collections::HashMap;

use eframe::egui::epaint::text::FontsView;
use eframe::egui::{Color32, FontId, Ui};

// The most texts laid out in full: where that many are not enough, the texts left count as wide as
// their advances.
const LAID_OUT: usize = 64;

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
        // The widest texts by their advances, widest first, and the widest by its advances of the
        // texts left out.
        let mut widest: Vec<(f32, Cow<'text, str>)> =
            Vec::with_capacity(LAID_OUT.saturating_add(1));
        let mut left_out = 0.0_f32;
        for text in texts {
            let width = advances.of(&text);
            let place = widest.partition_point(|&(wider, _)| wider >= width);
            if place < LAID_OUT {
                widest.insert(place, (width, text));
            } else {
                left_out = left_out.max(width);
            }
            if widest.len() > LAID_OUT {
                left_out = widest.pop().map_or(left_out, |(dropped, _)| left_out.max(dropped));
            }
        }
        let mut laid_out = 0.0_f32;
        for (width, text) in &widest {
            if *width <= laid_out {
                break;
            }
            let galley = advances.fonts.layout_no_wrap(
                text.clone().into_owned(),
                font.clone(),
                Color32::PLACEHOLDER,
            );
            laid_out = laid_out.max(galley.size().x);
        }
        laid_out.max(left_out)
    })
}
