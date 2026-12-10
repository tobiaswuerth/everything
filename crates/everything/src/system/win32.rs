// Owner decision 2026-12-10: the one module that calls the Windows API. Each call sits in a safe
// function that owns everything the call touches; xtask keeps unsafe code out of every other module.
#![expect(unsafe_code, reason = "calls the Windows API behind safe functions")]

mod drives;
mod listing;
mod names;
mod path;

pub(crate) use drives::fixed_drives;
pub(crate) use listing::{Entry, list};
pub(crate) use names::long_name;
pub(crate) use path::verbatim;
