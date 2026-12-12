#[cfg(test)]
use core::iter;
use core::{fmt, ptr};
use std::io;
#[cfg(test)]
use std::os::windows::ffi::OsStrExt as _;
#[cfg(test)]
use std::path::Path;

use windows_sys::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS, ERROR_UNSUPPORTED_TYPE, WIN32_ERROR,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_ROUTINE_FLAGS,
    REG_SAM_FLAGS, REG_SZ, REG_VALUE_TYPE, RRF_NOEXPAND, RRF_RT_ANY, RRF_RT_REG_BINARY,
    RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteKeyValueW, RegGetValueW, RegSetValueExW,
};
#[cfg(test)]
use windows_sys::Win32::System::Registry::{
    KEY_ALL_ACCESS, REG_BINARY, RegDeleteKeyW, RegLoadAppKeyW,
};

use super::console::wide;

#[cfg(test)]
mod tests;

// Most values fit the first read; a longer one is read again at the size Windows names.
const FIRST_READ: usize = 512;

// A value as the registry keeps it: its kind and its bytes, variables left unexpanded, so that it
// can be written back exactly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Raw {
    bytes: Vec<u8>,
    kind: REG_VALUE_TYPE,
}

// The values below a key of the registry, by subkey and name. A value of another kind than asked
// for reads as none, as a program that asks for text does not see it; writing replaces it.
pub(crate) trait Values: fmt::Debug {
    fn binary(&self, subkey: &str, name: &str) -> io::Result<Option<Vec<u8>>>;
    // Deleting a value that is not there, or whose key is not, succeeds.
    fn delete(&self, subkey: &str, name: &str) -> io::Result<()>;
    fn raw(&self, subkey: &str, name: &str) -> io::Result<Option<Raw>>;
    fn set_raw(&self, subkey: &str, name: &str, raw: &Raw) -> io::Result<()>;
    fn set_string(&self, subkey: &str, name: &str, text: &str) -> io::Result<()>;
    fn string(&self, subkey: &str, name: &str) -> io::Result<Option<String>>;
}

// A key of the registry: the current user's, or for tests a hive of their own in a file, which
// Windows unloads once its last key is closed.
#[derive(Debug)]
pub(crate) struct Key {
    handle: HKEY,
    owned: bool,
}

impl Key {
    fn created(&self, subkey: &str, access: REG_SAM_FLAGS) -> io::Result<Self> {
        let path = wide(subkey);
        let mut handle = ptr::null_mut();
        // SAFETY: the path is NUL-terminated and outlives the call, which writes only the handle.
        let status = unsafe {
            RegCreateKeyExW(
                self.handle,
                path.as_ptr(),
                0,
                ptr::null(),
                REG_OPTION_NON_VOLATILE,
                access,
                ptr::null(),
                &raw mut handle,
                ptr::null_mut(),
            )
        };
        checked(status).map(|()| Self { handle, owned: true })
    }

    pub(crate) const fn current_user() -> Self {
        Self { handle: HKEY_CURRENT_USER, owned: false }
    }

    // A value that grew between the size Windows named and the next read is read again.
    fn value(&self, subkey: &str, name: &str, flags: REG_ROUTINE_FLAGS) -> io::Result<Option<Raw>> {
        let (path, value) = (wide(subkey), wide(name));
        let mut data = vec![0_u8; FIRST_READ];
        let mut kind: REG_VALUE_TYPE = 0;
        loop {
            let mut size = u32::try_from(data.len()).unwrap_or(u32::MAX);
            // SAFETY: both names are NUL-terminated, data holds the size given, and the call
            // writes no more than that before it replaces the size with the value's, and the
            // value's kind into kind.
            let status = unsafe {
                RegGetValueW(
                    self.handle,
                    path.as_ptr(),
                    value.as_ptr(),
                    flags,
                    &raw mut kind,
                    data.as_mut_ptr().cast(),
                    &raw mut size,
                )
            };
            let length = usize::try_from(size).unwrap_or(usize::MAX);
            match status {
                ERROR_SUCCESS => {
                    data.truncate(length);
                    return Ok(Some(Raw { bytes: data, kind }));
                }
                ERROR_FILE_NOT_FOUND | ERROR_UNSUPPORTED_TYPE => return Ok(None),
                ERROR_MORE_DATA => data.resize(length, 0),
                _ => return Err(failed(status)),
            }
        }
    }
}

