//! Where an agent part's program is installed and how to install it
//! (issue 32): the places its official installer puts the program, which
//! OTTY checks when the login shell does not find it by its name, and the
//! command or page that installs it.

use std::path::{Component, Path, PathBuf};

use crate::environment::{Environment, is_variable_name};
use crate::plugin_page::is_plugin_page;

/// One place an agent's installer puts its program, such as
/// `~/.opencode/bin/opencode`: from home (`~`), from a variable
/// (`{XDG_DATA_HOME}`) or from the root (`/`), one file and no `..`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramPlace {
    text: String,
    start: PlaceStart,
    rest: String,
}

impl ProgramPlace {
    /// The place as the manifest writes it.
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// The place on this computer, with `~` or the variable replaced by
    /// its folder; `None` when the variable is not set or does not hold an
    /// absolute path with no `..`.
    ///
    /// ```
    /// use std::path::{Path, PathBuf};
    ///
    /// use otty_plugin_manifest::{Environment, Manifest};
    ///
    /// let manifest = Manifest::parse(
    ///     r#"
    ///     [plugin]
    ///     id = "example"
    ///     name = "Example"
    ///     version = "0.1.0"
    ///     wasm = "example.wasm"
    ///
    ///     [[agents.agent]]
    ///     id = "example-agent"
    ///     name = "Example agent"
    ///     icon = "example.svg"
    ///     program_places = ["~/.example/bin/example-agent"]
    ///     "#,
    /// )
    /// .expect("a valid manifest");
    /// let env = Environment::new(PathBuf::from("/home/user"));
    ///
    /// let place = &manifest.agents()[0].program_places()[0];
    ///
    /// assert_eq!(
    ///     place.path_on(&env).as_deref(),
    ///     Some(Path::new("/home/user/.example/bin/example-agent"))
    /// );
    /// ```
    pub fn path_on(&self, env: &Environment) -> Option<PathBuf> {
        let base = match &self.start {
            PlaceStart::Root => return Some(PathBuf::from(&self.rest)),
            PlaceStart::Home => env.home().to_str()?,
            PlaceStart::Var(name) => env.var(name)?,
        };
        if !is_plain_absolute(Path::new(base)) {
            return None;
        }

        let base = base.trim_end_matches('/');

        Some(PathBuf::from(format!("{base}{}", self.rest)))
    }

    /// The place in `text`, checked; the error says why it is refused.
    pub(crate) fn parse(text: &str) -> Result<Self, ProgramPlaceError> {
        if text.split('/').any(|segment| segment == "..") {
            return Err(ProgramPlaceError::ParentFolder);
        }
        if text.contains(['*', '?', '[', ']'])
            || text.chars().skip(1).any(|c| c == '{')
        {
            return Err(ProgramPlaceError::Pattern);
        }

        let (start, rest) = match text.strip_prefix('/') {
            Some(_) => (PlaceStart::Root, text),
            None => split_start(text).ok_or(ProgramPlaceError::BadStart)?,
        };
        if rest.trim_end_matches('/').is_empty() || rest.ends_with('/') {
            return Err(ProgramPlaceError::NoFile);
        }

        Ok(Self {
            text: text.to_string(),
            start,
            rest: rest.to_string(),
        })
    }
}

/// Why a program place is refused, in words that follow "which".
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    thiserror::Error,
    serde::Serialize,
    serde::Deserialize,
)]
pub enum ProgramPlaceError {
    /// A segment of the place is `..`.
    #[error("contains `..`")]
    ParentFolder,
    /// The place holds glob characters or a variable past its start.
    #[error("holds a pattern; a program place names one file")]
    Pattern,
    /// The place starts with something else than `~`, `/` or a variable.
    #[error(
        "must start with `~`, `/` or a variable such as `{{XDG_DATA_HOME}}`"
    )]
    BadStart,
    /// The place ends with a folder.
    #[error("names no file")]
    NoFile,
}

/// What a program place starts from.
#[derive(Debug, Clone, PartialEq, Eq)]
enum PlaceStart {
    /// `/`: the place is already absolute.
    Root,
    /// `~`: the home folder.
    Home,
    /// `{NAME}`: the folder the variable `NAME` names.
    Var(String),
}

