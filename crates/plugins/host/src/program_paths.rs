//! Where OTTY found the programs of a plugin's parts (issue 32, and issue
//! 01 of spec 2026-11-25-agents-review): a program the user's login shell
//! does not find by its name, but that is at one of the program places
//! its part's manifest names, is started by that full path. It is the
//! same for a part of any domain. The plugin asks for it by its name, or by that path in
//! the command of a found profile. The plugin process starts the programs
//! of calls by these paths, and OTTY the commands of terminal tabs, each
//! with its own copy.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The programs of one plugin that are started by a full path, by name.
#[derive(Debug, Default)]
pub struct ProgramPaths {
    found: Mutex<BTreeMap<String, PathBuf>>,
}

impl ProgramPaths {
    /// Every program started by a full path, with that path, by name.
    pub fn paths(&self) -> Vec<(String, PathBuf)> {
        self.found()
            .iter()
            .map(|(name, path)| (name.clone(), path.clone()))
            .collect()
    }

    /// The program `name` is started by `path` from now on; `None`: by
    /// its name again.
    pub fn set(&self, name: &str, path: Option<PathBuf>) {
        let mut found = self.found();

        match path {
            Some(path) => found.insert(name.to_string(), path),
            None => found.remove(name),
        };
    }

    /// How the program a plugin asks for as `asked`, by its name or by
    /// the full path it was found at, is started: by that path, else as
    /// it was asked.
    ///
    /// ```
    /// use std::path::PathBuf;
    ///
    /// use otty_plugin_host::ProgramPaths;
    ///
    /// let paths = ProgramPaths::default();
    /// paths.set("agent", Some(PathBuf::from("/opt/agent")));
    ///
    /// assert_eq!(paths.program_to_start("agent"), "/opt/agent");
    /// assert_eq!(paths.program_to_start("/opt/agent"), "/opt/agent");
    /// assert_eq!(paths.program_to_start("other"), "other");
    /// ```
    pub fn program_to_start(&self, asked: &str) -> String {
        let found = self.found();

        let is_found_path =
            found.values().any(|path| path.as_os_str() == asked);
        match found.get(asked) {
            Some(path) if !is_found_path => path.display().to_string(),
            _ => asked.to_string(),
        }
    }

    fn found(&self) -> MutexGuard<'_, BTreeMap<String, PathBuf>> {
        self.found.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOUND: &str = "/home/user/.opencode/bin/opencode";

    #[test]
    fn a_found_program_is_started_by_its_path_whether_asked_by_name_or_path() {
        let paths = ProgramPaths::default();
        paths.set("opencode", Some(PathBuf::from(FOUND)));

        assert_eq!(paths.program_to_start("opencode"), FOUND);
        assert_eq!(paths.program_to_start(FOUND), FOUND);
        assert_eq!(paths.program_to_start("codex"), "codex");
        assert_eq!(paths.program_to_start("/tmp/opencode"), "/tmp/opencode");
        assert_eq!(
            paths.paths(),
            [("opencode".to_string(), PathBuf::from(FOUND))]
        );
    }

    #[test]
    fn a_program_the_shell_finds_again_is_started_by_its_name() {
        let paths = ProgramPaths::default();
        paths.set("opencode", Some(PathBuf::from(FOUND)));

        paths.set("opencode", None);

        assert_eq!(paths.program_to_start("opencode"), "opencode");
        assert_eq!(paths.program_to_start(FOUND), FOUND);
        assert!(paths.paths().is_empty());
    }
}
