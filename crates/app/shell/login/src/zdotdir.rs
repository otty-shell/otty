//! The `ZDOTDIR` OTTY inherited, which may be stale.
//!
//! zsh reads its start files from `$ZDOTDIR`. An OTTY started from an OTTY
//! tab of an older build inherits `ZDOTDIR=~/.config/otty`, OTTY's config
//! folder, and one started from a tab whose `.zshenv` did not run may
//! inherit OTTY's integration folder: such a `ZDOTDIR` is stale, and a
//! shell OTTY asks, a program it starts or a new zsh tab, as the user's
//! own `ZDOTDIR` to put back ([`Zdotdirs::users_own`]), must not get it. A
//! tab also
//! keeps the user's own `ZDOTDIR` in [`ORIGINAL_ZDOTDIR`], which is put
//! back. Any other `ZDOTDIR` is the user's own, set in the desktop session
//! for example, and is kept.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The variable in which a zsh tab of OTTY keeps the user's own `ZDOTDIR`
/// while its own one names OTTY's integration folder.
pub(crate) const ORIGINAL_ZDOTDIR: &str = "OTTY_ORIG_ZDOTDIR";

/// What OTTY knows of `ZDOTDIR`: the one it inherited, the user's own one
/// an OTTY tab kept in [`ORIGINAL_ZDOTDIR`], and OTTY's own folders, which
/// a stale one names.
///
/// # Example
///
/// ```
/// use std::ffi::{OsStr, OsString};
/// use std::path::PathBuf;
///
/// use otty_app_login_shell::Zdotdirs;
///
/// let config = PathBuf::from("/home/user/.config/otty");
/// let stale = Zdotdirs::new(Some(config.clone().into()), None, vec![config]);
/// let own = Zdotdirs::new(
///     Some(OsString::from("/home/user/.config/zsh")),
///     None,
///     Vec::new(),
/// );
///
/// assert_eq!(stale.users_own(), None);
/// assert_eq!(own.users_own(), Some(OsStr::new("/home/user/.config/zsh")));
/// ```
#[derive(Debug, Clone)]
pub struct Zdotdirs {
    inherited: Option<OsString>,
    original: Option<OsString>,
    otty_folders: Vec<PathBuf>,
}

impl Zdotdirs {
    /// OTTY's own folders a stale `ZDOTDIR` names.
    pub fn otty_folders(&self) -> &[PathBuf] {
        &self.otty_folders
    }

    /// What OTTY knows when it inherited `inherited` as `ZDOTDIR` and
    /// `original` as `OTTY_ORIG_ZDOTDIR`, with `otty_folders` as its own
    /// folders.
    pub fn new(
        inherited: Option<OsString>,
        original: Option<OsString>,
        otty_folders: Vec<PathBuf>,
    ) -> Self {
        Self {
            inherited,
            original,
            otty_folders,
        }
    }

    /// The `ZDOTDIR` and `OTTY_ORIG_ZDOTDIR` of this process, with
    /// `otty_folders` as OTTY's own folders.
    pub fn of_this_process(otty_folders: Vec<PathBuf>) -> Self {
        Self::new(
            std::env::var_os("ZDOTDIR"),
            std::env::var_os(ORIGINAL_ZDOTDIR),
            otty_folders,
        )
    }

    /// The user's own `ZDOTDIR`: the one an OTTY tab kept in
    /// `OTTY_ORIG_ZDOTDIR`, else the inherited one when it is not stale.
    /// `None` when the user has none.
    pub fn users_own(&self) -> Option<&OsStr> {
        if let Some(original) = &self.original {
            return Some(original);
        }

        self.inherited
            .as_deref()
            .filter(|zdotdir| !self.is_stale(zdotdir))
    }

    /// Whether `zdotdir` is stale: it names one of OTTY's own folders.
    pub(crate) fn is_stale(&self, zdotdir: &OsStr) -> bool {
        let zdotdir = Path::new(zdotdir);

        self.otty_folders.iter().any(|folder| folder == zdotdir)
    }

    /// Give the user's shell, started by `command` with OTTY's own
    /// environment, the user's `ZDOTDIR`: the kept original when there is
    /// one, none when the inherited one is stale, else the inherited one
    /// as it is. It never gets [`ORIGINAL_ZDOTDIR`].
    pub(crate) fn prepare_shell(&self, command: &mut Command) {
        command.env_remove(ORIGINAL_ZDOTDIR);

        if let Some(original) = &self.original {
            command.env("ZDOTDIR", original);
        } else if self.inherited_is_stale() {
            command.env_remove("ZDOTDIR");
        }
    }

