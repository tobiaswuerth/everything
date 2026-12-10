use core::ptr;
use std::io::{self, Write};

use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::System::Console::{
    ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_HANDLE,
    STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    MB_ICONERROR, MB_ICONINFORMATION, MESSAGEBOX_STYLE, MessageBoxW,
};

#[cfg(test)]
mod tests;

const TITLE: &str = "everything";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stream {
    Error,
    Output,
}

impl Stream {
    fn has_handle(self) -> bool {
        // SAFETY: the call only reads one of this process's standard handles.
        let handle = unsafe { GetStdHandle(self.id()) };
        !handle.is_null() && handle != INVALID_HANDLE_VALUE
    }

    const fn icon(self) -> MESSAGEBOX_STYLE {
        match self {
            Self::Error => MB_ICONERROR,
            Self::Output => MB_ICONINFORMATION,
        }
    }

    const fn id(self) -> STD_HANDLE {
        match self {
            Self::Error => STD_ERROR_HANDLE,
            Self::Output => STD_OUTPUT_HANDLE,
        }
    }

    fn standard<T>(self, act: impl FnOnce(&mut dyn Write) -> T) -> T {
        match self {
            Self::Error => act(&mut io::stderr()),
            Self::Output => act(&mut io::stdout()),
        }
    }
}

// A window program started from a console has no standard handles unless they were redirected.
// It attaches to that console only to print, as a program attached to a console closes with it;
// started from Explorer, it has no console and shows the text in a message box.
#[derive(Debug)]
pub(crate) struct Console<'title> {
    parent: u32,
    stream: Stream,
    title: &'title str,
}

impl Console<'static> {
    pub(crate) const fn new(stream: Stream) -> Self {
        Self { parent: ATTACH_PARENT_PROCESS, stream, title: TITLE }
    }
}

impl Console<'_> {
    fn attached(&self) -> bool {
        // SAFETY: the call takes a process id and only changes the console this process uses.
        let attached = unsafe { AttachConsole(self.parent) };
        attached != 0
    }

    // Attaching sets the standard handles that were missing.
    fn reachable(&self) -> bool {
        self.stream.has_handle() || self.attached()
    }

    fn show(&self, text: &str) {
        let (message, caption) = (wide(text.trim_end()), wide(self.title));
        // With the default buttons: OK alone.
        let style = self.stream.icon();
        // SAFETY: message and caption are NUL-terminated and outlive the call, and no owner window
        // is passed.
        let _pressed =
            unsafe { MessageBoxW(ptr::null_mut(), message.as_ptr(), caption.as_ptr(), style) };
    }
}

impl Write for Console<'_> {
    fn flush(&mut self) -> io::Result<()> {
        self.stream.standard(|standard| standard.flush())
    }

    // The cli writes each message whole, so each message becomes one message box.
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.reachable() {
            self.stream.standard(|standard| standard.write(buf))
        } else {
            self.show(&String::from_utf8_lossy(buf));
            Ok(buf.len())
        }
    }
}

pub(super) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
