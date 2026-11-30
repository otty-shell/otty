//! The host operations a plugin imports, `otty:host`: one binding per
//! version, and their implementation for the state of a call. The file
//! and SQLite operations themselves are `otty-plugin-operations`, which
//! the SDK's test host serves too; this module turns their plain values
//! into the bindings' types.

mod http;
mod keyring;
mod local_offset;
mod operation_error;
mod programs;
mod remove;
mod serve;
mod terminal;
pub mod v0_1;

pub use otty_plugin_operations::OperationError;

pub(crate) use crate::operations::keyring::KEYRING_READ_LIMIT;
pub(crate) use crate::operations::operation_error::table_error;
pub(crate) use crate::operations::serve::list_files;
