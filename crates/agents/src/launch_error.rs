//! Why a command of an agent part is not started: its manifest does not
//! allow it, or the plugin process could not be reached to check it
//! (issue 01 of spec 2026-11-27-plugins-on-trust).

use otty_plugin_host::PluginPart;

use crate::command_refused::CommandRefused;

/// Why a command a part returned, such as a new session or a login, does
/// not start.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LaunchError {
    /// The part's manifest does not allow it.
    #[error("{0}")]
    Refused(CommandRefused),
    /// The plugin process of the part could not be reached; it starts
    /// again by itself, so a later try may start the command.
    #[error("the plugin {} could not be reached", .0.plugin())]
    Unreachable(PluginPart),
}
