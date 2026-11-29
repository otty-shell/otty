//! What was read from the files of each config folder, kept between
//! refreshes so that a file that did not change is not read again.
//!
//! What a file told is kept with the stamp the file had then: its size and
//! change time, as the host listed the file. A file with the same stamp is
//! taken as not changed. It lives in memory only, for as long as the app
//! keeps its agent.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

use crate::file_stamp::FileStamp;

/// The files read in one config folder, by their path.
pub(crate) type ReadFiles<T> = HashMap<PathBuf, ReadFile<T>>;

/// What was read from one file, and the stamp the file had then.
#[derive(Debug, Clone)]
pub(crate) struct ReadFile<T> {
    stamp: FileStamp,
    content: T,
}

impl<T> ReadFile<T> {
    /// The stamp the file had when it was read.
    pub(crate) fn stamp(&self) -> FileStamp {
        self.stamp
    }

    /// What was read from the file.
    pub(crate) fn content(&self) -> &T {
        &self.content
    }
}

/// Which listed files a refresh reads, and what it keeps of the files the
/// listing does not name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeepRule {
    /// Every listed file is read; a file the listing no longer names is
    /// forgotten, as by the list of the sessions.
    Listed,
    /// Every listed file is read; what was read of the files the listing
    /// does not name stays kept, as for a statistics panel that reads some
    /// of the files.
    ListedAndUnlisted,
    /// A listed file that last changed before this time is not read and
    /// not given; what was read of it with the same stamp stays kept. A
    /// file the listing no longer names is forgotten. As by the count of
    /// the tokens of the last days.
    ChangedSince(SystemTime),
}

impl KeepRule {
    /// Whether a file of `stamp` is read now.
    fn reads(&self, stamp: FileStamp) -> bool {
        match self {
            Self::ChangedSince(since) => stamp
                .changed_at()
                .is_none_or(|changed_at| changed_at >= *since),
            _ => true,
        }
    }

    /// Whether what was read of the files the listing does not name stays
    /// kept.
    fn keeps_unlisted(&self) -> bool {
        matches!(self, Self::ListedAndUnlisted)
    }
}

/// The files read in each config folder on its last refresh, with what
/// each told, `T`.
///
/// An agent keeps one, shared with the sources it gives, behind a lock, so
/// it outlives each source.
#[derive(Debug)]
pub(crate) struct FileMemory<T> {
    folders: Mutex<HashMap<PathBuf, ReadFiles<T>>>,
}

impl<T> FileMemory<T> {
    /// What `made` makes of the files of `config_dir` that `listed` names,
    /// each with its stamp, as `rule` picks them. A file is read with
    /// `read_file` only when it is new or its stamp changed since the last
    /// refresh; what was read is kept as `rule` says. When `read_file`
    /// fails, so does the refresh: everything read before stays kept, and
    /// the file that failed is read again next time.
    pub(crate) fn refresh<R, E>(
        &self,
        config_dir: &Path,
        listed: Vec<(PathBuf, FileStamp)>,
        rule: KeepRule,
        mut read_file: impl FnMut(&Path) -> Result<T, E>,
        made: impl FnOnce(&ReadFiles<T>) -> R,
    ) -> Result<R, E> {
        let mut previous = self.take(config_dir);

        let mut read = ReadFiles::new();
        let mut not_read = ReadFiles::new();
        for (path, stamp) in listed {
            if !rule.reads(stamp) {
                if let Some(file) = previous.remove(&path)
                    && file.stamp == stamp
                {
                    not_read.insert(path, file);
                }
                continue;
            }

            match try_read_if_changed(
                &mut previous,
                &path,
                stamp,
                &mut read_file,
            ) {
                Ok(file) => {
                    read.insert(path, file);
                },
                Err(error) => {
                    read.extend(previous);
                    read.extend(not_read);
                    self.keep(config_dir, read);
                    return Err(error);
                },
            }
        }

        let made = made(&read);

        read.extend(not_read);
        if rule.keeps_unlisted() {
            read.extend(previous);
        }
        self.keep(config_dir, read);
        Ok(made)
    }