impl Values for Key {
    fn binary(&self, subkey: &str, name: &str) -> io::Result<Option<Vec<u8>>> {
        Ok(self.value(subkey, name, RRF_RT_REG_BINARY)?.map(|raw| raw.bytes))
    }

    fn delete(&self, subkey: &str, name: &str) -> io::Result<()> {
        let (path, value) = (wide(subkey), wide(name));
        // SAFETY: both names are NUL-terminated and outlive the call.
        let status = unsafe { RegDeleteKeyValueW(self.handle, path.as_ptr(), value.as_ptr()) };
        if status == ERROR_FILE_NOT_FOUND { Ok(()) } else { checked(status) }
    }

    fn raw(&self, subkey: &str, name: &str) -> io::Result<Option<Raw>> {
        self.value(subkey, name, RRF_RT_ANY | RRF_NOEXPAND)
    }

    fn set_raw(&self, subkey: &str, name: &str, raw: &Raw) -> io::Result<()> {
        let key = self.created(subkey, KEY_SET_VALUE)?;
        let value = wide(name);
        let length = u32::try_from(raw.bytes.len()).unwrap_or(u32::MAX);
        let bytes = raw.bytes.as_ptr();
        // SAFETY: the name is NUL-terminated, the bytes hold at least the length given, and both
        // outlive the call.
        let status =
            unsafe { RegSetValueExW(key.handle, value.as_ptr(), 0, raw.kind, bytes, length) };
        checked(status)
    }

    fn set_string(&self, subkey: &str, name: &str, text: &str) -> io::Result<()> {
        let bytes: Vec<u8> = wide(text).iter().flat_map(|unit| unit.to_le_bytes()).collect();
        self.set_raw(subkey, name, &Raw { bytes, kind: REG_SZ })
    }

    fn string(&self, subkey: &str, name: &str) -> io::Result<Option<String>> {
        let read = self.value(subkey, name, RRF_RT_REG_SZ)?;
        Ok(read.map(|Raw { bytes, kind: _ }| {
            let (pairs, _odd) = bytes.as_chunks::<2>();
            let units: Vec<u16> = pairs
                .iter()
                .map(|&pair| u16::from_le_bytes(pair))
                .take_while(|&unit| unit != 0)
                .collect();
            String::from_utf16_lossy(&units)
        }))
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        if self.owned {
            // SAFETY: the key was opened for this value alone, which closes it once.
            let _closed = unsafe { RegCloseKey(self.handle) };
        }
    }
}

// For tests: a hive of their own in the file, created empty where it is missing.
#[cfg(test)]
pub(crate) fn app_hive(file: &Path) -> io::Result<Key> {
    let name: Vec<u16> = file.as_os_str().encode_wide().chain(iter::once(0)).collect();
    let mut handle = ptr::null_mut();
    // SAFETY: the name is NUL-terminated and outlives the call, which writes only the handle.
    let status = unsafe { RegLoadAppKeyW(name.as_ptr(), &raw mut handle, KEY_ALL_ACCESS, 0, 0) };
    checked(status).map(|()| Key { handle, owned: true })
}

fn checked(status: WIN32_ERROR) -> io::Result<()> {
    if status == ERROR_SUCCESS { Ok(()) } else { Err(failed(status)) }
}

// For tests: a key deleted while it is still open, through which every read and write fails.
#[cfg(test)]
pub(crate) fn deleted_key(root: &Key, subkey: &str) -> io::Result<Key> {
    let opened = root.created(subkey, KEY_ALL_ACCESS)?;
    let path = wide(subkey);
    // SAFETY: the path is NUL-terminated and outlives the call.
    let status = unsafe { RegDeleteKeyW(root.handle, path.as_ptr()) };
    checked(status).map(|()| opened)
}

fn failed(status: WIN32_ERROR) -> io::Error {
    io::Error::from_raw_os_error(i32::try_from(status).unwrap_or(i32::MAX))
}

// For tests: a value of raw bytes, as Task Manager writes them.
#[cfg(test)]
pub(crate) fn set_binary(key: &Key, subkey: &str, name: &str, bytes: &[u8]) -> io::Result<()> {
    key.set_raw(subkey, name, &Raw { bytes: bytes.to_vec(), kind: REG_BINARY })
}
