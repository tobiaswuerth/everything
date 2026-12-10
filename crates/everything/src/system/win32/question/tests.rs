use core::time::Duration;
use std::process;
use std::thread;

use windows_sys::Win32::UI::WindowsAndMessaging::IDNO;

use super::ask;
use crate::system::win32::{Press, press};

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
        assert_eq!(asking.join().expect("answered"), yes, "{button:?}");
    }
}