/// How to install an agent's program: a command that runs in a terminal
/// tab the user sees, a page about it, or both.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramInstall {
    command: Vec<String>,
    page: Option<String>,
}

impl ProgramInstall {
    /// The program and its arguments, such as `["sh", "-c", "curl … |
    /// sh"]`; empty when only a page is given.
    pub fn command(&self) -> &[String] {
        &self.command
    }

    /// The `https` page about installing the program.
    pub fn page(&self) -> Option<&str> {
        self.page.as_deref()
    }

    /// The install of `command` and `page`, checked; the error says why it
    /// is refused.
    pub(crate) fn new(
        command: &[String],
        page: Option<&str>,
    ) -> Result<Self, ProgramInstallError> {
        if command.is_empty() && page.is_none() {
            return Err(ProgramInstallError::NoWay);
        }
        if command
            .first()
            .is_some_and(|program| program.trim().is_empty())
        {
            return Err(ProgramInstallError::EmptyProgram);
        }
        if let Some(page) = page
            && !is_plugin_page(page)
        {
            return Err(ProgramInstallError::BadPage(page.to_string()));
        }

        Ok(Self {
            command: command.to_vec(),
            page: page.map(String::from),
        })
    }
}

/// Why an agent's install is refused, in words that follow the part's
/// name.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    thiserror::Error,
    serde::Serialize,
    serde::Deserialize,
)]
pub enum ProgramInstallError {
    /// The install has neither a command nor a page.
    #[error("has an install with no command and no page")]
    NoWay,
    /// The install command's program is blank.
    #[error("has an install command with an empty program")]
    EmptyProgram,
    /// The install page, as written, is not an `https` page with a host.
    #[error("has the install page `{0}`, not an https:// page with a host")]
    BadPage(String),
}

/// The start of `text`, `~` or `{NAME}`, and the rest after it, which is
/// empty or starts with `/`; `None` for any other start.
fn split_start(text: &str) -> Option<(PlaceStart, &str)> {
    if let Some(rest) = text.strip_prefix('~')
        && (rest.is_empty() || rest.starts_with('/'))
    {
        return Some((PlaceStart::Home, rest));
    }

    let after_brace = text.strip_prefix('{')?;
    let (name, rest) = after_brace.split_once('}')?;
    if !is_variable_name(name) || !(rest.is_empty() || rest.starts_with('/')) {
        return None;
    }

    Some((PlaceStart::Var(name.to_string()), rest))
}

/// Whether `path` is absolute and holds no `..`, so a place can tell where
/// it points without asking the disk.
fn is_plain_absolute(path: &Path) -> bool {
    path.is_absolute()
        && path
            .components()
            .all(|component| !matches!(component, Component::ParentDir))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env() -> Environment {
        Environment::new(PathBuf::from("/home/user/"))
            .with_var("XDG_DATA_HOME", "/data/xdg/")
            .with_var("RELATIVE", "data/xdg")
    }

    fn place(text: &str) -> ProgramPlace {
        ProgramPlace::parse(text).expect("a valid place")
    }

    #[test]
    fn a_place_is_made_concrete_for_this_computer() {
        assert_eq!(
            place("~/.opencode/bin/opencode").path_on(&env()),
            Some(PathBuf::from("/home/user/.opencode/bin/opencode"))
        );
        assert_eq!(
            place("{XDG_DATA_HOME}/opencode/bin/opencode").path_on(&env()),
            Some(PathBuf::from("/data/xdg/opencode/bin/opencode"))
        );
        assert_eq!(
            place("/opt/opencode/bin/opencode").path_on(&env()),
            Some(PathBuf::from("/opt/opencode/bin/opencode"))
        );
    }

    #[test]
    fn a_variable_that_is_not_set_or_not_absolute_is_no_place() {
        assert_eq!(place("{UNSET}/bin/opencode").path_on(&env()), None);
        assert_eq!(place("{RELATIVE}/bin/opencode").path_on(&env()), None);
    }

    #[test]
    fn a_place_keeps_glob_free_characters_of_the_home_folder() {
        let env = Environment::new(PathBuf::from("/home/a b"));

        assert_eq!(
            place("~/.local/bin/claude").path_on(&env),
            Some(PathBuf::from("/home/a b/.local/bin/claude"))
        );
    }
}
