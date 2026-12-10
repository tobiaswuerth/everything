use std::path::PathBuf;

use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives, QueryDosDeviceW};
use windows_sys::Win32::System::WindowsProgramming::DRIVE_FIXED;

#[cfg(test)]
mod tests;

// A device name is a few dozen units long; this holds any.
const DEVICE_CAPACITY: usize = 1024;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn device_of(letter: char) -> Vec<u16> {
    let drive = wide(&format!("{letter}:"));
    let mut buffer = vec![0_u16; DEVICE_CAPACITY];
    let capacity = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
    // SAFETY: drive is NUL-terminated and outlives the call, and buffer is writable for the
    // capacity passed, which is its length.
    let written = unsafe { QueryDosDeviceW(drive.as_ptr(), buffer.as_mut_ptr(), capacity) };
    buffer.truncate(usize::try_from(written).unwrap_or(0));
    buffer
}

// Drives made with subst name a folder of another drive; their device starts with \??\.
fn is_local_disk(drive_type: u32, device: &[u16]) -> bool {
    let folder = r"\??\".encode_utf16().collect::<Vec<u16>>();
    drive_type == DRIVE_FIXED && !device.starts_with(&folder)
}

// Network, removable and optical drives, and drives made with subst, are left out: they may be
// slow or gone, or hold what another drive holds.
pub(crate) fn fixed_drives() -> Vec<PathBuf> {
    // SAFETY: the call takes no arguments.
    let present = unsafe { GetLogicalDrives() };
    (b'A'..=b'Z')
        .zip(0_u32..)
        .filter(|&(_, bit)| present.checked_shr(bit).is_some_and(|rest| rest & 1 == 1))
        .map(|(letter, _)| char::from(letter))
        .filter(|&letter| {
            let root = wide(&format!(r"{letter}:\"));
            // SAFETY: root is NUL-terminated and outlives the call.
            let drive_type = unsafe { GetDriveTypeW(root.as_ptr()) };
            is_local_disk(drive_type, &device_of(letter))
        })
        .map(|letter| PathBuf::from(format!(r"{letter}:\")))
        .collect()
}
