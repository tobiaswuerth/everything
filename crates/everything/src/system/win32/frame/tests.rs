use super::dark_title_bar;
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
