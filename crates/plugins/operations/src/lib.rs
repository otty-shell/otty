//! The host operations of OTTY plugins that read files and SQLite
//! databases (spec 2026-11-19-agent-plugins, "Host operations"), with
//! their limits: [`list`] the files of a glob, [`read_small_file`],
//! [`read_lines`] of a file batch by batch, and [`query`] a database
//! read-only.
//!
//! OTTY's plugin host and the test host of `otty-plugin-sdk` both serve
//! these operations with this code, so a plugin's tests see what OTTY
//! does. The operations take and give plain values; each host turns them
//! into the types of its own WIT bindings. Why an operation refused or
//! failed is an [`OperationError`], one kind for each kind of the WIT
//! `host-error`.
//!
//! A plugin has full access (ADR 0002): no operation checks what the
//! plugin may reach. Only the limits keep a call short and its memory
//! small.

mod lines;
mod listing;
mod operation_error;
mod regular_file;
mod small_file;
mod sqlite_query;
#[cfg(test)]
mod testing;

pub use crate::lines::{BATCH_CAP, Batch, ZstdCursor, read_lines};
pub use crate::listing::{FileInfo, MOST_FILES, list};
pub use crate::operation_error::OperationError;
pub use crate::small_file::{READ_CAP, read_small_file};
pub use crate::sqlite_query::{MOST_ROWS, QUERY_TIMEOUT, SqlValue, query};
