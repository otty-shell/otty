//! Whether a `read` mask of a part may also cover one of its key places
//! (issue 10 of spec 2026-11-25-agents-review): a SQLite key database
//! under a `read` mask is read whole, with its `-wal`, `-shm` and
//! `-journal` files, so the key in it is open to the part. Two globs are
//! told apart only when that is sure; in every other case they may
//! cover each other, so the dialogs rather say too much than too little.

use globset::GlobBuilder;

use crate::path_glob::split_start;

/// The files SQLite keeps next to a database, by the ends it adds to its
/// name; the empty end is the database itself.
const DATABASE_FILE_ENDS: [&str; 4] = ["", "-wal", "-shm", "-journal"];
/// `**`: any number of folders, also none.
const ANY_FOLDERS: &str = "**";

/// Whether the `read` mask `mask` may match the SQLite database
/// `database` or one of the files SQLite keeps next to it, both path
/// globs as the manifest writes them, such as `~/.opencode/*.db`.
pub(crate) fn may_cover_database(mask: &str, database: &str) -> bool {
    let (Ok((mask_start, mask_rest)), Ok((start, rest))) =
        (split_start(mask), split_start(database))
    else {
        return true;
    };
    if mask_start != start {
        return true;
    }

    let mask_parts = segments(mask_rest);
    let database_parts = segments(rest);
    let Some((name, folders)) = database_parts.split_last() else {
        return may_meet(&mask_parts, &database_parts);
    };

    DATABASE_FILE_ENDS.iter().any(|end| {
        let file = format!("{name}{end}");
        let mut parts = folders.to_vec();
        parts.push(&file);

        may_meet(&mask_parts, &parts)
    })
}

/// Whether the `read` mask `mask`, a path glob as the manifest writes it,
/// may match the file `file`, a glob inside some folder OTTY gives a
/// part, wherever that folder is.
pub(crate) fn may_cover_in_any_folder(mask: &str, file: &str) -> bool {
    let Ok((_, mask_rest)) = split_start(mask) else {
        return true;
    };

    let mask_parts = segments(mask_rest);
    let file_parts: Vec<&str> =
        std::iter::once(ANY_FOLDERS).chain(segments(file)).collect();

    may_meet(&mask_parts, &file_parts)
}

/// The parts of the glob `rest` between its `/`s, empty ones left out.
fn segments(rest: &str) -> Vec<&str> {
    rest.split('/').filter(|part| !part.is_empty()).collect()
}

/// Whether one path may match both globs of the parts `one` and `other`,
/// written from the same start.
fn may_meet(one: &[&str], other: &[&str]) -> bool {
    // A choice such as `{a,b/c}` may hold a `/`, so its parts can not be
    // told apart.
    let has_choice =
        |parts: &[&str]| parts.iter().any(|part| part.contains('{'));
    if has_choice(one) || has_choice(other) {
        return true;
    }

    parts_may_meet(one, other)
}

/// Whether one path may match both lists of parts, part by part, where
/// `**` stands for any number of parts.
fn parts_may_meet(one: &[&str], other: &[&str]) -> bool {
    match (one.split_first(), other.split_first()) {
        (None, None) => true,
        (Some((first, rest)), _) if is_any_folders(first) => {
            parts_may_meet(rest, other)
                || (!other.is_empty() && parts_may_meet(one, &other[1..]))
        },
        (_, Some((first, rest))) if is_any_folders(first) => {
            parts_may_meet(one, rest)
                || (!one.is_empty() && parts_may_meet(&one[1..], other))
        },
        (Some((first, rest)), Some((other_first, other_rest))) => {
            part_may_meet(first, other_first)
                && parts_may_meet(rest, other_rest)
        },
        _ => false,
    }
}

/// Whether `part` crosses folders: `**`, or a part that holds it.
fn is_any_folders(part: &str) -> bool {
    part.contains(ANY_FOLDERS)
}

/// Whether one name may match both parts `one` and `other`, such as
/// `*.db` and `opencode.db`.
fn part_may_meet(one: &str, other: &str) -> bool {
    match (is_plain(one), is_plain(other)) {
        (true, true) => one == other,
        (false, true) => pattern_matches(one, other),
        (true, false) => pattern_matches(other, one),
        _ => patterns_may_meet(one, other),
    }
}

/// Whether `part` is a plain name, with no glob character.
fn is_plain(part: &str) -> bool {
    !part.contains(['*', '?', '[', ']', '{', '}', '\\'])
}

/// Whether the pattern `pattern` matches the plain name `name`; a pattern
/// that does not compile may.
fn pattern_matches(pattern: &str, name: &str) -> bool {
    match GlobBuilder::new(pattern).literal_separator(true).build() {
        Ok(glob) => glob.compile_matcher().is_match(name),
        Err(_) => true,
    }
}

