use core::ffi::c_void;
use core::ptr;

use windows_sys::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromWindow};

#[cfg(test)]
mod tests;

// Draws a window's title bar dark or light. Windows draws it in the system's theme until told
// otherwise, and a change on a shown window fades in, so the app sets it before the window is
// first shown. Where the call fails, as for a handle that is no window, eframe sets the title bar
// once the first frame is shown.
pub(crate) fn dark_title_bar(window: isize, dark: bool) {
    let value = i32::from(dark);
    let size = u32::try_from(size_of::<i32>()).unwrap_or(u32::MAX);
    let handle = ptr::without_provenance_mut::<c_void>(window.cast_unsigned());
    let attribute = DWMWA_USE_IMMERSIVE_DARK_MODE.cast_unsigned();
    let source = ptr::from_ref(&value).cast::<c_void>();
    // SAFETY: source points to an i32 of the size passed that outlives the call; the system checks
    // the window handle and fails the call for one that is no window.
    let _set = unsafe { DwmSetWindowAttribute(handle, attribute, source, size) };
}

// Whether any part of the window lies on a monitor. Windows does not bring back a window placed
// beyond every monitor, as one restored to where an unplugged monitor was.
pub(crate) fn on_a_monitor(window: isize) -> bool {
    let handle = ptr::without_provenance_mut::<c_void>(window.cast_unsigned());
    // SAFETY: the call only reads the window's rectangle, and gives null for a handle that is no
    // window as for one beyond every monitor.
    let monitor = unsafe { MonitorFromWindow(handle, MONITOR_DEFAULTTONULL) };
    !monitor.is_null()
}
