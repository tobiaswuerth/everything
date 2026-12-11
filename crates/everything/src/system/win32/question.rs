use core::ptr;
use std::io;

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IDYES, MB_DEFBUTTON2, MB_ICONQUESTION, MB_SETFOREGROUND, MB_YESNO, MessageBoxW,
};

use super::console::wide;

#[cfg(test)]
mod tests;

// Asks a question with the answers Yes and No in a message box in front of other windows; Enter
// answers No, the answer that changes nothing.
pub(crate) fn ask(title: &str, question: &str) -> io::Result<bool> {
    asked_over(ptr::null_mut(), title, question)
}

fn asked_over(owner: HWND, title: &str, question: &str) -> io::Result<bool> {
    let (text, caption) = (wide(question), wide(title));
    let style = MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2 | MB_SETFOREGROUND;
    // SAFETY: text and caption are NUL-terminated and outlive the call; Windows checks the owner.
    let pressed = unsafe { MessageBoxW(owner, text.as_ptr(), caption.as_ptr(), style) };
    if pressed == 0_i32 {
        return Err(io::Error::last_os_error());
    }
    Ok(pressed == IDYES)
}
