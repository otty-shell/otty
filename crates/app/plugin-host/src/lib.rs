//! The plugin process of the OTTY app, `otty --plugin-host` (ADR 0002,
//! point 3): [`run`] serves OTTY over this process's stdin and stdout with
//! the one plugin engine, whose plugins start their programs and hidden
//! terminals directly, with the environment of the user's login shell. The
//! process asks the shell for it on its own, as the app does.
//!
//! The binary's `main` reads the flag [`PLUGIN_HOST_FLAG`] and calls
//! [`run`] before it starts the window, so the process loads no window,
//! GPU or font code: this crate does not depend on `iced`.
//!
//! The process ends with OTTY: it serves until its stdin closes, which
//! happens when OTTY ends on every system, and on Linux it also asks the
//! kernel to kill it when OTTY dies (`PR_SET_PDEATHSIG`). macOS has no
//! such request, so there the closed stdin is the only sign. Its stderr is
//! OTTY's own, so what it logs, even a failed allocation, shows in OTTY's
//! terminal or journal.

mod agent_program;
mod hidden_terminal;
mod run_once;
#[cfg(test)]
mod testing;

use std::path::PathBuf;
use std::sync::Arc;

use otty_app_login_shell::{LoginEnvironment, this_binary};
use otty_plugin_host::PluginEngine;
#[cfg(target_os = "linux")]
use otty_plugin_process::PARENT_PID_VARIABLE;
use otty_plugin_process::frame::FrameError;
use otty_plugin_process::{EngineSetup, Served, VERSION_MISMATCH_EXIT};
use otty_plugin_types::EngineError;

use crate::agent_program::DirectPrograms;
use crate::hidden_terminal::DirectTerminals;

/// The argument that starts OTTY's binary as the plugin process.
pub const PLUGIN_HOST_FLAG: &str = "--plugin-host";

/// Serves OTTY until it closes this process's stdin, and gives the exit
/// code of the process: 0, or [`VERSION_MISMATCH_EXIT`] when OTTY is
/// another build. The error is a broken channel.
///
/// ```no_run
/// match otty_app_plugin_host::run() {
///     Ok(code) => std::process::exit(code),
///     Err(reason) => eprintln!("the plugin process stopped: {reason}"),
/// }
/// ```
pub fn run() -> Result<i32, FrameError> {
    die_with_otty();
    let (input, output) = (std::io::stdin(), std::io::stdout());

    let served = otty_plugin_process::serve(input, output, plugin_engine)?;

    Ok(match served {
        Served::Closed => 0,
        Served::VersionMismatch => VERSION_MISMATCH_EXIT,
    })
}

/// The engine of the plugin process that `setup` asks for: its compiled
/// plugins in the cache folder, its programs and hidden terminals started
/// directly with the environment of the user's login shell `setup.shell`,
/// asked by this binary in the home folder the first time a program
/// starts. The tests of Agents mode run it on threads of their own.
pub fn plugin_engine(setup: &EngineSetup) -> Result<PluginEngine, EngineError> {
    let engine = PluginEngine::new(setup.compiled_folder.clone())?;
    let home =
        std::env::var_os("HOME").map_or_else(std::env::temp_dir, PathBuf::from);
    let login_env = Arc::new(
        LoginEnvironment::new(&setup.shell, &this_binary(), &home)
            .with_otty_zdotdirs(setup.otty_zdotdirs.clone()),
    );
    let terminals =
        DirectTerminals::new(Arc::clone(&login_env), &setup.terminal_folder);

    Ok(engine
        .with_programs(Arc::new(DirectPrograms::new(login_env)))
        .with_terminals(Arc::new(terminals)))
}

/// Asks Linux to kill this process when OTTY, its parent, dies. OTTY may
/// have died already, before the ask: then the parent is another process
/// than the one OTTY named in [`PARENT_PID_VARIABLE`], whatever its id,
/// and this process ends.
#[cfg(target_os = "linux")]
fn die_with_otty() {
    use nix::sys::prctl::set_pdeathsig;
    use nix::sys::signal::Signal;

    if let Err(error) = set_pdeathsig(Signal::SIGKILL) {
        log::warn!("the plugin process can not die with OTTY: {error}");
    }

    let otty = std::env::var(PARENT_PID_VARIABLE)
        .ok()
        .and_then(|pid| pid.parse::<u32>().ok());
    if otty.is_some_and(|otty| otty != std::os::unix::process::parent_id()) {
        std::process::exit(0);
    }
}

/// Other systems have no such ask: the process ends when its stdin
/// closes.
#[cfg(not(target_os = "linux"))]
fn die_with_otty() {}