    /// Takes out what was read in `config_dir` on its last refresh. Empty
    /// when nothing was.
    fn take(&self, config_dir: &Path) -> ReadFiles<T> {
        let mut folders =
            self.folders.lock().unwrap_or_else(PoisonError::into_inner);

        folders.remove(config_dir).unwrap_or_default()
    }

    /// What `look` makes of what was read in `config_dir` on its last
    /// refresh, left in place.
    pub(crate) fn with<R>(
        &self,
        config_dir: &Path,
        look: impl FnOnce(&ReadFiles<T>) -> R,
    ) -> R {
        let folders =
            self.folders.lock().unwrap_or_else(PoisonError::into_inner);
        let empty = ReadFiles::new();

        look(folders.get(config_dir).unwrap_or(&empty))
    }

    /// Keeps what was read in `config_dir` for its next refresh, in place
    /// of what was kept before.
    fn keep(&self, config_dir: &Path, files: ReadFiles<T>) {
        let mut folders =
            self.folders.lock().unwrap_or_else(PoisonError::into_inner);

        folders.insert(config_dir.to_path_buf(), files);
    }

    /// Forgets what was read in every config folder, so the next refresh
    /// reads every file again, such as when what a file tells depends on
    /// prices that changed.
    pub(crate) fn forget(&self) {
        let mut folders =
            self.folders.lock().unwrap_or_else(PoisonError::into_inner);

        folders.clear();
    }
}

impl<T> Default for FileMemory<T> {
    fn default() -> Self {
        Self {
            folders: Mutex::new(HashMap::new()),
        }
    }
}

