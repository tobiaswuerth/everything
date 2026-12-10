#[cfg(test)]
use core::ffi::c_void;
use core::ptr;
use core::time::Duration;
use std::io;
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};

use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, WAIT_OBJECT_0};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
#[cfg(test)]
use windows_sys::Win32::Security::{
    ACL, ACL_REVISION, InitializeAcl, InitializeSecurityDescriptor, SECURITY_DESCRIPTOR,
    SetSecurityDescriptorDacl,
};
use windows_sys::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject};

#[cfg(test)]
mod tests;

// One millisecond short of INFINITE, so that every wait ends.
const LONGEST_WAIT: u32 = 0xFFFF_FFFE;
// The only revision of a security descriptor.
#[cfg(test)]
const SECURITY_DESCRIPTOR_REVISION: u32 = 1;

// An event that the processes of one session share by its name; setting it lets one waiter
// through, and the event ends with its last holder.
#[derive(Debug)]
pub(crate) struct Event(OwnedHandle);

impl Event {
    // For tests: an event as one made by another user or an administrator looks to this process,
    // which may not open it again.
    #[cfg(test)]
    pub(crate) fn denying(name: &str) -> io::Result<Self> {
        let mut acl = ACL::default();
        let length = u32::try_from(size_of::<ACL>()).unwrap_or(u32::MAX);
        // SAFETY: acl is an ACL of the length passed.
        let _empty = unsafe { InitializeAcl(&raw mut acl, length, ACL_REVISION) };
        let mut descriptor = SECURITY_DESCRIPTOR::default();
        let target = ptr::from_mut(&mut descriptor).cast::<c_void>();
        // SAFETY: target points to a SECURITY_DESCRIPTOR.
        let _ready = unsafe { InitializeSecurityDescriptor(target, SECURITY_DESCRIPTOR_REVISION) };
        // SAFETY: the descriptor is initialised, and acl outlives every use of it below.
        let _granted = unsafe { SetSecurityDescriptorDacl(target, 1, &raw const acl, 0) };
        let size = u32::try_from(size_of::<SECURITY_ATTRIBUTES>()).unwrap_or(u32::MAX);
        let attributes =
            SECURITY_ATTRIBUTES { nLength: size, lpSecurityDescriptor: target, bInheritHandle: 0 };
        Self::made(name, Some(&attributes)).map(|(event, _)| event)
    }

    fn made(name: &str, attributes: Option<&SECURITY_ATTRIBUTES>) -> io::Result<(Self, bool)> {
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let security = attributes.map_or(ptr::null(), ptr::from_ref);
        // SAFETY: security is null or points to attributes that outlive the call, and the name is
        // NUL-terminated and outlives it too.
        let handle = unsafe { CreateEventW(security, 0, 0, wide.as_ptr()) };
        let outcome = io::Error::last_os_error();
        if handle.is_null() {
            return Err(outcome);
        }
        let existed = outcome.raw_os_error() == i32::try_from(ERROR_ALREADY_EXISTS).ok();
        // SAFETY: the handle was just created, and nothing else owns it.
        let owned = unsafe { OwnedHandle::from_raw_handle(handle) };
        Ok((Self(owned), existed))
    }

    // Also tells whether another holder had made the event already.
    pub(crate) fn named(name: &str) -> io::Result<(Self, bool)> {
        Self::made(name, None)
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
