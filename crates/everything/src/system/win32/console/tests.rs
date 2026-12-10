use core::ptr;
use core::time::Duration;
use std::fs::{self, File, OpenOptions};
use std::io::{Read as _, Write as _};
use std::os::windows::io::AsRawHandle as _;
use std::os::windows::process::CommandExt as _;
use std::process::{self, Child, Command, Stdio};
use std::thread;

use windows_sys::Win32::System::Console::{
    COORD, FreeConsole, ReadConsoleOutputCharacterW, STD_ERROR_HANDLE, STD_HANDLE,
    STD_OUTPUT_HANDLE, SetStdHandle,
};

use super::{Console, Stream};
use crate::system::win32::{Press, press};

// How long a message box may take to show.
const PATIENCE: Duration = Duration::from_secs(5);

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
// No process has this id: attaching to its console fails.
const NO_PROCESS: u32 = 0xFFFF_FFF0;

// A console without a window, kept by a cmd that waits for input until it is ended.
struct Host(Child);

impl Drop for Host {
    fn drop(&mut self) {
        let _killed = self.0.kill();
        let _ended = self.0.wait();
    }
}

// Its console is ready once cmd has answered.
fn host() -> Host {
    let mut child = Command::new("cmd")
        .args(["/k", "echo ready"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("cmd starts");
    let mut answer = [0_u8; 5];
    child.stdout.as_mut().expect("piped").read_exact(&mut answer).expect("cmd answers");
    Host(child)
}

// As a window program started without a redirection: no console and no standard handles.
fn without_handles(streams: &[STD_HANDLE]) {
    // SAFETY: the call takes no arguments and only detaches this process from its console.
    let _freed = unsafe { FreeConsole() };
    for &stream in streams {
        // SAFETY: a null standard handle means that the stream has none.
        let _set = unsafe { SetStdHandle(stream, ptr::null_mut()) };
    }
}

fn screen() -> String {
    let console = OpenOptions::new().read(true).write(true).open("CONOUT$").expect("a console");
    let mut text = vec![0_u16; 0x4000];
    let capacity = u32::try_from(text.len()).expect("fits");
    let mut read = 0_u32;
    let start = COORD { X: 0, Y: 0 };
    // SAFETY: the console handle is open, text is writable for the capacity passed, and read is
    // writable.
    let _done = unsafe {
        ReadConsoleOutputCharacterW(
            console.as_raw_handle(),
            text.as_mut_ptr(),
            capacity,
            start,
            &raw mut read,
        )
    };
    let length = usize::try_from(read).expect("fits");
    String::from_utf16_lossy(text.get(..length).expect("within the buffer"))
}

#[test]
fn text_reaches_the_console_the_program_was_started_from() {
    let console_host = host();
    without_handles(&[STD_OUTPUT_HANDLE]);
    let mut console = Console { parent: console_host.0.id(), stream: Stream::Output, title: "" };
    console.write_all(b"everything 9.9.9").expect("written");
    console.flush().expect("flushed");
    assert!(screen().contains("everything 9.9.9"));
}

#[test]
fn a_redirected_stream_is_written_without_any_console() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let path = dir.path().join("errors.txt");
    let file = File::create(&path).expect("created");
    without_handles(&[]);
    // SAFETY: the file stays open until the test ends.
    let _set = unsafe { SetStdHandle(STD_ERROR_HANDLE, file.as_raw_handle()) };
    let mut console = Console { parent: NO_PROCESS, stream: Stream::Error, title: "" };
    console.write_all(b"error: x\n").expect("written");
    console.flush().expect("flushed");
    assert_eq!(fs::read_to_string(&path).expect("read"), "error: x\n");
}

#[test]
fn without_any_console_the_text_is_shown_in_a_message_box() {
    without_handles(&[STD_OUTPUT_HANDLE, STD_ERROR_HANDLE]);
    for (stream, text) in [(Stream::Output, "usage: everything"), (Stream::Error, "error: gone")] {
        let caption = format!("everything {} {stream:?}", process::id());
        let shown = {
            let owned = caption.clone();
            thread::spawn(move || {
                let mut console = Console { parent: NO_PROCESS, stream, title: &owned };
                console.write_all(format!("{text}\n").as_bytes())
            })
        };
        let closed = press(&caption, Press::Close, PATIENCE).map(|(read, _)| read);
        assert_eq!(closed.as_deref(), Some(text), "{stream:?}");
        shown.join().expect("the box closed").expect("written");
    }
}