    /// Take out of `vars` the variables a program must not get:
    /// [`ORIGINAL_ZDOTDIR`], and `ZDOTDIR` when it is stale.
    pub(crate) fn drop_from(&self, vars: &mut BTreeMap<String, String>) {
        vars.remove(ORIGINAL_ZDOTDIR);

        let is_stale = vars
            .get("ZDOTDIR")
            .is_some_and(|zdotdir| self.is_stale(OsStr::new(zdotdir)));
        if is_stale {
            vars.remove("ZDOTDIR");
        }
    }

    /// The variables to remove from a program started directly with
    /// `vars` on top of OTTY's own environment: always
    /// [`ORIGINAL_ZDOTDIR`], and the stale `ZDOTDIR` OTTY inherited when
    /// `vars` sets none over it.
    pub(crate) fn removed_from_direct_start(
        &self,
        vars: &BTreeMap<String, String>,
    ) -> Vec<String> {
        let mut removed = vec![String::from(ORIGINAL_ZDOTDIR)];

        if !vars.contains_key("ZDOTDIR") && self.inherited_is_stale() {
            removed.push(String::from("ZDOTDIR"));
        }

        removed
    }

    /// Whether the `ZDOTDIR` OTTY inherited is stale.
    fn inherited_is_stale(&self) -> bool {
        self.inherited
            .as_deref()
            .is_some_and(|zdotdir| self.is_stale(zdotdir))
    }
}

