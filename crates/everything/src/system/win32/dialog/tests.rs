use core::time::Duration;

use super::{Press, press};

#[test]
fn a_box_that_never_shows_is_not_pressed() {
    let pressed = press("no message box has this title", Press::Close, Duration::from_millis(30));
    assert_eq!(pressed, None);
}
