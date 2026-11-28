//! Files of the fixtures folder, as `files` serves them.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use globset::GlobBuilder;
use memchr::memmem::Finder;

use crate::HostError;
use crate::files::{Batch, FileInfo};

/// The most files `list` gives (spec "Host operations").
const MOST_FILES: usize = 100_000;

/// The most bytes `read` gives.
const READ_CAP: u32 = 4 * 1024 * 1024;

/// The first bytes of a zstd frame: such a file is decoded, as the host
/// decodes it.
const ZSTD_MAGIC: [u8; 4] = [0x28, 0xb5, 0x2f, 0xfd];

/// The files whose paths match `glob`. As OTTY does, the walk starts in
/// the folder of the glob's plain names before its first pattern, so a
/// variable may point outside the fixtures. A glob that is not absolute
/// or holds `..` is refused.
pub(super) fn list(glob: &str) -> Result<Vec<FileInfo>, HostError> {
    let is_plain_absolute = glob
        .strip_prefix('/')
        .is_some_and(|relative| !relative.split('/').any(|part| part == ".."));
    if !is_plain_absolute {
        return Err(HostError::Failed(format!(
            "`{glob}` is not an absolute glob with no `..`"
        )));
    }

    let matcher = GlobBuilder::new(glob)
        .literal_separator(true)
        .build()
        .map_err(|error| HostError::Failed(format!("`{glob}`: {error}")))?
        .compile_matcher();

    // A glob with a pattern right below `/` is never walked: the test
    // host walks every file under the start, not level by level.
    let start = walk_start(glob);
    let mut paths = Vec::new();
    if start == Path::new("/") {
        return Ok(Vec::new());
    }
    if start.is_file() {
        paths.push(start);
    } else {
        collect_files(&start, &mut paths);
    }

    let found = paths
        .into_iter()
        .filter(|path| matcher.is_match(path))
        .take(MOST_FILES)
        .filter_map(|path| file_info(&path))
        .collect();

    Ok(found)
}

/// The bytes of `path`, at most `max_bytes`.
pub(super) fn read(path: &str, max_bytes: u32) -> Result<Vec<u8>, HostError> {
    let path = PathBuf::from(path);

    let limit = max_bytes.min(READ_CAP);
    let mut bytes = Vec::new();
    fs::File::open(&path)
        .and_then(|file| {
            file.take(u64::from(limit) + 1).read_to_end(&mut bytes)
        })
        .map_err(|error| io_error(&error, &path))?;

    if bytes.len() > limit as usize {
        return Err(HostError::TooBig(path.display().to_string()));
    }

    Ok(bytes)
}

/// Complete lines of `path` from `offset`, about `max_bytes` of them, only
/// those holding one of `markers`. A zstd file is decoded; offsets then
/// count decoded bytes.
pub(super) fn read_lines(
    path: &str,
    offset: u64,
    max_bytes: u32,
    markers: &[Vec<u8>],
) -> Result<Batch, HostError> {
    let path = PathBuf::from(path);

    let bytes = fs::read(&path).map_err(|error| io_error(&error, &path))?;
    let bytes = decoded(bytes).map_err(|error| io_error(&error, &path))?;
    let start = usize::try_from(offset)
        .unwrap_or(usize::MAX)
        .min(bytes.len());
    let keeps_all =
        markers.is_empty() || markers.iter().any(|marker| marker.is_empty());
    let finders: Vec<Finder<'_>> = markers.iter().map(Finder::new).collect();

    let mut position = start;
    let mut lines = Vec::new();
    let mut skipped = 0;
    while position < bytes.len() {
        let rest = &bytes[position..];
        let length = rest
            .iter()
            .position(|byte| *byte == b'\n')
            .map_or(rest.len(), |newline| newline + 1);
        let read_so_far = position - start;
        if read_so_far > 0 && read_so_far + length > max_bytes as usize {
            break;
        }

        let line = &rest[..length];
        if keeps_all || finders.iter().any(|finder| finder.find(line).is_some())
        {
            lines.extend_from_slice(line);
        } else {
            skipped += 1;
        }
        position += length;
    }

    Ok(Batch {
        lines,
        next_offset: position as u64,
        skipped,
        at_end: position >= bytes.len(),
    })
}

/// An I/O error of `path` in the words of a host error.
pub(super) fn io_error(error: &io::Error, path: &Path) -> HostError {
    match error.kind() {
        io::ErrorKind::NotFound => {
            HostError::NotFound(path.display().to_string())
        },
        _ => HostError::Failed(format!("{}: {error}", path.display())),
    }
}

/// The folder of the plain names of `glob` before its first pattern, or
/// the file `glob` names when it has no pattern.
fn walk_start(glob: &str) -> PathBuf {
    let mut start = PathBuf::from("/");
    let is_pattern =
        |part: &str| part.contains(['*', '?', '[', ']', '{', '}', '\\']);

    for part in glob.split('/').filter(|part| !part.is_empty()) {
        if is_pattern(part) {
            break;
        }
        start.push(part);
    }

    start
}

/// Every file under `folder`, folders walked into.
fn collect_files(folder: &Path, paths: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, paths);
        } else {
            paths.push(path);
        }
    }
}

fn file_info(path: &Path) -> Option<FileInfo> {
    let metadata = fs::metadata(path).ok()?;
    let changed_ms = metadata
        .modified()
        .ok()
        .and_then(|changed| changed.duration_since(UNIX_EPOCH).ok())
        .and_then(|since_epoch| i64::try_from(since_epoch.as_millis()).ok())
        .unwrap_or_default();

    Some(FileInfo {
        path: path.display().to_string(),
        size: metadata.len(),
        changed_ms,
    })
}

/// `bytes` decoded when they start with the zstd magic bytes.
fn decoded(bytes: Vec<u8>) -> io::Result<Vec<u8>> {
    if !bytes.starts_with(&ZSTD_MAGIC) {
        return Ok(bytes);
    }

    let mut decoder = ruzstd::decoding::StreamingDecoder::new(bytes.as_slice())
        .map_err(io::Error::other)?;
    let mut plain = Vec::new();
    decoder.read_to_end(&mut plain)?;

    Ok(plain)
}
