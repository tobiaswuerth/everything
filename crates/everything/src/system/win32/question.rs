use core::ptr;

use windows_sys::Win32::UI::WindowsAndMessaging::{
    IDYES, MB_DEFBUTTON2, MB_ICONQUESTION, MB_SETFOREGROUND, MB_YESNO, MessageBoxW,
};

use super::console::wide;

#[cfg(test)]
mod tests;

// Asks a question with the answers Yes and No in a message box in front of other windows; Enter
// answers No, the answer that changes nothing.
pub(crate) fn ask(title: &str, question: &str) -> bool {
    let (text, caption) = (wide(question), wide(title));
    let style = MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2 | MB_SETFOREGROUND;
    // SAFETY: text and caption are NUL-terminated and outlive the call, and no owner window is
    // passed.
    let pressed = unsafe { MessageBoxW(ptr::null_mut(), text.as_ptr(), caption.as_ptr(), style) };
    pressed == IDYES
}
