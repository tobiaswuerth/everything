// Owner decision 2026-12-10: the one module that calls the Windows API. Each call sits in a safe
// function that owns everything the call touches; xtask keeps unsafe code out of every other module.
#![expect(unsafe_code, reason = "calls the Windows API behind safe functions")]

mod console;
mod delete;
#[cfg(test)]
mod dialog;
mod drives;
mod event;
mod foreground;
mod frame;
#[cfg(test)]
mod hidden;
mod identity;
mod listing;
mod names;
mod path;
mod question;
mod registry;

pub(crate) use console::{Console, Stream};
pub(crate) use delete::delete;
#[cfg(test)]
pub(crate) use dialog::{Press, press};
pub(crate) use drives::fixed_drives;
pub(crate) use event::Event;
pub(crate) use foreground::lend_foreground;
pub(crate) use frame::{dark_title_bar, on_a_monitor};
#[cfg(test)]
pub(crate) use hidden::HiddenWindow;
pub(crate) use identity::identity;
pub(crate) use listing::{Entry, list};
pub(crate) use names::{long_name, same_name};
pub(crate) use path::verbatim;
pub(crate) use question::ask;
pub(crate) use registry::{Key, Raw, Values};
#[cfg(test)]
pub(crate) use registry::{app_hive, deleted_key, set_binary};
