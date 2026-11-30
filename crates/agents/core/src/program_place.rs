//! Where an agent's program is (issue 32): found by its name, as the
//! user's login shell finds it, else at one of the places its installer
//! puts it.

use std::path::{Path, PathBuf};

use crate::agent::Agent;

/// Where OTTY found an agent's program, so it starts it from there.
///
/// ```
/// use std::path::PathBuf;
///
/// use otty_agents::ProgramPlace;
///
/// let at = ProgramPlace::At(PathBuf::from("/home/user/.coder/bin/coder"));
///
/// assert!(at.is_found());
/// assert_eq!(
///     at.start_path(),
///     Some(PathBuf::from("/home/user/.coder/bin/coder"))
/// );
/// assert_eq!(ProgramPlace::ByName.start_path(), None);
/// assert!(!ProgramPlace::Nowhere.is_found());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProgramPlace {
    /// The login shell finds the program by its name.
    ByName,
    /// The program is at this place, one of the agent's
    /// [`program_places`](crate::AgentEntry::program_places).
    At(PathBuf),
    /// The program is nowhere: the agent is not installed.
    Nowhere,
}

impl ProgramPlace {
    /// Whether the program is found, by its name or at a place.
    pub fn is_found(&self) -> bool {
        !matches!(self, Self::Nowhere)
    }

    /// The full path the program starts from, as
    /// [`Agent::start_program_from`] takes it; `None` when it starts by
    /// its name, or is nowhere.
    pub fn start_path(&self) -> Option<PathBuf> {
        match self {
            Self::At(place) => Some(place.clone()),
            _ => None,
        }
    }

    /// Where the program named `program` is: by its name when the login
    /// shell finds it (`is_found_by_name`), else the first of `places`
    /// that holds a program. It only looks.
    ///
    /// ```
    /// use otty_agents::ProgramPlace;
    ///
    /// let place = ProgramPlace::find("coder", &[], |name| name == "coder");
    /// let nowhere = ProgramPlace::find("coder", &[], |_| false);
    ///
    /// assert_eq!(place, ProgramPlace::ByName);
    /// assert_eq!(nowhere, ProgramPlace::Nowhere);
    /// ```
    pub fn find(
        program: &str,
        places: &[PathBuf],
        is_found_by_name: impl Fn(&str) -> bool,
    ) -> Self {
        if is_found_by_name(program) {
            return Self::ByName;
        }

        places
            .iter()
            .find(|place| is_program_file(place))
            .map_or(Self::Nowhere, |place| Self::At(place.clone()))
    }
}

/// Where the program of `agent` is: by its name when the login shell finds
/// it (`is_found_by_name`), else the first of the agent's program places
/// that holds a program. It only looks: the app tells the agent with
/// [`Agent::start_program_from`].
///
/// ```
/// use std::path::Path;
///
/// use otty_agents::fixtures::codex_stand_in;
/// use otty_agents::{ProgramPlace, find_program};
///
/// let codex = codex_stand_in(Path::new("/home/user"));
///
/// let place = find_program(codex.as_ref(), |program| program == "codex");
///
/// assert_eq!(place, ProgramPlace::ByName);
/// ```
pub fn find_program(
    agent: &dyn Agent,
    is_found_by_name: impl Fn(&str) -> bool,
) -> ProgramPlace {
    let entry = agent.entry();

    ProgramPlace::find(
        entry.program(),
        entry.program_places(),
        is_found_by_name,
    )
}

/// Whether `path` is a file its owner, group or anyone may run.
///
/// A forced copy of `is_executable_file` of `otty-app-login-shell` (and of
/// the one of `otty-containers`): this library outside the app depends on
/// no app crate, and that crate may not depend on otty-agents
/// (`deny.toml`). Change them together.
fn is_program_file(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{MockAgent, mock_entry};
    #[cfg(unix)]
    use crate::testing::{TempDir, write_file, write_program};

    /// A made-up agent whose program `mock-agent` its installer puts at
    /// one of `places`.
    fn mock_with_places(places: Vec<PathBuf>) -> MockAgent {
        let mut agent = MockAgent::new();
        agent.expect_entry().return_const(
            mock_entry("mock", "mock-agent").with_program_places(places),
        );
        agent
    }

    fn no_program(_program: &str) -> bool {
        false
    }

    #[test]
    fn a_program_the_login_shell_finds_is_found_by_its_name() {
        let agent = mock_with_places(Vec::new());

        let place = find_program(&agent, |program| program == "mock-agent");

        assert_eq!(place, ProgramPlace::ByName);
    }

    #[test]
    fn a_program_found_nowhere_is_nowhere() {
        let agent = mock_with_places(Vec::new());

        let place = find_program(&agent, no_program);

        assert_eq!(place, ProgramPlace::Nowhere);
        assert!(!place.is_found());
    }

    /// Issue 32: the login shell does not find `mock-agent` by its name,
    /// but its installer put it at the second of its program places.
    #[cfg(unix)]
    #[test]
    fn a_program_at_a_program_place_is_found_when_the_shell_finds_nothing() {
        let temp = TempDir::new();
        let place = temp.path().join("bin/mock-agent");
        write_program(&place);
        let agent = mock_with_places(vec![
            temp.path().join("missing/mock-agent"),
            place.clone(),
        ]);

        let found = find_program(&agent, no_program);

        assert_eq!(found, ProgramPlace::At(place.clone()));
        assert_eq!(found.start_path(), Some(place));
    }

    /// Issue 32: the name comes first: a program the login shell finds is
    /// started by its name, even with a copy at a program place.
    #[cfg(unix)]
    #[test]
    fn the_name_comes_before_a_program_place() {
        let temp = TempDir::new();
        let place = temp.path().join("bin/mock-agent");
        write_program(&place);
        let agent = mock_with_places(vec![place]);

        let found = find_program(&agent, |program| program == "mock-agent");

        assert_eq!(found, ProgramPlace::ByName);
    }

    /// Issue 32: a file that is not a program, or no file, at a program
    /// place is no program.
    #[cfg(unix)]
    #[test]
    fn a_place_with_no_program_finds_nothing() {
        let temp = TempDir::new();
        let not_a_program = temp.path().join("bin/mock-agent");
        write_file(&not_a_program, "not a program");
        let agent = mock_with_places(vec![
            not_a_program,
            temp.path().join("bin"),
            temp.path().join("missing/mock-agent"),
        ]);

        let found = find_program(&agent, no_program);

        assert_eq!(found, ProgramPlace::Nowhere);
    }
}
