use core::time::Duration;
use std::sync::mpsc;

use windows_sys::Win32::UI::WindowsAndMessaging::{
    DM_GETDEFID, FindWindowW, GetDlgItemTextW, IDNO, IDYES, PostMessageW, SendMessageW, WM_CLOSE,
    WM_COMMAND,
};

use super::console::wide;

#[cfg(test)]
mod tests;

// How often a box is looked for.
const STEP: Duration = Duration::from_millis(10);
// The control of a message box that holds its text.
const MESSAGE_TEXT: i32 = 0xFFFF;

// What a test does to a message box once it shows.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Press {
    Close,
    No,
    Yes,
}

// Waits for a message box of the title to show its text, then presses as a user would. Returns the
// text and the button that Enter presses, or nothing when no box showed within the patience.
pub(crate) fn press(title: &str, button: Press, patience: Duration) -> Option<(String, i32)> {
    let (class, name) = (wide("#32770"), wide(title));
    let (_keep, pause) = mpsc::channel::<()>();
    let attempts = patience.as_millis().div_ceil(STEP.as_millis());
    for _attempt in 0..attempts {
        // SAFETY: class and name are NUL-terminated and outlive the call.
        let window = unsafe { FindWindowW(class.as_ptr(), name.as_ptr()) };
        let mut text = vec![0_u16; 1024];
        let capacity = i32::try_from(text.len()).ok()?;
        // SAFETY: a null window has no items, and text is writable for the capacity passed.
        let length = unsafe { GetDlgItemTextW(window, MESSAGE_TEXT, text.as_mut_ptr(), capacity) };
        if length > 0 {
            // SAFETY: a message may be sent to any window handle.
            let default = unsafe { SendMessageW(window, DM_GETDEFID, 0, 0) } & 0xFFFF;
            let (message, command) = match button {
                Press::Close => (WM_CLOSE, 0_i32),
                Press::No => (WM_COMMAND, IDNO),
                Press::Yes => (WM_COMMAND, IDYES),
            };
            let parameter = usize::try_from(command).ok()?;
            // SAFETY: a message may be posted to any window handle.
            let _posted = unsafe { PostMessageW(window, message, parameter, 0) };
            let shown = String::from_utf16_lossy(text.get(..usize::try_from(length).ok()?)?);
            return Some((shown, i32::try_from(default).ok()?));
        }
        let _waited = pause.recv_timeout(STEP);
    }
    None
}
