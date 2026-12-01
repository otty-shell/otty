//! Opening a file the plugin names to read it, only when it is a regular
//! file.

use std::fs::{self, File};
use std::io;
use std::path::Path;

/// The file `path` opened to read. A link counts as the file it points
/// at. Anything but a regular file, such as a FIFO, whose open would wait
/// for a writer for ever, or a device, is refused before it is opened.
pub(crate) fn open_regular_file(path: &Path) -> io::Result<File> {
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() {
        return Err(io::Error::other("it is not a regular file"));
    }

    File::open(path)
}
