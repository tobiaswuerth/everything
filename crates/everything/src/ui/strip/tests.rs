use eframe::egui::emath::Rangef;
use eframe::egui::{Event, Modifiers, PointerButton, Pos2, Rect, Ui, pos2, vec2};
use egui_kittest::Harness;

use super::{Body, Scale, Scroll, show};

// As tall as millions of rows: an offset this large is a multiple of 16 points in an f32.
const CONTENT: f32 = 160_000_000.0;
const ROWS: usize = 8_000_000;
// The list's body and the strip right of it, as wide as the bar alone.
const LIST: Rect = Rect { min: pos2(0.0, 20.0), max: pos2(300.0, 420.0) };
const PLACE: Rect = Rect { min: pos2(300.0, 20.0), max: pos2(318.0, 420.0) };

// A list too long for its offsets to be exact: it settles a step of 16 points short of the offset
// asked, as a list of millions of rows does near its end, where the height it measures falls short.
#[derive(Default)]
struct Inexact {
    asked: usize,
    offset: f32,
}

fn frame(ui: &mut Ui, list: &mut Inexact) {
    let body = Body { content: CONTENT, offset: list.offset, rect: LIST, shown: (0, 20) };
    let unlabelled = |_: usize, _: u8| String::new();
    if let Some(Scroll::Offset(offset)) = show(ui, PLACE, &body, &Scale::new(&unlabelled, 1, ROWS))
    {
        list.asked = list.asked.saturating_add(1);
        list.offset = Rangef::new(16.0, offset).span().max(0.0);
    }
}

fn button(harness: &Harness<'_, Inexact>, pos: Pos2, pressed: bool) {
    let button = PointerButton::Primary;
    harness.event(Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE });
}

#[test]
fn a_handle_held_still_asks_the_list_to_move_only_once_however_inexactly_it_follows() {
    let mut harness =
        Harness::builder().with_size(vec2(400.0, 440.0)).build_ui_state(frame, Inexact::default());
    harness.step();
    let grip = pos2(PLACE.right() - 7.0, LIST.top() + 10.0);
    harness.event(Event::PointerMoved(grip));
    button(&harness, grip, true);
    harness.step();
    let held = pos2(grip.x, LIST.center().y + 0.3);
    harness.event(Event::PointerMoved(held));
    harness.step();
    let (asked, offset) = (harness.state().asked, harness.state().offset);
    assert!(asked > 0 && offset > 0.0, "the drag scrolled the list");
    for _frame in 0..5_u8 {
        harness.step();
    }
    assert_eq!(harness.state().asked, asked, "asked again while the pointer held still");
    assert!(harness.state().offset.total_cmp(&offset).is_eq());
    harness.event(Event::PointerMoved(pos2(held.x, held.y + 40.0)));
    harness.step();
    assert!(harness.state().offset > offset, "moving the pointer moves the list again");
    button(&harness, held, false);
    harness.step();
}
