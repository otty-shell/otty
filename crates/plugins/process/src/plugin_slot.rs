//! One plugin as the plugin process holds it: loading, loaded, or refused.
//! A load runs off the read loop, so nothing queues behind it; a request
//! for the plugin waits for its own load only. The program paths OTTY
//! sends while it loads are kept and set once it loaded, in their order.

use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, PoisonError};

use otty_plugin_host::LoadedPlugin;
use otty_plugin_types::Refusal;

/// What the load of a plugin gave, once it finished.
type Loaded = Result<Arc<LoadedPlugin>, Refusal>;

/// One plugin of the process and the requests that wait for its load.
#[derive(Default)]
pub(crate) struct PluginSlot {
    state: Mutex<SlotState>,
    ready: Condvar,
}

impl PluginSlot {
    /// The plugin once its load finished, waiting for it; the reason when
    /// it was not loaded.
    pub(crate) fn wait(&self) -> Loaded {
        let mut state =
            self.state.lock().unwrap_or_else(PoisonError::into_inner);

        loop {
            if let Some(loaded) = &state.loaded {
                return loaded.clone();
            }
            state = self
                .ready
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// The load finished with `loaded`: the program paths sent meanwhile
    /// are set, and the waiting requests go on.
    pub(crate) fn finish(&self, loaded: Loaded) {
        let mut state =
            self.state.lock().unwrap_or_else(PoisonError::into_inner);

        if let Ok(plugin) = &loaded {
            for (program, path) in state.program_paths.drain(..) {
                plugin.set_program_path(&program, path);
            }
        }
        state.loaded = Some(loaded);
        self.ready.notify_all();
    }

    /// The program `program` starts from `path`: now if the plugin is
    /// loaded, else once it is.
    pub(crate) fn set_program_path(
        &self,
        program: &str,
        path: Option<PathBuf>,
    ) {
        let mut state =
            self.state.lock().unwrap_or_else(PoisonError::into_inner);

        match &state.loaded {
            Some(Ok(plugin)) => plugin.set_program_path(program, path),
            Some(Err(_)) => {},
            None => state.program_paths.push((program.to_string(), path)),
        }
    }
}

/// The load of a slot and the program paths that wait for it.
#[derive(Default)]
struct SlotState {
    loaded: Option<Loaded>,
    program_paths: Vec<(String, Option<PathBuf>)>,
}

#[cfg(test)]
mod tests {
    use std::thread;
    use std::time::Duration;

    use otty_plugin_types::LoadError;

    use super::*;

    #[test]
    fn a_request_waits_for_the_load_and_gets_its_reason() {
        let slot = Arc::new(PluginSlot::default());
        let waiting = Arc::clone(&slot);

        let request = thread::spawn(move || waiting.wait().err());
        thread::sleep(Duration::from_millis(50));
        slot.finish(Err(Refusal::Load(LoadError::Compile(
            "not a component".to_string(),
        ))));

        assert_eq!(
            request.join().expect("the request"),
            Some(Refusal::Load(LoadError::Compile(
                "not a component".to_string()
            )))
        );
    }
}
