//! The level of a part as Plugins mode shows it (issue 10 of spec
//! 2026-11-25-agents-review, ADR 0001): Full access or Limited, a note at
//! the top of its permissions in the install, update and Can access
//! dialogs, and a tag on its card. `otty-plugin-manifest` decides the
//! level from the permission lines; this only says it.

use otty_app_i18n::{self as i18n, Key};
use otty_plugin_manifest::{AccessLevel, PermissionLine};

/// What Plugins mode says of the level of a part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AccessViewModel {
    /// The tag on the part card: "Full access" or "Limited".
    pub(crate) label: &'static str,
    /// The note at the top of the permissions, such as "Limited: only
    /// what is listed below".
    pub(crate) note: &'static str,
    /// Whether the part has Full access: the note is a warning.
    pub(crate) is_full: bool,
    /// Whether an update turns the part from Limited into Full access:
    /// the note is marked new, as a new permission is.
    pub(crate) is_new: bool,
}

impl AccessViewModel {
    /// The words of `level`.
    fn of_level(level: AccessLevel) -> Self {
        match level {
            AccessLevel::Full => Self {
                label: i18n::t(Key::PluginsAccessFull),
                note: i18n::t(Key::PluginsAccessFullNote),
                is_full: true,
                is_new: false,
            },
            _ => Self {
                label: i18n::t(Key::PluginsAccessLimited),
                note: i18n::t(Key::PluginsAccessLimitedNote),
                is_full: false,
                is_new: false,
            },
        }
    }
}

/// The level of a part with the permission lines `lines`; `None` when it
/// asks for nothing, as then nothing is listed under the note.
pub(crate) fn part_access<'a>(
    lines: impl IntoIterator<Item = &'a PermissionLine>,
) -> Option<AccessViewModel> {
    let lines: Vec<&PermissionLine> = lines.into_iter().collect();
    if lines.is_empty() {
        return None;
    }

    Some(AccessViewModel::of_level(AccessLevel::of_lines(lines)))
}

/// The level of a part an update gives the permission lines `lines`,
/// marked new when the lines `granted` before it left the part Limited.
pub(crate) fn changed_access<'a>(
    lines: impl IntoIterator<Item = &'a PermissionLine>,
    granted: impl IntoIterator<Item = &'a PermissionLine>,
) -> Option<AccessViewModel> {
    let was_limited = AccessLevel::of_lines(granted) == AccessLevel::Limited;

    part_access(lines).map(|access| AccessViewModel {
        is_new: access.is_full && was_limited,
        ..access
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reads() -> PermissionLine {
        PermissionLine::ReadsFiles(String::from("~/.x/**"))
    }

    fn runs() -> PermissionLine {
        PermissionLine::RunsProgram {
            program: String::from("x"),
            args: vec![String::from("--version")],
        }
    }

    /// Issue 10 of spec 2026-11-25-agents-review: a part that runs a
    /// program says it has Full access, as a warning.
    #[test]
    fn a_part_that_runs_a_program_shows_full_access() {
        let access = part_access(&[reads(), runs()]).expect("an access");

        assert_eq!(access.label, i18n::t(Key::PluginsAccessFull));
        assert_eq!(access.note, i18n::t(Key::PluginsAccessFullNote));
        assert!(access.is_full);
        assert!(!access.is_new);
    }

    #[test]
    fn a_part_that_only_reads_shows_limited() {
        let access = part_access(&[reads()]).expect("an access");

        assert_eq!(access.label, i18n::t(Key::PluginsAccessLimited));
        assert_eq!(access.note, i18n::t(Key::PluginsAccessLimitedNote));
        assert!(!access.is_full);
    }

    #[test]
    fn a_part_that_asks_for_nothing_shows_no_level() {
        assert_eq!(part_access(&[]), None);
    }

    /// Issue 10: an update that turns a Limited part into Full access
    /// marks the note new; one that keeps it Full access does not.
    #[test]
    fn an_update_to_full_access_marks_the_note_new() {
        let to_full = changed_access(&[reads(), runs()], &[reads()]);
        let still_full = changed_access(&[runs()], &[reads(), runs()]);
        let to_limited = changed_access(&[reads()], &[runs()]);

        assert_eq!(to_full.map(|access| access.is_new), Some(true));
        assert_eq!(still_full.map(|access| access.is_new), Some(false));
        assert_eq!(to_limited.map(|access| access.is_new), Some(false));
    }
}
