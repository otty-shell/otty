//! The host operations a plugin imports, `otty:host`: one binding per
//! version, and their implementation for a call's [`CallState`].
//!
//! [`CallState`]: crate::CallState

mod http;
mod keyring;
mod lines;
mod listing;
mod local_offset;
mod operation_error;
mod programs;
mod remove;
mod serve;
mod small_file;
mod sqlite_query;
mod terminal;
pub mod v0_1;

pub(crate) use crate::operations::lines::ZstdCursor;
pub(crate) use crate::operations::listing::list as list_files;
pub use crate::operations::operation_error::OperationError;
