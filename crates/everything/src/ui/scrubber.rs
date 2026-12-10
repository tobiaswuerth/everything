use alloc::collections::BTreeMap;
use core::iter;

use eframe::egui::{Align2, Area, Label, Order, Rect, RichText, Ui, vec2};

use crate::domain::landmarks::landmarks;

const LABEL_HEIGHT: f32 = 16.0;
const LABEL_WIDTH: f32 = 140.0;

// Where each letter, year, size range or top folder begins in the sorted list, labelled beside the
// scroll bar while it is hovered or dragged, as a map of the list for scrolling through millions
// of rows. The bar is sampled once per label height, whatever the length of the list.
pub(super) fn show(ui: &Ui, track: Rect, rows: usize, label: &dyn Fn(usize) -> String) {
    let dragging = ui.input(|input| {
        input.pointer.primary_down()
            && input.pointer.press_origin().is_some_and(|origin| track.contains(origin))
    });
    if !(dragging || ui.rect_contains_pointer(track)) {
        return;
    }
    let step = vec2(0.0, LABEL_HEIGHT);
    let first = Align2::RIGHT_TOP.anchor_size(track.left_top(), vec2(LABEL_WIDTH, LABEL_HEIGHT));
    let slots: Vec<Rect> = iter::successors(Some(first), |slot| Some(slot.translate(step)))
        .take_while(|slot| track.y_range().contains(slot.bottom()))
        .collect();
    let found = landmarks(rows, slots.len(), label);
    let id = ui.scope_id().with("scroll landmarks");
    let area = Area::new(id).order(Order::Foreground).interactable(false);
    let mut labelled = slot_labels(found, slots.len(), rows);
    drop(area.fixed_pos(first.left_top()).show(ui.ctx(), |labels| {
        let fill = labels.visuals().panel_fill;
        for (slot, place) in slots.into_iter().enumerate() {
            if let Some(text) = labelled.remove(&slot) {
                let shown = RichText::new(text).strong().background_color(fill);
                drop(labels.put(place, Label::new(shown).truncate()));
            }
        }
    }));
}

// The slot of each landmark that has a text. Each landmark comes from a later sample than the one
// before, so the slot after the last one used is never past its own.
fn slot_labels(found: Vec<(usize, String)>, slots: usize, rows: usize) -> BTreeMap<usize, String> {
    let mut labelled = BTreeMap::new();
    let mut used: Option<usize> = None;
    for (row, text) in found {
        let ideal = row.saturating_mul(slots).div_euclid(rows.max(1));
        let slot = used.map_or(ideal, |last| ideal.max(last.saturating_add(1)));
        if text.is_empty() {
            continue;
        }
        used = Some(slot);
        let _none: Option<String> = labelled.insert(slot, text);
    }
    labelled
}
