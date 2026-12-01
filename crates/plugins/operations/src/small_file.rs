//! `files.read`: the bytes of a small file.

use std::io::Read;
use std::path::Path;

use crate::OperationError;
use crate::regular_file::open_regular_file;

/// The most bytes `files.read` gives (spec "Host operations").
pub const READ_CAP: u32 = 4 * 1024 * 1024;

/// The bytes of the file `path`, at most `max_bytes` and [`READ_CAP`],
/// such as a config file or a JSON file that holds a key. Anything but a
/// regular file, such as a FIFO, fails without being opened.
///
/// ```
/// use otty_plugin_operations::{OperationError, read_small_file};
///
/// let missing = read_small_file("/no/such/otty-file.json", 1024);
///
/// assert!(matches!(missing, Err(OperationError::NotFound(_))));
/// ```
pub fn read_small_file(
    path: &str,
    max_bytes: u32,
) -> Result<Vec<u8>, OperationError> {
    let path = Path::new(path);

    let limit = max_bytes.min(READ_CAP);
    let mut bytes = Vec::new();
    open_regular_file(path)
        .and_then(|file| {
            file.take(u64::from(limit) + 1).read_to_end(&mut bytes)
        })
        .map_err(|error| OperationError::of_io(&error, path))?;

    if bytes.len() > limit as usize {
        return Err(OperationError::TooBig(format!(
            "{} is more than {limit} bytes",
            path.display()
        )));
    }

    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use crate::testing::make_fifo;
    use crate::testing::{TempDir, debug_err, write_file};

    fn read(
        home: &TempDir,
        relative: &str,
        max: u32,
    ) -> Result<Vec<u8>, String> {
        let path = home.path().join(relative).display().to_string();

        debug_err(read_small_file(&path, max))
    }

    #[test]
    fn a_file_is_read() {
        let home = TempDir::new();
        write_file(&home.path().join(".alpha/state.json"), b"{\"v\":1}");

        assert_eq!(
            read(&home, ".alpha/state.json", 1024),
            Ok(b"{\"v\":1}".to_vec())
        );
    }

    /// Issue 02 of spec 2026-11-27-plugins-on-trust: a plugin reads the
    /// file that holds a key itself and parses it, as any other file.
    #[test]
    fn a_file_that_holds_a_key_is_read_whole() {
        let home = TempDir::new();
        let text = b"{\"tokens\":{\"access_token\":\"ex-made-up-token\"}}";
        write_file(&home.path().join(".beta/auth.json"), text);

        assert_eq!(read(&home, ".beta/auth.json", 1024), Ok(text.to_vec()));
    }

    #[test]
    fn a_missing_file_is_not_found() {
        let home = TempDir::new();

        let read = read(&home, ".alpha/missing.json", 1024);

        assert!(
            read.as_ref()
                .is_err_and(|error| error.starts_with("NotFound(")),
            "{read:?}"
        );
    }

    /// Issue 07 of spec 2026-11-27-plugins-on-trust: a FIFO is refused
    /// before it is opened, so the read never waits for a writer.
    #[cfg(unix)]
    #[test]
    fn a_fifo_is_refused_without_opening_it() {
        let home = TempDir::new();
        let path = home.path().join("pipe");
        make_fifo(&path);

        let read = read(&home, "pipe", 1024);

        assert_eq!(
            read,
            Err(format!(
                "Failed({:?})",
                format!("{}: it is not a regular file", path.display())
            ))
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_file_is_read_as_the_file() {
        let home = TempDir::new();
        write_file(&home.path().join(".alpha/state.json"), b"{}");
        std::os::unix::fs::symlink(
            home.path().join(".alpha/state.json"),
            home.path().join("link.json"),
        )
        .expect("a link");

        assert_eq!(read(&home, "link.json", 1024), Ok(b"{}".to_vec()));
    }

    #[test]
    fn a_file_larger_than_asked_is_too_big() {
        let home = TempDir::new();
        write_file(&home.path().join(".alpha/big.log"), &[b'a'; 11]);

        let read = read(&home, ".alpha/big.log", 10);

        assert!(
            read.as_ref()
                .is_err_and(|error| error.starts_with("TooBig(")),
            "{read:?}"
        );
    }
}