/// Whether one name may match both patterns of `*` and `?`: they are
/// told apart only by the plain text before their first `*` or `?` and
/// after their last one. Patterns with a range or an escape may.
fn patterns_may_meet(one: &str, other: &str) -> bool {
    let has_more = |part: &str| part.contains(['[', ']', '\\']);
    if has_more(one) || has_more(other) {
        return true;
    }

    let wild = ['*', '?'];
    let one_head = one.split(wild).next().unwrap_or_default();
    let other_head = other.split(wild).next().unwrap_or_default();
    let one_tail = one.rsplit(wild).next().unwrap_or_default();
    let other_tail = other.rsplit(wild).next().unwrap_or_default();

    let heads_meet =
        one_head.starts_with(other_head) || other_head.starts_with(one_head);
    let tails_meet =
        one_tail.ends_with(other_tail) || other_tail.ends_with(one_tail);

    heads_meet && tails_meet
}

#[cfg(test)]
mod tests {
    use super::*;

    fn covers(mask: &str, database: &str) -> bool {
        may_cover_database(mask, database)
    }

    /// The owner's example: OpenCode's database under its data folder.
    #[test]
    fn a_mask_of_the_folder_covers_the_database_in_it() {
        assert!(covers(
            "~/.local/share/opencode/**",
            "~/.local/share/opencode/*.db"
        ));
        assert!(covers("~/**", "~/.local/share/opencode/*.db"));
        assert!(covers(
            "~/.local/share/opencode/*",
            "~/.local/share/opencode/*.db"
        ));
        assert!(covers(
            "~/.local/*/opencode/o*.db",
            "~/.local/share/opencode/*.db"
        ));
        assert!(covers(
            "~/.local/share/opencode/opencode.db",
            "~/.local/share/opencode/*.db"
        ));
    }

    /// Reading the write-ahead log or the journal opens the key as well.
    #[test]
    fn a_mask_of_a_file_sqlite_keeps_next_to_it_covers_the_database() {
        assert!(covers("~/.opencode/*.db-wal", "~/.opencode/*.db"));
        assert!(covers(
            "~/.opencode/opencode.db-shm",
            "~/.opencode/opencode.db"
        ));
        assert!(covers("~/.opencode/*-journal", "~/.opencode/*.db"));
    }

    #[test]
    fn a_mask_beside_the_database_does_not_cover_it() {
        assert!(!covers(
            "~/.local/share/opencode/storage/**",
            "~/.local/share/opencode/*.db"
        ));
        assert!(!covers(
            "~/.local/share/opencode/*.json",
            "~/.local/share/opencode/*.db"
        ));
        assert!(!covers("~/.opencode/log/*.db", "~/.opencode/*.db"));
        assert!(!covers("~/.other/**", "~/.opencode/*.db"));
        assert!(!covers("~/.opencode/a?c.db", "~/.opencode/opencode.db"));
        assert!(!covers("~/.opencode/*.db", "~/.opencode/**/x/*.db"));
    }

    /// A variable may name any folder, also one under the home folder,
    /// so a mask and a database that start differently may meet.
    #[test]
    fn globs_from_other_starts_may_cover_each_other() {
        assert!(covers(
            "~/.local/share/opencode/**",
            "{XDG_DATA_HOME}/opencode/*.db"
        ));
        assert!(covers("{XDG_DATA_HOME}/opencode/**", "{OPENCODE_DB}"));
        assert!(!covers(
            "{XDG_DATA_HOME}/opencode/storage/**",
            "{XDG_DATA_HOME}/opencode/*.db"
        ));
    }

    /// What can not be told apart for sure, such as a choice or a range,
    /// may cover.
    #[test]
    fn choices_and_ranges_may_cover() {
        assert!(covers("~/.opencode/{storage,log}/**", "~/.opencode/*.db"));
        assert!(covers("~/.opencode/[a-z]*", "~/.opencode/*.db"));
    }

    /// A key file in a profile folder may lie anywhere, so a mask that
    /// can end in its path covers it.
    #[test]
    fn a_mask_may_cover_a_file_in_a_folder_anywhere() {
        let may = |mask: &str, file: &str| may_cover_in_any_folder(mask, file);

        assert!(may("~/.codex*/**", "auth.json"));
        assert!(may("~/x/*/auth.json", "auth.json"));
        assert!(may("~/**/*.json", "auth.json"));
        assert!(may("~/x/**", "sessions/*.json"));
        assert!(!may("~/.codex*/sessions/*.jsonl", "auth.json"));
        assert!(!may("~/x/*.json", "sessions/auth.json"));
    }
}
