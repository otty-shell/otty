//! What the app read from the environment, for the paths of permissions.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The home folder and the environment variables that permission globs
/// such as `{XDG_DATA_HOME}/opencode/**` may start with, and OTTY's own
/// folders, which no glob reaches.
///
/// The crate reads no environment itself: the app reads it once and
/// passes it in, so tests never see the real home folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Environment {
    home: PathBuf,
    vars: BTreeMap<String, String>,
    otty_folders: Vec<PathBuf>,
}

impl Environment {
    /// The user's home folder, what `~` stands for.
    pub fn home(&self) -> &Path {
        &self.home
    }

    /// The value of the variable `name`, if it is set.
    pub fn var(&self, name: &str) -> Option<&str> {
        self.vars.get(name).map(String::as_str)
    }

    /// Every variable that is set, as its name and value, by name.
    ///
    /// ```
    /// use std::path::PathBuf;
    ///
    /// use otty_plugin_manifest::Environment;
    ///
    /// let env = Environment::new(PathBuf::from("/home/user"))
    ///     .with_var("XDG_DATA_HOME", "/data/xdg")
    ///     .with_var("CODEX_HOME", "/data/codex");
    ///
    /// let vars: Vec<(&str, &str)> = env.vars().collect();
    ///
    /// assert_eq!(
    ///     vars,
    ///     [
    ///         ("CODEX_HOME", "/data/codex"),
    ///         ("XDG_DATA_HOME", "/data/xdg")
    ///     ]
    /// );
    /// ```
    pub fn vars(&self) -> impl Iterator<Item = (&str, &str)> {
        self.vars
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
    }

    /// OTTY's own folders: its config, data and cache folders, which hold
    /// the installed plugins, `plugins.json`, `agents.json`, the settings
    /// and the compiled plugins. No part reaches a path inside them,
    /// whatever its globs say (issue 23 of spec
    /// 2026-11-25-agents-review).
    ///
    /// ```
    /// use std::path::PathBuf;
    ///
    /// use otty_plugin_manifest::Environment;
    ///
    /// let env = Environment::new(PathBuf::from("/home/user"))
    ///     .with_otty_folder("/home/user/.config/otty");
    ///
    /// assert_eq!(
    ///     env.otty_folders(),
    ///     [PathBuf::from("/home/user/.config/otty")]
    /// );
    /// ```
    pub fn otty_folders(&self) -> &[PathBuf] {
        &self.otty_folders
    }

    /// The environment with the home folder `home` and no variable set.
    ///
    /// ```
    /// use std::path::{Path, PathBuf};
    ///
    /// use otty_plugin_manifest::Environment;
    ///
    /// let env = Environment::new(PathBuf::from("/home/user"))
    ///     .with_var("CODEX_HOME", "/data/codex");
    ///
    /// assert_eq!(env.home(), Path::new("/home/user"));
    /// assert_eq!(env.var("CODEX_HOME"), Some("/data/codex"));
    /// assert_eq!(env.var("XDG_DATA_HOME"), None);
    /// ```
    pub fn new(home: PathBuf) -> Self {
        Self {
            home,
            vars: BTreeMap::new(),
            otty_folders: Vec::new(),
        }
    }

    /// The same environment with the variable `name` set to `value`.
    pub fn with_var(mut self, name: &str, value: &str) -> Self {
        self.vars.insert(name.to_string(), value.to_string());

        self
    }

    /// The same environment with `folder` among OTTY's own folders.
    pub fn with_otty_folder(mut self, folder: impl Into<PathBuf>) -> Self {
        self.otty_folders.push(folder.into());

        self
    }
}
