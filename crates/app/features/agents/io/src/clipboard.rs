//! The clipboard of Agents mode: the command that continues a session and
//! the id of a session.

use iced::Task;
use otty_agents::AgentCommand;
use otty_app_agents::AgentsIntent;

/// Put the line that runs `command` in a shell on the clipboard, as a
/// need's line and Add account show it: its variables, then the program
/// and its arguments, each quoted, such as
/// `CODER_HOME='/home/user/.coder-work' 'coder' 'resume' 'a1'`.
pub fn copy_command(command: &AgentCommand) -> Task<AgentsIntent> {
    iced::clipboard::write(command.to_string())
}

/// Put `text` on the clipboard.
pub fn copy_text(text: String) -> Task<AgentsIntent> {
    iced::clipboard::write(text)
}
