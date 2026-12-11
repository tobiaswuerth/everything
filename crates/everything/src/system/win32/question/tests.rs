use core::ptr;
use core::time::Duration;
use std::process;
use std::thread;

use windows_sys::Win32::Foundation::ERROR_INVALID_WINDOW_HANDLE;
use windows_sys::Win32::UI::WindowsAndMessaging::IDNO;

use super::{ask, asked_over};
use crate::system::win32::{HiddenWindow, Press, press};

// How long a message box may take to show.
const PATIENCE: Duration = Duration::from_secs(5);

#[test]
fn a_question_is_answered_yes_or_no_and_enter_answers_no() {
    let title = format!("everything question {}", process::id());
    for (button, yes) in [(Press::Yes, true), (Press::No, false)] {
        let asking = {
            let owned = title.clone();
            thread::spawn(move || ask(&owned, "Start another?"))
        };
        let shown = press(&title, button, PATIENCE);
        assert_eq!(shown, Some(("Start another?".to_owned(), IDNO)));
        assert_eq!(asking.join().expect("answered").expect("shown"), yes, "{button:?}");
    }
}

#[test]
fn a_question_that_cannot_be_shown_is_an_error() {
    let gone = HiddenWindow::new().handle();
    let owner = ptr::without_provenance_mut(gone.cast_unsigned());
    let error = asked_over(owner, "everything question", "Start another?").expect_err("no box");
    assert_eq!(error.raw_os_error(), i32::try_from(ERROR_INVALID_WINDOW_HANDLE).ok());
}
