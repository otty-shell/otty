//! The shell new terminals start, the OTTY shell integration, and the
//! commands OTTY starts by name.
//!
//! [`ShellSession`] is the session new terminal tabs start: the user's
//! shell, in the home folder or in a folder the tab asks for. The
//! integration writes the bundled zsh and bash scripts to OTTY's own
//! integration folder and adds them to a shell's launch options, so the
//! shell reports its commands and current folder to the terminal while it
//! reads the user's own start files. The binary writes the files with
//! [`integrate`], in the background, at start and when the shell changes in
//! Settings; quick launch adds them to a launch of a plain zsh or bash. At
//! start the binary also removes the files an older OTTY wrote into its
//! config folder ([`remove_old_integration`]).
//!
//! A program OTTY starts by name, such as a coding agent, starts directly
//! with the environment of the user's login shell
//! ([`command_session`]), so a program installed by a version manager is
//! found; how that environment is asked and kept is
//! `otty-app-login-shell`'s. [`command_line`] writes such a command as one
//! line for the user's shell, to show and copy it.

mod command_line;
mod integration;
mod old_integration;
mod session;

pub use command_line::{BadVariableName, command_line};
pub use integration::{
    integrate, integrated_shell_session, with_shell_integration,
    zsh_integration_folder,
};
pub use old_integration::remove_old_integration;
pub use session::{ShellSession, command_session, shell_session_options};
