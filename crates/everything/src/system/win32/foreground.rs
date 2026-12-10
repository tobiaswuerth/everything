use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

// Windows keeps a program in the background from taking the foreground. A program just started
// by the user may lend that right, so the running app it asks to show its window comes forward
// instead of only flashing in the taskbar. Started in the background, it has no right to lend.
pub(crate) fn lend_foreground() {
    // SAFETY: the call takes a process id and only grants other processes the foreground.
    let _lent = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
}
