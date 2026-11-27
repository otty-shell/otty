//! The plugin process of the OTTY app, `otty --plugin-host` (ADR 0002,
//! point 3): [`run`] serves OTTY over this process's stdin and stdout with
//! the one plugin engine, whose plugins start their programs and hidden
//! terminals through the user's login shell.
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
mod plugin_programs;
#[cfg(test)]
mod testing;

use std::sync::Arc;

use otty_plugin_host::{EngineError, PluginEngine};
#[cfg(target_os = "linux")]
use otty_plugin_process::PARENT_PID_VARIABLE;
use otty_plugin_process::{EngineSetup, Served, VERSION_MISMATCH_EXIT};

use crate::agent_program::LoginShellPrograms;
use crate::hidden_terminal::LoginShellTerminals;

/// The argument that starts OTTY's binary as the plugin process.
pub const PLUGIN_HOST_FLAG: &str = "--plugin-host";

/// Serves OTTY until it closes this process's stdin, and gives the exit
/// code of the process: 0, or [`VERSION_MISMATCH_EXIT`] when OTTY is
/// another build. The error is a broken channel, in plain words.
///
/// ```no_run
/// match otty_app_plugin_host::run() {
///     Ok(code) => std::process::exit(code),
///     Err(reason) => eprintln!("the plugin process stopped: {reason}"),
/// }
/// ```
pub fn run() -> Result<i32, String> {
    die_with_otty();
    let (input, output) = (std::io::stdin(), std::io::stdout());

    let served = otty_plugin_process::serve(input, output, plugin_engine)
        .map_err(|error| error.to_string())?;

    Ok(match served {
        Served::Closed => 0,
        Served::VersionMismatch => VERSION_MISMATCH_EXIT,
    })
}

/// The engine of the plugin process that `setup` asks for: its compiled
/// plugins in the cache folder, its programs and hidden terminals started
/// through the user's login shell. The tests of Agents mode run it on
/// threads of their own.
pub fn plugin_engine(setup: &EngineSetup) -> Result<PluginEngine, EngineError> {
    let engine = PluginEngine::new(setup.compiled_folder.clone())?;
    let terminals =
        LoginShellTerminals::new(&setup.shell, &setup.terminal_folder);

    Ok(engine
        .with_programs(Arc::new(LoginShellPrograms::new(&setup.shell)))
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