#[cfg(test)]
impl Zdotdirs {
    /// What OTTY knows when it inherited `inherited` as `ZDOTDIR` and
    /// `original` as [`ORIGINAL_ZDOTDIR`], with `otty_folders` its own.
    pub(crate) fn inherited(
        inherited: Option<&str>,
        original: Option<&str>,
        otty_folders: &[&str],
    ) -> Self {
        Self {
            inherited: inherited.map(OsString::from),
            original: original.map(OsString::from),
            otty_folders: otty_folders.iter().map(PathBuf::from).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// OTTY's config folder and its zsh integration folder.
    const OTTY_FOLDERS: [&str; 2] = [
        "/home/user/.config/otty",
        "/home/user/.local/share/otty/shell-integration/zsh",
    ];

    /// What `command` changes of `ZDOTDIR` and `OTTY_ORIG_ZDOTDIR`:
    /// `Some(value)` for a value set, `None` for one removed.
    fn changes(command: &Command) -> BTreeMap<String, Option<String>> {
        command
            .get_envs()
            .map(|(name, value)| {
                (
                    name.to_string_lossy().into_owned(),
                    value.map(|value| value.to_string_lossy().into_owned()),
                )
            })
            .collect()
    }

    fn vars(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect()
    }

    #[test]
    fn a_zdotdir_is_stale_only_when_it_names_an_otty_folder() {
        let zdotdirs = Zdotdirs::inherited(None, None, &OTTY_FOLDERS);

        assert!(zdotdirs.is_stale(OsStr::new("/home/user/.config/otty")));
        assert!(zdotdirs.is_stale(OsStr::new("/home/user/.config/otty/")));
        assert!(zdotdirs.is_stale(OsStr::new(
            "/home/user/.local/share/otty/shell-integration/zsh"
        )));
        assert!(!zdotdirs.is_stale(OsStr::new("/home/user/.config/zsh")));
        assert!(!zdotdirs.is_stale(OsStr::new("/home/user/.config")));
    }

    /// The user's own `ZDOTDIR`, set in the desktop session, is kept.
    #[test]
    fn the_shell_keeps_the_users_own_zdotdir() {
        let zdotdirs = Zdotdirs::inherited(
            Some("/home/user/.config/zsh"),
            None,
            &OTTY_FOLDERS,
        );
        let mut command = Command::new("zsh");

        zdotdirs.prepare_shell(&mut command);

        assert_eq!(
            changes(&command),
            BTreeMap::from([(String::from(ORIGINAL_ZDOTDIR), None)])
        );
    }

    /// A `ZDOTDIR` naming OTTY's config folder or its integration folder is
    /// removed.
    #[test]
    fn the_shell_does_not_get_a_stale_zdotdir() {
        for stale in OTTY_FOLDERS {
            let zdotdirs =
                Zdotdirs::inherited(Some(stale), None, &OTTY_FOLDERS);
            let mut command = Command::new("zsh");

            zdotdirs.prepare_shell(&mut command);

            assert_eq!(
                changes(&command),
                BTreeMap::from([
                    (String::from(ORIGINAL_ZDOTDIR), None),
                    (String::from("ZDOTDIR"), None),
                ]),
                "{stale}"
            );
        }
    }

    /// The user's own `ZDOTDIR` an OTTY tab kept is put back.
    #[test]
    fn the_shell_gets_the_kept_original_back() {
        let zdotdirs = Zdotdirs::inherited(
            Some("/home/user/.config/otty"),
            Some("/home/user/.zsh"),
            &OTTY_FOLDERS,
        );
        let mut command = Command::new("zsh");

        zdotdirs.prepare_shell(&mut command);

        assert_eq!(
            changes(&command),
            BTreeMap::from([
                (String::from(ORIGINAL_ZDOTDIR), None),
                (
                    String::from("ZDOTDIR"),
                    Some(String::from("/home/user/.zsh"))
                ),
            ])
        );
    }

    /// The kept copy loses a stale `ZDOTDIR` and every
    /// `OTTY_ORIG_ZDOTDIR`, and keeps the user's own `ZDOTDIR`.
    #[test]
    fn the_kept_copy_keeps_only_the_users_own_zdotdir() {
        let zdotdirs = Zdotdirs::inherited(None, None, &OTTY_FOLDERS);
        let mut stale = vars(&[
            ("ZDOTDIR", "/home/user/.config/otty"),
            (ORIGINAL_ZDOTDIR, "/home/user/.zsh"),
            ("EDITOR", "vi"),
        ]);
        let mut own = vars(&[("ZDOTDIR", "/home/user/.config/zsh")]);

        zdotdirs.drop_from(&mut stale);
        zdotdirs.drop_from(&mut own);

        assert_eq!(stale, vars(&[("EDITOR", "vi")]));
        assert_eq!(own, vars(&[("ZDOTDIR", "/home/user/.config/zsh")]));
    }

    /// A program started directly does not inherit a stale `ZDOTDIR` or an
    /// `OTTY_ORIG_ZDOTDIR` from OTTY; a `ZDOTDIR` of its variables, or the
    /// user's own one OTTY inherited, stays.
    #[test]
    fn a_direct_start_does_not_inherit_a_stale_zdotdir() {
        let stale = Zdotdirs::inherited(
            Some("/home/user/.config/otty"),
            Some("/home/user/.zsh"),
            &OTTY_FOLDERS,
        );
        let own = Zdotdirs::inherited(
            Some("/home/user/.config/zsh"),
            None,
            &OTTY_FOLDERS,
        );
        let set_over = vars(&[("ZDOTDIR", "/home/user/.zsh")]);

        assert_eq!(
            stale.removed_from_direct_start(&BTreeMap::new()),
            [ORIGINAL_ZDOTDIR, "ZDOTDIR"]
        );
        assert_eq!(
            stale.removed_from_direct_start(&set_over),
            [ORIGINAL_ZDOTDIR]
        );
        assert_eq!(
            own.removed_from_direct_start(&BTreeMap::new()),
            [ORIGINAL_ZDOTDIR]
        );
    }

    /// The user's own `ZDOTDIR` is the one an OTTY tab kept, else the
    /// inherited one when it is not stale; a stale one is nobody's.
    #[test]
    fn the_users_own_zdotdir_is_the_kept_one_or_one_that_is_not_stale() {
        let own = |inherited, original| {
            Zdotdirs::inherited(inherited, original, &OTTY_FOLDERS)
                .users_own()
                .map(|zdotdir| zdotdir.to_string_lossy().into_owned())
        };

        assert_eq!(
            own(Some("/home/user/.config/zsh"), None).as_deref(),
            Some("/home/user/.config/zsh")
        );
        assert_eq!(own(Some("/home/user/.config/otty"), None), None);
        assert_eq!(
            own(Some("/home/user/.config/otty"), Some("/home/user/.zsh"))
                .as_deref(),
            Some("/home/user/.zsh")
        );
        assert_eq!(own(None, None), None);
    }
}
