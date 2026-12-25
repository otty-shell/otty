//! The environment of the user's login shell, which OTTY starts programs
//! with.
//!
//! A program installed by a version manager, such as one under `nvm`, is
//! on `PATH` only after the user's shell has read its start files. So
//! OTTY asks the user's login shell once for its environment: the shell
//! runs OTTY's own binary with [`PRINT_ENV_FLAG`], which prints it with
//! [`print_env`]. [`LoginEnvironment`] keeps one copy for the home folder
//! and one for each project folder, asks again only when a program or a
//! variable is missing, and tells how a program starts directly with it,
//! with no shell ([`DirectStart`]). A `ZDOTDIR` OTTY inherited that names
//! one of its own folders is stale: neither the asked shell nor a program
//! started directly gets it. [`is_executable_file`] tells whether a
//! file can be run as a program, [`find_on_path`] finds the file a program
//! runs on a `PATH`, [`wait_with_limit`] waits for a program with a time
//! limit, [`output_with_limit`] runs one once within one and [`user_home`]
//! resolves the user's home folder from the process environment.

mod ask;
mod home_dir;
mod login_env;
mod print_env;
mod program_file;
mod wait;
mod zdotdir;

pub use home_dir::user_home;
pub use login_env::{DirectStart, LoginEnvironment, this_binary};
pub use print_env::{PRINT_ENV_FLAG, marked_env, print_env};
pub use program_file::{find_on_path, is_executable_file};
pub use wait::{output_with_limit, wait_with_limit};
pub use zdotdir::Zdotdirs;
