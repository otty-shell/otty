//! The clipboard of Agents mode: the command that continues a session and
//! the id of a session.

use iced::Task;
use otty_agents::AgentCommand;
use otty_app_agents::AgentsIntent;
use otty_app_shell::command_line;

/// Put the line that runs `command` in the user's shell at `shell` on the
/// clipboard, as a need's line and Add account show it: its variables,
/// then the program and its arguments, each quoted for that shell, such as
/// `CODER_HOME='/home/user/.coder-work' 'coder' 'resume' 'a1'`. A command
/// whose line is refused, for a variable name a shell would read some
/// other way, is not copied.
pub fn copy_command(shell: &str, command: &AgentCommand) -> Task<AgentsIntent> {
    let line =
        command_line(shell, command.program(), command.args(), command.env());

    match line {
        Ok(line) => iced::clipboard::write(line),
        Err(refused) => {
            log::warn!("the command is not copied: {refused}");
            Task::none()
        },
    }
}

/// Put `text` on the clipboard.
pub fn copy_text(text: String) -> Task<AgentsIntent> {
    iced::clipboard::write(text)
}
