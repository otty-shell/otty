//! The command of an agent written as one line for the user's shell, as a
//! need, Add account and Copy command show it.

use otty_agents::AgentCommand;
use otty_app_domain::shell_session::{BadVariableName, command_line};

/// Return `command` as one line for the user's shell at `shell`: its
/// variables, then the program and its arguments, each quoted for that
/// shell. A command with a variable name a shell would read some other way
/// is refused.
///
/// # Example
///
/// ```
/// use otty_agents::AgentCommand;
/// use otty_app_agents::agent_command_line;
///
/// let command = AgentCommand::new("coder").with_arg("resume");
///
/// assert_eq!(
///     agent_command_line("/bin/zsh", &command),
///     Ok(String::from("'coder' 'resume'"))
/// );
/// ```
pub fn agent_command_line(
    shell: &str,
    command: &AgentCommand,
) -> Result<String, BadVariableName> {
    command_line(shell, command.program(), command.args(), command.env())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_has_the_variables_the_program_and_its_arguments() {
        let command = AgentCommand::new("/opt/coder/bin/coder")
            .with_arg("resume")
            .with_arg("a1")
            .with_env("CODER_HOME", "/home/user/.coder-work");

        let line = agent_command_line("/bin/zsh", &command);

        assert_eq!(
            line.as_deref(),
            Ok(
                "CODER_HOME='/home/user/.coder-work' '/opt/coder/bin/coder' 'resume' 'a1'"
            )
        );
    }

    #[test]
    fn a_command_with_a_bad_variable_name_has_no_line() {
        let command = AgentCommand::new("coder").with_env("KEY; rm", "x");

        let line = agent_command_line("/bin/zsh", &command);

        assert_eq!(
            line.map_err(|refused| refused.name().to_string()),
            Err(String::from("KEY; rm"))
        );
    }
}