/// The file at `path`, which has the stamp `stamp` now: taken out of
/// `previous` when it had the same stamp there, else read now with
/// `read`, which may fail.
fn try_read_if_changed<T, E>(
    previous: &mut ReadFiles<T>,
    path: &Path,
    stamp: FileStamp,
    read: impl FnOnce(&Path) -> Result<T, E>,
) -> Result<ReadFile<T>, E> {
    match previous.remove(path) {
        Some(file) if file.stamp == stamp => Ok(file),
        _ => Ok(ReadFile {
            stamp,
            content: read(path)?,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{TempDir, write_file};

    /// The stamp of the file at `path` now.
    fn stamp_of(path: &Path) -> FileStamp {
        let metadata = std::fs::metadata(path).expect("read the file stamp");

        FileStamp::new(metadata.len(), metadata.modified().ok())
    }

    #[test]
    fn a_file_with_the_same_stamp_is_taken_from_what_was_kept() {
        let temp = TempDir::new();
        let path = temp.path().join("a.jsonl");
        write_file(&path, "first");
        let stamp = stamp_of(&path);
        let mut previous = ReadFiles::new();
        previous.insert(
            path.clone(),
            ReadFile {
                stamp,
                content: "kept",
            },
        );

        let same = try_read_if_changed(&mut previous, &path, stamp, |_| {
            Ok::<_, ()>("read")
        });
        write_file(&path, "longer now");
        let changed =
            try_read_if_changed(&mut previous, &path, stamp_of(&path), |_| {
                Ok::<_, ()>("read")
            });

        assert_eq!(same.map(|file| *file.content()), Ok("kept"));
        assert_eq!(changed.map(|file| *file.content()), Ok("read"));
    }

    #[test]
    fn what_was_kept_is_taken_out_once_per_folder() {
        let temp = TempDir::new();
        let config_dir = temp.path();
        let path = config_dir.join("a.jsonl");
        write_file(&path, "first");
        let memory = FileMemory::default();
        let mut files = ReadFiles::new();
        files.insert(
            path.clone(),
            ReadFile {
                stamp: stamp_of(&path),
                content: "kept",
            },
        );
        memory.keep(config_dir, files);

        let other_folder = memory.take(&path);
        let taken = memory.take(config_dir);
        let again = memory.take(config_dir);

        assert!(other_folder.is_empty());
        assert_eq!(taken.len(), 1);
        assert!(again.is_empty());
    }

    #[test]
    fn forgetting_drops_what_was_kept_in_every_folder() {
        let temp = TempDir::new();
        let path = temp.path().join("a.jsonl");
        write_file(&path, "first");
        let memory = FileMemory::default();
        let kept = || {
            let mut files = ReadFiles::new();
            files.insert(
                path.clone(),
                ReadFile {
                    stamp: stamp_of(&path),
                    content: "kept",
                },
            );
            files
        };
        memory.keep(temp.path(), kept());
        memory.keep(&path, kept());

        memory.forget();

        assert!(memory.take(temp.path()).is_empty());
        assert!(memory.take(&path).is_empty());
    }

    /// A made-up stamp of `size` bytes, changed `seconds` after the epoch.
    fn stamp(size: u64, seconds: u64) -> FileStamp {
        FileStamp::new(size, Some(crate::testing::at(seconds)))
    }

    /// Refreshes `memory` with `listed` by `rule`: the names of the files
    /// given and of the files read.
    fn refresh(
        memory: &FileMemory<String>,
        listed: &[(&str, FileStamp)],
        rule: KeepRule,
    ) -> (Vec<String>, Vec<String>) {
        let listed = listed
            .iter()
            .map(|(name, stamp)| (PathBuf::from(name), *stamp))
            .collect();
        let mut opened = Vec::new();

        let given = memory.refresh(
            Path::new("/config"),
            listed,
            rule,
            |path| {
                let name = path.display().to_string();
                opened.push(name.clone());
                Ok::<_, ()>(name)
            },
            |read| {
                let mut names: Vec<String> =
                    read.values().map(|file| file.content().clone()).collect();
                names.sort();
                names
            },
        );

        (given.expect("no read fails"), opened)
    }

    #[test]
    fn a_listed_file_is_read_only_when_its_stamp_changed() {
        let memory = FileMemory::default();
        let _ = refresh(
            &memory,
            &[("a", stamp(1, 10)), ("b", stamp(1, 10))],
            KeepRule::Listed,
        );

        let (given, opened) = refresh(
            &memory,
            &[("a", stamp(1, 10)), ("b", stamp(2, 20))],
            KeepRule::Listed,
        );

        assert_eq!(given, ["a", "b"]);
        assert_eq!(opened, ["b"]);
    }

    #[test]
    fn the_listed_rule_forgets_a_file_no_longer_listed() {
        let memory = FileMemory::default();
        let _ = refresh(
            &memory,
            &[("a", stamp(1, 10)), ("b", stamp(1, 10))],
            KeepRule::Listed,
        );
        let _ = refresh(&memory, &[("a", stamp(1, 10))], KeepRule::Listed);

        let (_, opened) =
            refresh(&memory, &[("b", stamp(1, 10))], KeepRule::Listed);

        assert_eq!(opened, ["b"]);
    }

    #[test]
    fn the_listed_and_unlisted_rule_keeps_a_file_not_listed_now() {
        let memory = FileMemory::default();
        let _ = refresh(
            &memory,
            &[("a", stamp(1, 10)), ("b", stamp(1, 10))],
            KeepRule::Listed,
        );
        let (given, _) = refresh(
            &memory,
            &[("a", stamp(1, 10))],
            KeepRule::ListedAndUnlisted,
        );

        let (_, opened) =
            refresh(&memory, &[("b", stamp(1, 10))], KeepRule::Listed);

        assert_eq!(given, ["a"]);
        assert!(opened.is_empty(), "{opened:?}");
    }

    #[test]
    fn the_changed_since_rule_gives_no_older_file_but_keeps_it() {
        let memory = FileMemory::default();
        let since = KeepRule::ChangedSince(crate::testing::at(15));
        let _ = refresh(&memory, &[("old", stamp(1, 10))], KeepRule::Listed);

        let (given, opened) = refresh(
            &memory,
            &[("old", stamp(1, 10)), ("new", stamp(1, 20))],
            since,
        );
        let (_, again) =
            refresh(&memory, &[("old", stamp(1, 10))], KeepRule::Listed);

        assert_eq!(given, ["new"]);
        assert_eq!(opened, ["new"]);
        assert!(again.is_empty(), "the old file stays kept: {again:?}");
    }
}
