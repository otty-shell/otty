//! What the app read from the environment: the home folder and the
//! variables the parts of a plugin see.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The home folder and the environment variables the parts of a plugin
/// see, such as `XDG_DATA_HOME`, which a program place such as
/// `{XDG_DATA_HOME}/opencode/bin/opencode` may start with.
///
/// The crate reads no environment itself: the app reads it once and
/// passes it in, so tests never see the real home folder. It crosses from
/// OTTY to the plugin process as it is.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Environment {
    home: PathBuf,
    vars: BTreeMap<String, String>,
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
        }
    }

    /// The same environment with the variable `name` set to `value`.
    pub fn with_var(mut self, name: &str, value: &str) -> Self {
        self.vars.insert(name.to_string(), value.to_string());

        self
    }
}

/// Whether `name` can name an environment variable: ASCII letters, digits
/// and `_`, not starting with a digit. A manifest names only such
/// variables, and only such a name is ever put into a command of the
/// user's shell, since every shell reads it as a variable.
///
/// ```
/// use otty_plugin_manifest::is_variable_name;
///
/// assert!(is_variable_name("EXAMPLE_KEY"));
/// assert!(!is_variable_name("KEY; echo"));
/// ```
pub fn is_variable_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    let first_ok = bytes
        .next()
        .is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'_');

    first_ok && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

#[cfg(test)]
mod tests {
    use super::is_variable_name;

    #[test]
    fn a_variable_name_is_letters_digits_and_underscores() {
        assert!(is_variable_name("EXAMPLE_KEY"));
        assert!(is_variable_name("_key2"));
        assert!(!is_variable_name(""));
        assert!(!is_variable_name("1KEY"));
        assert!(!is_variable_name("KEY NAME"));
        assert!(!is_variable_name("KEY;rm"));
        assert!(!is_variable_name("$(KEY)"));
        assert!(!is_variable_name("КЛЮЧ"));
    }
}
