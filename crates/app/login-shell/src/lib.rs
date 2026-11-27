//! How a program runs through the user's login shell.
//!
//! A program installed by a version manager, such as one under `nvm`, is
//! on `PATH` only after the user's shell has read its start files, so a
//! program OTTY starts by name runs through the user's shell, started as a
//! login and interactive shell: [`login_shell_args`] gives its arguments,
//! [`exec_script`] the script that replaces the shell with the program,
//! and [`quote_word`] quotes one word for it. [`is_executable_file`] tells
//! whether a file can be run as a program, such as the shell itself, and
//! [`wait_with_limit`] waits for a program with a time limit.

mod login;
mod program_file;
mod wait;

pub use login::{exec_script, login_shell_args, quote_word};
pub use program_file::is_executable_file;
pub use wait::wait_with_limit;
