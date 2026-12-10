use core::ptr;
use core::time::Duration;
use std::io;
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};

use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject};

#[cfg(test)]
mod tests;

// One millisecond short of INFINITE, so that every wait ends.
const LONGEST_WAIT: u32 = 0xFFFF_FFFE;

// An event that the processes of one session share by its name; setting it lets one waiter
// through, and the event ends with its last holder.
#[derive(Debug)]
pub(crate) struct Event(OwnedHandle);

impl Event {
    // Also tells whether another holder had made the event already.
    pub(crate) fn named(name: &str) -> io::Result<(Self, bool)> {
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // SAFETY: no security attributes are passed, and the name is NUL-terminated and outlives
        // the call.
        let handle = unsafe { CreateEventW(ptr::null(), 0, 0, wide.as_ptr()) };
        let outcome = io::Error::last_os_error();
        if handle.is_null() {
            return Err(outcome);
        }
        let existed = outcome.raw_os_error() == i32::try_from(ERROR_ALREADY_EXISTS).ok();
        // SAFETY: the handle was just created, and nothing else owns it.
        let owned = unsafe { OwnedHandle::from_raw_handle(handle) };
        Ok((Self(owned), existed))
    }

    // Setting an open event cannot fail.
    pub(crate) fn set(&self) {
        // SAFETY: the handle stays open while self lives.
        let _set = unsafe { SetEvent(self.0.as_raw_handle()) };
    }

    pub(crate) fn try_clone(&self) -> io::Result<Self> {
        Ok(Self(self.0.try_clone()?))
    }

    // Whether the event was set within the patience; letting a waiter through resets it.
    pub(crate) fn wait(&self, patience: Duration) -> bool {
        let millis =
            u32::try_from(patience.as_millis()).map_or(LONGEST_WAIT, |ms| ms.min(LONGEST_WAIT));
        // SAFETY: the handle stays open while self lives.
        let outcome = unsafe { WaitForSingleObject(self.0.as_raw_handle(), millis) };
        outcome == WAIT_OBJECT_0
    }
}
