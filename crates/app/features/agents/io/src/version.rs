//! The version of an agent's program as it prints it for `--version`,
//! started directly with the environment of the user's login shell, the
//! way the agent tab starts it. The feature asks for it only while Agents
//! mode is on screen and once per agent in a run, for profiles whose
//! session files name no version.

use std::sync::Arc;
use std::time::Duration;

use iced::Task;
use otty_agents::{AgentId, agent_of};
use otty_app_agents::{AgentList, AgentsIntent, LoadedVersion};
use otty_app_background::on_own_thread;
use otty_app_login_shell::{LoginEnvironment, output_with_limit};

/// How long a program may take to print its version.
const VERSION_LIMIT: Duration = Duration::from_secs(10);

/// Ask the program of `agent` for its version in the background, found on
/// the `PATH` of the copy `login_env` keeps for the home folder: by its
/// name, or by the full path the last read of the profiles found it at
/// (issue 32). The answer comes back as [`AgentsIntent::VersionLoaded`],
/// with no version when the program fails, prints none, takes too long or
/// the agent is not known.
///
/// # Example
///
/// ```
/// use std::path::Path;
/// use std::sync::Arc;
///
/// use otty_agents::AgentId;
/// use otty_app_agents::AgentList;
/// use otty_app_login_shell::LoginEnvironment;
///
/// let agents: AgentList = Arc::from(Vec::new());
/// let login_env = Arc::new(LoginEnvironment::new(
///     "/bin/zsh",
///     Path::new("/usr/bin/otty"),
///     Path::new("/home/user"),
/// ));
/// let read = otty_app_agents_io::load_version(
///     &agents,
///     AgentId::new("coder"),
///     &login_env,
/// );
///
/// assert_eq!(read.units(), 1);
/// ```
pub fn load_version(
    agents: &AgentList,
    agent: AgentId,
    login_env: &Arc<LoginEnvironment>,
) -> Task<AgentsIntent> {
    let agents = Arc::clone(agents);
    let asked = agent.clone();
    let login_env = Arc::clone(login_env);

    // The program to start may be asked of the plugin process: never on
    // the UI thread.
    on_own_thread(
        format!("asking {} for its version", agent.as_str()),
        move || {
            let program = agent_of(&agents, &asked)?.program_to_start();
            program_version(&login_env, &program)
        },
        || None,
        move |version| {
            AgentsIntent::VersionLoaded(LoadedVersion { agent, version })
        },
    )
}

/// The version `program` prints for `--version`, started directly in the
/// home folder with the environment `login_env` keeps for it. It only
/// prints and ends: it reads no login and starts no session.
fn program_version(
    login_env: &LoginEnvironment,
    program: &str,
) -> Option<String> {
    let start = login_env.direct_start(
        login_env.home(),
        login_env.home(),
        program,
        &[],
    );
    let mut command = start.command();
    command.arg("--version");

    let output = output_with_limit(&mut command, VERSION_LIMIT)?;

    version_in_output(&String::from_utf8_lossy(&output))
}

/// The version in `output`, what an agent's program printed for
/// `--version`: its first word that starts with a digit, or with `v` and a
/// digit, and has a dot, without the `v`, such as `0.169.0` of
/// `coder-cli 0.169.0`. `None` when there is none.
fn version_in_output(output: &str) -> Option<String> {
    output
        .split_whitespace()
        .map(|word| word.strip_prefix('v').unwrap_or(word))
        .map(|word| word.trim_end_matches([',', ';', ')']))
        .find(|word| {
            word.starts_with(|first: char| first.is_ascii_digit())
                && word.contains('.')
        })
        .map(String::from)
}

#[cfg(all(test, unix))]
mod tests {
    use otty_app_testing::task::task_outputs;
    use otty_app_testing::temp_dir::TempDir;

    use super::*;
    use crate::testing::{executable_script, login_env_with};

    #[test]
    fn the_version_is_what_the_program_prints_for_version() {
        let folder = TempDir::new("version-prints");
        let login_env = login_env_with(
            &folder,
            &[(
                "made-up-agent",
                "[ \"$1\" = --version ] && echo 'made-up-agent 1.2.3'",
            )],
        );

        let version = program_version(&login_env, "made-up-agent");

        assert_eq!(version, Some(String::from("1.2.3")));
    }

    /// The program runs in the home folder, whose copy of the environment
    /// it gets.
    #[test]
    fn the_program_runs_in_the_home_folder() {
        let folder = TempDir::new("version-home");
        let home = folder.path().canonicalize().expect("test folder");
        let body = format!(
            "[ \"$(pwd -P)\" = '{}' ] && echo 'made-up-agent 1.2.3'",
            home.display()
        );
        let login_env = login_env_with(&folder, &[("made-up-agent", &body)]);

        let version = program_version(&login_env, "made-up-agent");

        assert_eq!(version, Some(String::from("1.2.3")));
    }

    #[test]
    fn a_program_that_fails_prints_no_version_or_is_missing_has_none() {
        let folder = TempDir::new("version-none");
        let login_env = login_env_with(&folder, &[]);
        let failing = executable_script(folder.path(), "failing", "exit 1");
        let silent = executable_script(folder.path(), "silent", "echo hello");

        assert_eq!(
            program_version(&login_env, &failing.display().to_string()),
            None
        );
        assert_eq!(
            program_version(&login_env, &silent.display().to_string()),
            None
        );
        assert_eq!(program_version(&login_env, "otty-no-such-agent"), None);
    }

    #[test]
    fn the_version_is_the_first_word_with_digits_and_a_dot() {
        assert_eq!(
            version_in_output("2.1.328 (Claude Code)"),
            Some(String::from("2.1.328"))
        );
        assert_eq!(
            version_in_output("codex-cli 0.169.0\n"),
            Some(String::from("0.169.0"))
        );
        assert_eq!(
            version_in_output("coder v1.12.0,"),
            Some(String::from("1.12.0"))
        );
    }

    #[test]
    fn output_with_no_version_has_none() {
        assert_eq!(version_in_output(""), None);
        assert_eq!(version_in_output("command not found"), None);
        assert_eq!(version_in_output("build 2026 ok"), None);
    }

    #[test]
    fn the_answer_names_the_agent_asked() {
        let folder = TempDir::new("version-answer");
        let login_env =
            login_env_with(&folder, &[("codex", "echo 'codex-cli 0.169.0'")]);
        let agents: AgentList =
            std::sync::Arc::from(vec![otty_agents::fixtures::codex_stand_in(
                folder.path(),
            )]);

        let intents = task_outputs(load_version(
            &agents,
            AgentId::new("codex"),
            &login_env,
        ));

        assert_eq!(
            intents,
            vec![AgentsIntent::VersionLoaded(LoadedVersion {
                agent: AgentId::new("codex"),
                version: Some(String::from("0.169.0")),
            })]
        );
    }
}
