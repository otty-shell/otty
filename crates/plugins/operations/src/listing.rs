//! `files.list`: the files whose paths match a glob.
//!
//! The walk goes folder by folder along the glob, so `~/.agent-*/x/*.jsonl`
//! reads only the folders that can match rather than the whole home
//! folder. It never follows a symlink to a folder, so a loop of links
//! never walks for ever; a symlink to a file is listed with the size and
//! the change time of that file.

use std::fs::{self, FileType};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use globset::{GlobBuilder, GlobMatcher};

use crate::OperationError;

/// The most files `files.list` gives (spec "Host operations").
pub const MOST_FILES: usize = 100_000;

/// A file [`list`] found, as the WIT `file-info` of `otty:host/files`
/// gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileInfo {
    path: String,
    size: u64,
    changed_ms: i64,
}

impl FileInfo {
    /// The full path of the file.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// Its size in bytes.
    pub fn size(&self) -> u64 {
        self.size
    }

    /// When it last changed, in milliseconds since the Unix epoch; 0 when
    /// the system does not tell.
    pub fn changed_ms(&self) -> i64 {
        self.changed_ms
    }

    /// The path, the size and the change time, moved out, so a host puts
    /// them into the file info of its bindings without a copy.
    pub fn into_parts(self) -> (String, u64, i64) {
        (self.path, self.size, self.changed_ms)
    }
}

/// One folder level of a glob, between two `/`.
enum Level {
    /// A plain name, such as `sessions`.
    Name(String),
    /// A pattern of one level, such as `*.jsonl`.
    Pattern(GlobMatcher),
    /// `**`, or a pattern that spans levels, such as `{a/b,c}`: every
    /// file below.
    Everything,
}

/// One listing: the root prefix stripped before matching, the relative glob
/// matcher, and what was found.
struct Listing {
    root: PathBuf,
    glob: GlobMatcher,
    found: Vec<FileInfo>,
}

impl Listing {
    fn is_full(&self) -> bool {
        self.found.len() >= MOST_FILES
    }

    /// Walks `folder` along `levels`.
    fn walk(&mut self, folder: &Path, levels: &[Level]) {
        let Some((level, rest)) = levels.split_first() else {
            return;
        };

        match level {
            Level::Everything => self.walk_everything(folder),
            Level::Name(name) => {
                let path = folder.join(name);
                if let Ok(metadata) = fs::symlink_metadata(&path) {
                    self.visit(&path, metadata.file_type(), rest);
                }
            },
            Level::Pattern(pattern) => {
                for (path, file_type) in entries(folder) {
                    if self.is_full() {
                        return;
                    }
                    let name = path.file_name().map(Path::new);
                    if name.is_some_and(|name| pattern.is_match(name)) {
                        self.visit(&path, file_type, rest);
                    }
                }
            },
        }
    }

    /// Goes into `path` when levels are left, or takes it as a file.
    fn visit(&mut self, path: &Path, file_type: FileType, rest: &[Level]) {
        if rest.is_empty() {
            self.add(path);
        } else if file_type.is_dir() {
            self.walk(path, rest);
        }
    }

    /// Every file below `folder`, folders walked into.
    fn walk_everything(&mut self, folder: &Path) {
        for (path, file_type) in entries(folder) {
            if self.is_full() {
                return;
            }
            if file_type.is_dir() {
                self.walk_everything(&path);
            } else {
                self.add(&path);
            }
        }
    }

    /// Adds the file `path` when it matches the glob.
    fn add(&mut self, path: &Path) {
        if self.is_full() {
            return;
        }
        let Ok(relative) = path.strip_prefix(&self.root) else {
            return;
        };
        if !matches_relative(&self.glob, relative) {
            return;
        }

        if let Some(info) = file_info(path) {
            self.found.push(info);
        }
    }
}

