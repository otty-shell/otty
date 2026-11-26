//! Which `read` masks of a part also read one of its key places whole
//! (issue 10 of spec 2026-11-25-agents-review): through them the part
//! reads the key as plain bytes, and the dialogs say so on the key line.
//! It is worked out from the part's lines when they are shown, so it is
//! never part of the lines `plugins.json` keeps: an update that only
//! narrows `read` installs on its own.

use std::collections::BTreeSet;

use crate::glob_overlap::{may_cover_database, may_cover_in_any_folder};
use crate::permissions::lines::PermissionLine;

/// The `read` masks among `part_lines` that may cover the key place of
/// `line`, as written; none for a line that is no such key place.
///
/// A SQLite key database is covered with the `-wal`, `-shm` and
/// `-journal` files SQLite keeps next to it, and a login file in profiles
/// in a folder anywhere. A declared key file in `keys` is refused as
/// plain bytes whatever `read` says, so it has none. When OTTY can not
/// tell for sure that a mask misses the place, the mask is named.
///
/// ```
/// use std::collections::BTreeSet;
///
/// use otty_plugin_manifest::{PermissionLine, read_whole_by};
///
/// let database = PermissionLine::ReadsLoginsInDatabase {
///     databases: String::from("~/.opencode/*.db"),
///     table: String::from("credential"),
///     column: String::from("value"),
///     fields: BTreeSet::new(),
/// };
/// let lines = [
///     PermissionLine::ReadsFiles(String::from("~/.opencode/**")),
///     PermissionLine::ReadsFiles(String::from("~/.other/**")),
///     database.clone(),
/// ];
///
/// assert_eq!(
///     read_whole_by(&database, &lines),
///     BTreeSet::from([String::from("~/.opencode/**")])
/// );
/// ```
pub fn read_whole_by<'a>(
    line: &PermissionLine,
    part_lines: impl IntoIterator<Item = &'a PermissionLine>,
) -> BTreeSet<String> {
    part_lines
        .into_iter()
        .filter_map(|other| match other {
            PermissionLine::ReadsFiles(mask) if may_read_whole(line, mask) => {
                Some(mask.clone())
            },
            _ => None,
        })
        .collect()
}

/// Whether the `read` mask `mask` may cover the key place of `line`.
fn may_read_whole(line: &PermissionLine, mask: &str) -> bool {
    match line {
        PermissionLine::ReadsLoginsInDatabase { databases, .. } => {
            may_cover_database(mask, databases)
        },
        PermissionLine::ReadsLoginsInProfiles { glob, .. } => {
            may_cover_in_any_folder(mask, glob)
        },
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::read_whole_by;
    use crate::manifest::Manifest;
    use crate::permissions::lines::PermissionLine;
    use crate::testing::{
        OPENAI_MANIFEST, OPENCODE_MANIFEST, edited, with_codex_logins,
    };

    fn set(texts: &[&str]) -> BTreeSet<String> {
        texts.iter().map(|text| text.to_string()).collect()
    }

    /// The masks that read whole each key line of `lines` that has some,
    /// in the order of the lines.
    fn masks_of_keys(lines: &[PermissionLine]) -> Vec<BTreeSet<String>> {
        lines
            .iter()
            .filter(|line| {
                matches!(
                    line,
                    PermissionLine::ReadsLoginsInDatabase { .. }
                        | PermissionLine::ReadsLoginsInProfiles { .. }
                        | PermissionLine::ReadsLoginsInFiles { .. }
                )
            })
            .map(|line| read_whole_by(line, lines))
            .collect()
    }

    /// Issue 10 of spec 2026-11-25-agents-review: a key database under a
    /// `read` mask of the same part is also read whole, so each mask that
    /// may cover it is named, also one that starts from a variable, which
    /// may name any folder.
    #[test]
    fn a_key_database_under_a_read_mask_names_the_mask() {
        let manifest = Manifest::parse(OPENCODE_MANIFEST).expect("valid");

        let masks = masks_of_keys(&manifest.agents()[0].permission_lines());

        let both =
            set(&["~/.local/share/opencode/**", "{XDG_DATA_HOME}/opencode/**"]);
        assert_eq!(masks, [both.clone(), both]);
    }

    /// Issue 10: a `read` mask beside the key database is told apart from
    /// it, one that reaches its `-wal` file is not; with no mask that
    /// may cover it, none is named.
    #[test]
    fn a_read_mask_beside_a_key_database_is_not_named() {
        let beside = edited(
            OPENCODE_MANIFEST,
            r#"read = ["~/.local/share/opencode/**", "{XDG_DATA_HOME}/opencode/**"]"#,
            r#"read = ["~/.local/share/opencode/storage/**", "~/.local/share/opencode/*.db-wal"]"#,
        );
        let narrow =
            edited(&beside, r#", "~/.local/share/opencode/*.db-wal"]"#, "]");
        let beside = Manifest::parse(&beside).expect("valid");
        let narrow = Manifest::parse(&narrow).expect("valid");

        let beside = masks_of_keys(&beside.agents()[0].permission_lines());
        let narrow = masks_of_keys(&narrow.agents()[0].permission_lines());

        assert_eq!(
            beside,
            [
                set(&["~/.local/share/opencode/*.db-wal"]),
                set(&[
                    "~/.local/share/opencode/storage/**",
                    "~/.local/share/opencode/*.db-wal",
                ]),
            ]
        );
        assert_eq!(narrow[0], BTreeSet::new());
    }

    /// Issue 10: a key file in each profile folder may lie under a `read`
    /// mask of the provider part outside every profile, which reads it
    /// whole in a call that does not give that folder; the folder may be
    /// anywhere, so only a mask that can not end in the file is told
    /// apart.
    #[test]
    fn a_login_file_in_profiles_names_the_read_masks_that_may_cover_it() {
        let with_read = |read: &str| {
            let text = edited(
                &with_codex_logins(),
                r#"http = ["chatgpt.com", "api.openai.com"]"#,
                &format!(
                    "http = [\"chatgpt.com\", \"api.openai.com\"]\n\
                     read = {read}"
                ),
            );
            Manifest::parse(&text).expect("valid").providers()[0]
                .permission_lines()
        };
        let none = Manifest::parse(&with_codex_logins()).expect("valid");

        let wide = masks_of_keys(&with_read(r#"["~/.codex*/**"]"#));
        let narrow =
            masks_of_keys(&with_read(r#"["~/.codex*/sessions/*.jsonl"]"#));
        let none = masks_of_keys(&none.providers()[0].permission_lines());

        assert_eq!(wide, [set(&["~/.codex*/**"])]);
        assert_eq!(narrow, [BTreeSet::new()]);
        assert_eq!(none, [BTreeSet::new()]);
    }

    /// Issue 10: a key file the part declares in `keys` is refused as
    /// plain bytes whatever its `read` masks say
    /// (`Permissions::may_read`), so no mask is named for it.
    #[test]
    fn a_key_file_under_a_read_mask_is_still_given_as_handles() {
        let manifest = Manifest::parse(OPENAI_MANIFEST).expect("valid");

        let masks = masks_of_keys(&manifest.agents()[0].permission_lines());

        assert_eq!(masks, [BTreeSet::new(), BTreeSet::new()]);
    }

    /// A line that is no key place has no mask, whatever `read` says.
    #[test]
    fn a_line_that_holds_no_key_names_no_mask() {
        let read = PermissionLine::ReadsFiles(String::from("~/**"));
        let lines = [read.clone()];

        assert_eq!(read_whole_by(&read, &lines), BTreeSet::new());
    }
}
