//! Files, as `files` serves them: OTTY's own operations of
//! `otty-plugin-operations`, their plain values turned into the types of
//! the SDK's bindings.

use otty_plugin_operations::{OperationError, ZstdCursor};

use crate::HostError;
use crate::files::{Batch, FileInfo};

impl From<OperationError> for HostError {
    /// Each error of OTTY's operations is the kind of `host-error` it
    /// names, with its text unchanged.
    fn from(error: OperationError) -> Self {
        match error {
            OperationError::NotAllowed(text) => HostError::NotAllowed(text),
            OperationError::NotFound(text) => HostError::NotFound(text),
            OperationError::TooBig(text) => HostError::TooBig(text),
            OperationError::TimedOut(text) => HostError::TimedOut(text),
            OperationError::Failed(text) => HostError::Failed(text),
        }
    }
}

/// The files whose paths match `glob`, listed as OTTY lists them, so a
/// variable may point outside the fixtures. A glob that is not absolute
/// or holds `..` is refused.
pub(super) fn list(glob: &str) -> Result<Vec<FileInfo>, HostError> {
    let found = otty_plugin_operations::list(glob)?;

    Ok(found
        .into_iter()
        .map(|info| {
            let (path, size, changed_ms) = info.into_parts();

            FileInfo {
                path,
                size,
                changed_ms,
            }
        })
        .collect())
}

/// The bytes of `path`, at most `max_bytes`.
pub(super) fn read(path: &str, max_bytes: u32) -> Result<Vec<u8>, HostError> {
    Ok(otty_plugin_operations::read_small_file(path, max_bytes)?)
}

/// Complete lines of `path` from `offset`, about `max_bytes` of them, only
/// those holding one of `markers`, read as OTTY reads them, with
/// `cursor` kept between the batches of a part.
pub(super) fn read_lines(
    cursor: &mut ZstdCursor,
    path: &str,
    offset: u64,
    max_bytes: u32,
    markers: &[Vec<u8>],
) -> Result<Batch, HostError> {
    let batch = otty_plugin_operations::read_lines(
        cursor, path, offset, max_bytes, markers,
    )?;

    let (lines, next_offset, skipped, at_end) = batch.into_parts();

    Ok(Batch {
        lines,
        next_offset,
        skipped,
        at_end,
    })
}