/// The files whose paths match `glob`, such as
/// `/home/user/.agent/sessions/*.jsonl`; at most [`MOST_FILES`]. A glob
/// that is not absolute or holds `..` is refused.
///
/// ```
/// let refused = otty_plugin_operations::list("home/user/*.jsonl");
///
/// assert!(refused.is_err());
/// ```
pub fn list(glob: &str) -> Result<Vec<FileInfo>, OperationError> {
    let not_plain = || {
        OperationError::Failed(format!(
            "`{glob}` is not an absolute glob with no `..`"
        ))
    };
    let windows_paths = cfg!(windows);
    let Some((root, relative)) = parse_absolute_glob(glob, windows_paths)
    else {
        return Err(not_plain());
    };
    let Some(parts) = split_relative_parts(relative, windows_paths) else {
        return Err(not_plain());
    };

    let matcher = path_glob(&parts.join("/"), windows_paths)?;
    let (start, levels) = split_levels(&root, &parts, windows_paths)?;

    let mut listing = Listing {
        root,
        glob: matcher,
        found: Vec::new(),
    };
    if levels.is_empty() {
        listing.add(&start);
    } else {
        listing.walk(&start, &levels);
    }

    Ok(listing.found)
}

/// Split an absolute glob into its OS root prefix and the remaining path.
fn parse_absolute_glob(
    glob: &str,
    windows_paths: bool,
) -> Option<(PathBuf, &str)> {
    if !windows_paths {
        return glob
            .strip_prefix('/')
            .map(|rest| (PathBuf::from("/"), rest));
    }

    if let Some(after_verbatim) = glob.strip_prefix(r"\\?\") {
        let (drive, rest) = parse_drive_prefix(after_verbatim)?;
        return Some((PathBuf::from(format!(r"\\?\{drive}:\")), rest));
    }

    if let Some((drive, rest)) = parse_drive_prefix(glob) {
        return Some((PathBuf::from(format!(r"{drive}:\")), rest));
    }

    if let Some(after_unc) = glob.strip_prefix(r"\\") {
        let (server, after_server) = split_windows_component(after_unc)?;
        if server.is_empty() || server == "." || server == "?" {
            return None;
        }
        let (share, rest) = split_windows_component(after_server)?;
        if share.is_empty() {
            return None;
        }
        return Some((PathBuf::from(format!(r"\\{server}\{share}\")), rest));
    }

    None
}

/// Parse a Windows drive prefix (`C:\` or `C:/`) into its drive letter and
/// remaining slice.
fn parse_drive_prefix(path: &str) -> Option<(char, &str)> {
    let mut chars = path.chars();
    let drive = chars.next()?;
    if !drive.is_ascii_alphabetic() {
        return None;
    }
    if chars.next()? != ':' {
        return None;
    }
    let sep = chars.next()?;
    if sep != '\\' && sep != '/' {
        return None;
    }

    Some((drive, chars.as_str()))
}

/// Split the next Windows path component up to `\` or `/`.
fn split_windows_component(path: &str) -> Option<(&str, &str)> {
    let index = path.find(['\\', '/'])?;

    Some((&path[..index], &path[index + 1..]))
}

/// Split the relative part of a glob into non-empty path segments, refusing
/// any `..` segment.
fn split_relative_parts(
    relative: &str,
    windows_paths: bool,
) -> Option<Vec<&str>> {
    let mut parts = Vec::new();

    for part in relative.split(|ch| ch == '/' || (windows_paths && ch == '\\'))
    {
        if part == ".." {
            return None;
        }
        if !part.is_empty() {
            parts.push(part);
        }
    }

    Some(parts)
}

/// Whether `relative` (already stripped of the root prefix) matches `glob`.
fn matches_relative(glob: &GlobMatcher, relative: &Path) -> bool {
    if cfg!(windows) {
        let normalized = relative.to_string_lossy().replace('\\', "/");
        return glob.is_match(normalized.as_str());
    }

    glob.is_match(relative)
}

/// The folder a glob's walk starts in, its plain names up to the first
/// pattern, and the levels after it. A glob of plain names only starts in
/// the file it names, with no levels.
fn split_levels(
    root: &Path,
    parts: &[&str],
    windows_paths: bool,
) -> Result<(PathBuf, Vec<Level>), OperationError> {
    let mut start = root.to_path_buf();
    let mut levels = Vec::new();
    let mut iter = parts.iter().copied();

    for part in iter.by_ref() {
        if is_pattern(part, windows_paths) {
            levels.push(level_of(part, windows_paths)?);
            break;
        }
        start.push(part);
    }
    for part in iter {
        if matches!(levels.last(), Some(Level::Everything)) {
            break;
        }
        levels.push(level_of(part, windows_paths)?);
    }

    Ok((start, levels))
}

/// The level of one part of a glob between two path separators.
fn level_of(part: &str, windows_paths: bool) -> Result<Level, OperationError> {
    if part == "**" || part.contains("**") || !has_balanced_braces(part) {
        return Ok(Level::Everything);
    }
    if !is_pattern(part, windows_paths) {
        return Ok(Level::Name(part.to_string()));
    }

    Ok(Level::Pattern(path_glob(part, windows_paths)?))
}

fn is_pattern(part: &str, windows_paths: bool) -> bool {
    if windows_paths {
        part.contains(['*', '?', '[', '{'])
    } else {
        part.contains(['*', '?', '[', '{', '\\'])
    }
}

/// Whether every `{` of `part` closes in it; a choice such as `{a/b,c}`
/// spans levels and does not.
fn has_balanced_braces(part: &str) -> bool {
    part.matches('{').count() == part.matches('}').count()
}

/// A glob over paths: `*` and `?` stay inside one folder.
fn path_glob(
    pattern: &str,
    windows_paths: bool,
) -> Result<GlobMatcher, OperationError> {
    GlobBuilder::new(pattern)
        .literal_separator(true)
        .backslash_escape(!windows_paths)
        .build()
        .map(|glob| glob.compile_matcher())
        .map_err(|error| {
            OperationError::Failed(format!("`{pattern}`: {error}"))
        })
}

/// The entries of `folder` with their types, symlinks not followed.
fn entries(folder: &Path) -> Vec<(PathBuf, FileType)> {
    let Ok(read) = fs::read_dir(folder) else {
        return Vec::new();
    };

    read.flatten()
        .filter_map(|entry| Some((entry.path(), entry.file_type().ok()?)))
        .collect()
}

/// The size and change time of the file `path`, a symlink followed; none
/// for a folder, a missing file or anything that is no plain file.
fn file_info(path: &Path) -> Option<FileInfo> {
    let metadata = fs::metadata(path).ok()?;
    if !metadata.is_file() {
        return None;
    }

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

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use std::os::unix::fs::symlink;

    use super::*;
    use crate::testing::{TempDir, debug_err, write_file};

    struct Home {
        dir: TempDir,
    }

    impl Home {
        fn path(&self, relative: &str) -> PathBuf {
            self.dir.path().join(relative)
        }

        fn new() -> Self {
            Self {
                dir: TempDir::new(),
            }
        }

        fn write(&self, relative: &str, bytes: &[u8]) {
            write_file(&self.path(relative), bytes);
        }

        /// The files listed with `glob`, written from the home folder, as
        /// paths from the home folder, sorted.
        fn list(&self, glob: &str) -> Result<Vec<String>, String> {
            let glob = format!("{}/{glob}", self.dir.path().display());

            let found = debug_err(list(&glob))?;

            let mut paths: Vec<String> = found
                .iter()
                .map(|info| {
                    Path::new(&info.path)
                        .strip_prefix(self.dir.path())
                        .expect("listed path is inside home")
                        .to_string_lossy()
                        .replace('\\', "/")
                })
                .collect();
            paths.sort();

            Ok(paths)
        }
    }

    fn names(paths: &[&str]) -> Result<Vec<String>, String> {
        Ok(paths.iter().map(|path| path.to_string()).collect())
    }

    #[test]
    fn the_files_matching_the_glob_are_listed_with_size_and_time() {
        let home = Home::new();
        home.write(".alpha/sessions/a.jsonl", b"12345");
        home.write(".alpha/sessions/b.jsonl", b"1");
        home.write(".alpha/sessions/notes.txt", b"1");
        home.write(".alpha/sessions/old/c.jsonl", b"1");
        let glob = home.path(".alpha/sessions/a.jsonl").display().to_string();

        let found = list(&glob).expect("listed");

        assert_eq!(
            home.list(".alpha/sessions/*.jsonl"),
            names(&[".alpha/sessions/a.jsonl", ".alpha/sessions/b.jsonl"])
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].size, 5);
        assert!(found[0].changed_ms > 0);
    }

    #[test]
    fn two_stars_and_choices_cross_folders() {
        let home = Home::new();
        home.write(".alpha/sessions/a.jsonl", b"1");
        home.write(".alpha/sessions/2026/11/b.jsonl", b"1");
        home.write(".alpha/archive/c.jsonl", b"1");
        home.write(".alpha/other/d.jsonl", b"1");

        assert_eq!(
            home.list(".alpha/sessions/**/*.jsonl"),
            names(&[
                ".alpha/sessions/2026/11/b.jsonl",
                ".alpha/sessions/a.jsonl"
            ])
        );
        assert_eq!(
            home.list(".alpha/{sessions,archive}/*.jsonl"),
            names(&[".alpha/archive/c.jsonl", ".alpha/sessions/a.jsonl"])
        );
        assert_eq!(
            home.list(".alpha/{sessions/2026/11,archive}/*.jsonl"),
            names(&[
                ".alpha/archive/c.jsonl",
                ".alpha/sessions/2026/11/b.jsonl"
            ])
        );
        assert_eq!(
            home.list(".alph*/other/*"),
            names(&[".alpha/other/d.jsonl"])
        );
    }

    /// Issue 02 of spec 2026-11-27-plugins-on-trust: a listing gives every
    /// file that matches its glob, wherever it is.
    #[test]
    fn every_file_that_matches_is_listed() {
        let home = Home::new();
        home.write(".alpha/a.jsonl", b"1");
        home.write(".beta/b.jsonl", b"1");
        home.write(".alpha/auth.json", b"{}");
        home.write(".alpha/data.db", b"");

        assert_eq!(
            home.list("**"),
            names(&[
                ".alpha/a.jsonl",
                ".alpha/auth.json",
                ".alpha/data.db",
                ".beta/b.jsonl"
            ])
        );
    }

    #[test]
    fn a_glob_with_dot_dot_or_not_absolute_is_refused() {
        let home = Home::new();
        let up = format!("{}/.alpha/../.ssh/*", home.dir.path().display());

        let refused =
            |glob: &str| debug_err(list(glob)).map(|found| found.len());

        assert!(refused(&up).is_err());
        assert!(refused(".alpha/*").is_err());
    }

    /// A symlink to a file is listed; one to a folder is not walked into,
    /// so a loop of links ends. Unix only: making a symlink on Windows
    /// needs a privilege the test cannot count on.
    #[cfg(unix)]
    #[test]
    fn a_symlink_to_a_folder_is_not_walked_into() {
        let home = Home::new();
        home.write(".alpha/data/a.jsonl", b"1");
        symlink(home.path(".alpha/data/a.jsonl"), home.path(".alpha/latest"))
            .expect("symlink");
        symlink(home.path(".alpha"), home.path(".alpha/data/loop"))
            .expect("symlink");

        assert_eq!(
            home.list(".alpha/**"),
            names(&[".alpha/data/a.jsonl", ".alpha/latest"])
        );
    }

    #[test]
    fn a_missing_folder_lists_nothing() {
        let home = Home::new();

        assert_eq!(home.list(".alpha/sessions/*.jsonl"), names(&[]));
    }

    #[test]
    fn windows_absolute_globs_split_drive_verbatim_and_unc_roots() {
        assert_eq!(
            parse_absolute_glob(r"C:\Users\ann/.alpha/*.jsonl", true),
            Some((PathBuf::from(r"C:\"), r"Users\ann/.alpha/*.jsonl"))
        );
        assert_eq!(
            parse_absolute_glob("C:/Users/ann/*.jsonl", true),
            Some((PathBuf::from(r"C:\"), "Users/ann/*.jsonl"))
        );
        assert_eq!(
            parse_absolute_glob(r"\\?\C:\Users\ann\sessions/*.jsonl", true),
            Some((PathBuf::from(r"\\?\C:\"), r"Users\ann\sessions/*.jsonl"))
        );
        assert_eq!(
            parse_absolute_glob(r"\\server\share\logs/*.jsonl", true),
            Some((PathBuf::from(r"\\server\share\"), "logs/*.jsonl"))
        );
        assert_eq!(parse_absolute_glob(r"C:relative\*.jsonl", true), None);
        assert_eq!(parse_absolute_glob(".alpha/*.jsonl", true), None);
        assert_eq!(parse_absolute_glob("/unix/path/*.jsonl", true), None);
    }

    #[test]
    fn windows_relative_segments_reject_dot_dot_and_split_both_slashes() {
        assert_eq!(
            split_relative_parts(r"Users\ann/.alpha/*.jsonl", true),
            Some(vec!["Users", "ann", ".alpha", "*.jsonl"])
        );
        assert_eq!(split_relative_parts(r"Users\ann\..\.ssh\*", true), None);
        assert_eq!(split_relative_parts("Users/ann/../.ssh/*", true), None);
    }
}
