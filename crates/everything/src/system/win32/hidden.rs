use core::ffi::c_void;
use core::num::NonZeroIsize;
use core::ptr;

use raw_window_handle::{
    HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmGetWindowAttribute};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, WS_OVERLAPPEDWINDOW,
};

use super::console::wide;

// A window of the system's STATIC class with a title bar, never shown, for tests of what the app
// does to its window.
#[derive(Debug)]
pub(crate) struct HiddenWindow(HWND);

impl HiddenWindow {
    // One with its top left corner at the point given, in pixels.
    pub(crate) fn at(left: i32, top: i32) -> Self {
        let class = wide("STATIC");
        let none = ptr::null_mut();
        // SAFETY: the class name is NUL-terminated and outlives the call; the window has no title,
        // parent, menu, instance or creation data, and any corner is valid.
        let window = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                ptr::null(),
                WS_OVERLAPPEDWINDOW,
                left,
                top,
                200,
                100,
                none,
                none,
                none,
                ptr::null(),
            )
        };
        assert!(!window.is_null(), "a hidden window");
        Self(window)
    }

    // Whether its title bar is drawn dark.
    pub(crate) fn dark(&self) -> bool {
        let mut value = -1_i32;
        let size = u32::try_from(size_of::<i32>()).expect("four bytes");
        let target = ptr::from_mut(&mut value).cast::<c_void>();
        let attribute = DWMWA_USE_IMMERSIVE_DARK_MODE.cast_unsigned();
        // SAFETY: the window is open while self lives, and target points to an i32 of the size
        // passed.
        let read = unsafe { DwmGetWindowAttribute(self.0, attribute, target, size) };
        assert_eq!(read, 0_i32, "the title bar's theme can be read");
        value != 0_i32
    }

    pub(crate) fn handle(&self) -> isize {
        self.0.addr().cast_signed()
    }

    pub(crate) fn new() -> Self {
        Self::at(0, 0)
    }
}

impl Drop for HiddenWindow {
    fn drop(&mut self) {
        // SAFETY: this thread made the window, and it is destroyed once.
        let _destroyed = unsafe { DestroyWindow(self.0) };
    }
}

impl HasWindowHandle for HiddenWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let handle = NonZeroIsize::new(self.handle()).expect("a window");
        let raw = RawWindowHandle::Win32(Win32WindowHandle::new(handle));
        // SAFETY: the window stays open while self lives, and the handle borrows self.
        Ok(unsafe { WindowHandle::borrow_raw(raw) })
    }
}
