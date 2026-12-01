//! A plugin process for the tests of the crates that call real plugins,
//! such as `otty-agents-plugins`: the server runs on threads of the
//! test's own process, over pipes, so a test needs no binary to start.
//! Also the health of a paused part, as Plugins mode shows it. Only with
//! the `fixtures` feature.

use std::io::{self, Read, Write};
use std::path::Path;
use std::thread;

use otty_plugin_host::{EngineError, PluginEngine};

use crate::client::{PluginProcess, ProcessCommand};
use crate::message::EngineSetup;
use crate::part_health::{PAUSE_AFTER, PartHealth};
use crate::server::serve;

/// How the server of a test makes its engine from OTTY's setup.
pub type MakeEngine = fn(&EngineSetup) -> Result<PluginEngine, EngineError>;

/// A plugin process on threads of this process, whose compiled plugins
/// are kept in `compiled_folder`; its engine starts no program and no
/// hidden terminal.
///
/// ```
/// let cache = std::env::temp_dir().join("otty-plugin-process-doc");
///
/// let process = otty_plugin_process::fixtures::in_thread_process(&cache);
///
/// process.set_language("ru");
/// ```
pub fn in_thread_process(compiled_folder: &Path) -> PluginProcess {
    let setup = EngineSetup {
        compiled_folder: compiled_folder.to_path_buf(),
        shell: String::from("/bin/sh"),
        terminal_folder: compiled_folder.join("terminal"),
        otty_zdotdirs: Vec::new(),
    };

    in_thread_process_with(setup, |setup| {
        PluginEngine::new(setup.compiled_folder.clone())
    })
}

/// A plugin process on threads of this process, set up with `setup`,
/// whose engine `make_engine` makes, such as one that starts programs
/// through a made-up shell.
pub fn in_thread_process_with(
    setup: EngineSetup,
    make_engine: MakeEngine,
) -> PluginProcess {
    PluginProcess::new(ProcessCommand::in_thread(make_engine), setup)
}

/// The health of a plugin part paused after three failed reads in a row,
/// as Plugins mode shows it with Try again.
///
/// ```
/// use otty_plugin_process::fixtures::paused_health;
///
/// assert!(paused_health().is_paused());
/// ```
pub fn paused_health() -> PartHealth {
    let health = PartHealth::default();
    for _ in 0..PAUSE_AFTER {
        health.failed();
    }

    health
}

/// Starts a server on a thread of its own: where OTTY writes to it and
/// where it reads from it.
pub(crate) fn serve_in_thread(
    make_engine: MakeEngine,
) -> io::Result<(Box<dyn Write + Send>, Box<dyn Read + Send>)> {
    let (requests, to_server) = io::pipe()?;
    let (from_server, answers) = io::pipe()?;

    thread::Builder::new()
        .name("otty-plugin-server".to_string())
        .spawn(move || {
            let served = serve(requests, answers, make_engine);
            if let Err(error) = served {
                log::warn!("the plugin server of the test stopped: {error}");
            }
        })?;

    Ok((Box::new(to_server), Box::new(from_server)))
}
