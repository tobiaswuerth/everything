use super::{dark_title_bar, on_a_monitor};
use crate::system::win32::HiddenWindow;

#[test]
fn a_title_bar_is_drawn_dark_or_light_as_asked() {
    let window = HiddenWindow::new();
    dark_title_bar(window.handle(), true);
    assert!(window.dark());
    dark_title_bar(window.handle(), false);
    assert!(!window.dark());
    dark_title_bar(0, true);
}

#[test]
fn a_window_on_a_monitor_is_found_there_and_one_beyond_every_monitor_or_none_is_not() {
    assert!(on_a_monitor(HiddenWindow::at(0, 0).handle()));
    assert!(!on_a_monitor(HiddenWindow::at(-32_000, -32_000).handle()));
    assert!(!on_a_monitor(0));
}
