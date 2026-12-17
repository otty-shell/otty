//! The plugin process side of the channel: it reads OTTY's requests from
//! its stdin, runs them with the one [`PluginEngine`], and writes the
//! answers and events to its stdout, and nothing else there.
//!
//! The read loop only takes requests off the channel and hands them on,
//! so nothing queues behind a slow one: the loads run one at a time on a
//! loader thread, the calls of the contract on a thread for each batch,
//! and the other requests for a plugin on a thread of their own, each
//! waiting for its own plugin's load only. The process tells OTTY when it
//! begins a request, and OTTY's deadline runs from then. A panic in a
//! host operation fails only its request.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::thread;

use otty_plugin_host::{EngineError, LoadedPlugin, PluginEngine};
use otty_plugin_manifest::{Environment, Manifest};
use serde::Serialize;

use crate::batch_thread::{BatchWork, start_batch};
use crate::frame::{FrameError, read_frame};
use crate::message::{
    BUILD_ID, Bytes, EngineSetup, FromProcess, LoadAnswer, Request, ToProcess,
};
use crate::named_thread::spawn_or_warn;
use crate::outbox::Outbox;
use crate::plugin_slot::PluginSlot;
use crate::price_asks::PriceAsks;
use crate::refusal::Refusal;

/// How [`serve`] ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Served {
    /// OTTY closed the channel.
    Closed,
    /// OTTY is another build than this process, as after an update of
    /// the binary: the process exits with [`VERSION_MISMATCH_EXIT`].
    VersionMismatch,
}

/// The exit code of a plugin process that is another build than the OTTY
/// that started it; OTTY asks the user to restart it and does not count
/// the stop.
pub const VERSION_MISMATCH_EXIT: i32 = 86;

/// One load for the loader thread.
struct LoadWork {
    id: u64,
    number: u64,
    engine: Arc<PluginEngine>,
    manifest: String,
    wasm: Bytes,
    env: Environment,
    slot: Arc<PluginSlot>,
}

/// What the process holds: the engine once OTTY set it up, the plugins
/// by OTTY's numbers and the open batches.
struct Server {
    outbox: Outbox,
    asks: Arc<PriceAsks>,
    loads: Sender<LoadWork>,
    engine: Option<Arc<PluginEngine>>,
    plugins: HashMap<u64, Arc<PluginSlot>>,
    batches: HashMap<u64, Sender<BatchWork>>,
}

impl Server {
    /// Takes the request `id` off the loop and runs it or hands it on.
    fn run(&mut self, id: u64, request: Request) {
        if let Request::PriceAnswer { ask, price } = request {
            self.asks.answer(ask, price);
            return;
        }
        if let Request::EndBatch { batch } = request {
            self.batches.remove(&batch);
            return;
        }
        let Some(engine) = self.engine.clone() else {
            self.outbox.answer(id, Err(Refusal::NoEngine));
            return;
        };

        match request {
            Request::SetKeyringPlugins(plugins) => {
                self.outbox.began(id);
                engine.set_keyring_plugins(plugins);
                self.outbox.answer(id, value_of(&()));
            },
            Request::SetLanguage(tag) => {
                self.outbox.began(id);
                engine.set_language(&tag);
                self.outbox.answer(id, value_of(&()));
            },
            Request::Load {
                plugin,
                manifest,
                wasm,
                env,
            } => self.load(id, plugin, engine, manifest, wasm, env),
            Request::Unload { plugin } => {
                self.plugins.remove(&plugin);
                self.outbox.answer(id, value_of(&()));
            },
            Request::Compile { manifest, wasm } => {
                self.on_thread(id, move || compile(&engine, &manifest, &wasm));
            },
            Request::RemoveCompiled { wasm_sha256 } => {
                self.on_thread(id, move || {
                    engine.remove_compiled(&wasm_sha256).map_err(|error| {
                        Refusal::RemoveCompiled(error.to_string())
                    })
                });
            },
            Request::Call { batch, call } => {
                let Some(slot) = self.plugins.get(&batch.plugin) else {
                    self.refuse_unknown(id, batch.plugin);
                    return;
                };
                let work = BatchWork { id, call };
                let sender =
                    self.batches.entry(batch.id).or_insert_with(|| {
                        start_batch(
                            Arc::clone(slot),
                            &batch,
                            self.outbox.clone(),
                            Arc::clone(&self.asks),
                        )
                    });

                if let Err(lost) = sender.send(work) {
                    self.batches.remove(&batch.id);
                    self.outbox.answer(lost.0.id, Err(Refusal::BatchStopped));
                }
            },
            request => self.run_for_plugin(id, request),
        }
    }

    /// Runs a request for one plugin, such as a listing of its files, on a
    /// thread that waits for the plugin's load.
    fn run_for_plugin(&mut self, id: u64, request: Request) {
        let Some(number) = request.plugin() else {
            self.outbox.answer(id, Err(Refusal::UnknownRequest));
            return;
        };
        let Some(slot) = self.plugins.get(&number).cloned() else {
            self.refuse_unknown(id, number);
            return;
        };

        match request {
            Request::SetProgramPath { program, path, .. } => {
                self.outbox.began(id);
                slot.set_program_path(&program, path);
                self.outbox.answer(id, value_of(&()));
            },
            Request::ProgramToStart { program, .. } => {
                self.for_plugin(id, slot, move |plugin| {
                    plugin.program_to_start(&program)
                });
            },
            Request::ListFiles { glob, .. } => {
                self.for_plugin(id, slot, move |plugin| {
                    plugin.list_files(&glob)
                });
            },
            Request::LanguageChanged { tag, .. } => {
                self.for_plugin(id, slot, move |plugin| {
                    plugin.language_changed(&tag)
                });
            },
            _ => self.outbox.answer(id, Err(Refusal::UnknownRequest)),
        }
    }

    /// Sets the engine up with `make_engine` the first time.
    fn start(
        &mut self,
        id: u64,
        setup: &EngineSetup,
        make_engine: &mut Option<
            impl FnOnce(&EngineSetup) -> Result<PluginEngine, EngineError>,
        >,
    ) {
        self.outbox.began(id);
        let started = match make_engine.take() {
            Some(make_engine) => make_engine(setup)
                .map(|engine| self.engine = Some(Arc::new(engine)))
                .map_err(Refusal::EngineSetup),
            None => Err(Refusal::EngineSetUpAlready),
        };

        self.outbox.answer(id, value_of(&started));
    }

    /// Hands the load of the plugin `number` to the loader thread; the
    /// requests for it wait for its slot.
    fn load(
        &mut self,
        id: u64,
        number: u64,
        engine: Arc<PluginEngine>,
        manifest: String,
        wasm: Bytes,
        env: Environment,
    ) {
        let slot = Arc::new(PluginSlot::default());
        self.plugins.insert(number, Arc::clone(&slot));

        let work = LoadWork {
            id,
            number,
            engine,
            manifest,
            wasm,
            env,
            slot,
        };
        if let Err(lost) = self.loads.send(work) {
            lost.0.slot.finish(Err(Refusal::LoaderStopped));
            self.outbox.answer(id, Err(Refusal::LoaderStopped));
        }
    }

    /// Runs `work` with the plugin of `slot`, once loaded, on a thread of
    /// its own, and answers the request `id` with what it gives.
    fn for_plugin<T: Serialize>(
        &self,
        id: u64,
        slot: Arc<PluginSlot>,
        work: impl FnOnce(&LoadedPlugin) -> T + Send + 'static,
    ) {
        let outbox = self.outbox.clone();

        self.spawn(id, move || match slot.wait() {
            Ok(plugin) => {
                outbox.began(id);
                outbox.answer(id, answered_safely(|| work(&plugin)));
            },
            Err(reason) => outbox.answer(id, Err(reason)),
        });
    }

    /// Runs `work` on a thread of its own and answers the request `id`
    /// with what it gives.
    fn on_thread<T: Serialize>(
        &self,
        id: u64,
        work: impl FnOnce() -> T + Send + 'static,
    ) {
        let outbox = self.outbox.clone();

        self.spawn(id, move || {
            outbox.began(id);
            outbox.answer(id, answered_safely(work));
        });
    }

    /// Runs `work`, the whole of the request `id`, on a thread of its own.
    fn spawn(&self, id: u64, work: impl FnOnce() + Send + 'static) {
        let started = thread::Builder::new()
            .name("otty-plugin-request".to_string())
            .spawn(work);

        if let Err(error) = started {
            let reason = Refusal::NoThread(error.to_string());
            self.outbox.answer(id, Err(reason));
        }
    }

    /// Answers the request `id` that the plugin `number` is not loaded.
    fn refuse_unknown(&self, id: u64, number: u64) {
        self.outbox.answer(id, Err(Refusal::NotLoaded(number)));
    }
}

/// Serves OTTY: reads its requests from `input` and writes the answers
/// and events to `output` until OTTY closes `input`. The engine is made
/// with `make_engine` when OTTY sends how to set it up. It stops early
/// when OTTY is another build; the error is a broken channel.
pub fn serve(
    mut input: impl Read,
    output: impl Write + Send + 'static,
    make_engine: impl FnOnce(&EngineSetup) -> Result<PluginEngine, EngineError>,
) -> Result<Served, FrameError> {
    let outbox = Outbox::new(Box::new(output));
    let mut server = Server {
        loads: start_loader(outbox.clone()),
        outbox,
        asks: Arc::new(PriceAsks::default()),
        engine: None,
        plugins: HashMap::new(),
        batches: HashMap::new(),
    };
    let mut make_engine = Some(make_engine);

    while let Some(value) = read_frame::<serde_json::Value>(&mut input)? {
        // The build is read before the rest of the message, whose shape
        // may be another build's.
        if let Some(build) = start_build(&value)
            && build != BUILD_ID
        {
            server.outbox.send(&FromProcess::Mismatch {
                process_build: BUILD_ID.to_string(),
            });
            return Ok(Served::VersionMismatch);
        }
        let message: ToProcess = serde_json::from_value(value)?;
        if let Request::Start { setup, .. } = &message.request {
            server.start(message.id, setup, &mut make_engine);
            continue;
        }

        server.run(message.id, message.request);
    }

    Ok(Served::Closed)
}

/// The JSON of `value`, or why it has none.
pub(crate) fn value_of<T: Serialize>(
    value: &T,
) -> Result<serde_json::Value, Refusal> {
    serde_json::to_value(value)
        .map_err(|error| Refusal::NotJson(error.to_string()))
}

/// What `work` gives as JSON; a panic in it, such as in a host operation,
/// is the reason of a request that has no answer, and the process goes
/// on.
pub(crate) fn answered_safely<T: Serialize>(
    work: impl FnOnce() -> T,
) -> Result<serde_json::Value, Refusal> {
    caught(work).and_then(|value| value_of(&value))
}

/// What `work` gives, or the text of its panic.
pub(crate) fn caught<T>(work: impl FnOnce() -> T) -> Result<T, Refusal> {
    panic::catch_unwind(AssertUnwindSafe(work))
        .map_err(|panic| Refusal::Panicked(panic_text(panic.as_ref())))
}

/// The build a message names, when it is the start of the process.
fn start_build(message: &serde_json::Value) -> Option<&str> {
    message.get("request")?.get("Start")?.get("build")?.as_str()
}

/// Starts the thread that loads the plugins one at a time, so OTTY knows
/// which plugin was loading when the process died.
fn start_loader(outbox: Outbox) -> Sender<LoadWork> {
    let (loads, works) = mpsc::channel::<LoadWork>();

    spawn_or_warn("otty-plugin-loader", "loads the plugins", move || {
        for work in works {
            outbox.began(work.id);
            let loaded =
                caught(|| load(&work, &outbox)).and_then(|loaded| loaded);
            let answer = loaded
                .as_ref()
                .map(|(_, answer)| *answer)
                .map_err(Clone::clone);
            work.slot.finish(loaded.map(|(plugin, _)| plugin));
            outbox.answer(work.id, value_of(&answer));
        }
    });

    loads
}

/// Loads the plugin of `work`; what it writes to its log goes to OTTY.
fn load(
    work: &LoadWork,
    outbox: &Outbox,
) -> Result<(Arc<LoadedPlugin>, LoadAnswer), Refusal> {
    let manifest =
        Manifest::parse(&work.manifest).map_err(Refusal::Manifest)?;

    let plugin = work
        .engine
        .load_wasm(manifest, &work.wasm.0, &work.env)
        .map_err(Refusal::Load)?;

    let outbox = outbox.clone();
    let number = work.number;
    plugin.log().set_listener(Arc::new(move |written| {
        outbox.send(&FromProcess::Log {
            plugin: number,
            bytes: Bytes(written.to_vec()),
        });
    }));
    let answer = LoadAnswer {
        has_language_receiver: plugin.has_language_receiver(),
    };

    Ok((Arc::new(plugin), answer))
}

/// The text a panic carried, if it carried text.
fn panic_text(panic: &(dyn std::any::Any + Send)) -> String {
    if let Some(text) = panic.downcast_ref::<&str>() {
        return text.to_string();
    }

    panic
        .downcast_ref::<String>()
        .cloned()
        .unwrap_or_else(|| "no message".to_string())
}

/// Checks and compiles the plugin of `manifest` whose `.wasm` is `wasm`,
/// as an install does. The check needs no real folder: nothing is called.
fn compile(
    engine: &PluginEngine,
    manifest: &str,
    wasm: &Path,
) -> Result<(), Refusal> {
    let manifest = Manifest::parse(manifest).map_err(Refusal::Manifest)?;
    let env = Environment::new(PathBuf::from("/"));

    engine
        .load(manifest, wasm, &env)
        .map(|_| ())
        .map_err(Refusal::Load)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use otty_plugin_host::LoadError;
    use otty_plugin_manifest::{ContractError, ManifestError, PartRef};

    use super::*;
    use crate::frame::{read_frame, write_frame};
    use crate::testing::{MINIMAL_MANIFEST, TempDir, host_fixture};

    /// What the server wrote, kept for the test to read.
    #[derive(Clone, Default)]
    struct Written(Arc<Mutex<Vec<u8>>>);

    impl Written {
        fn bytes(&self) -> Vec<u8> {
            self.0.lock().expect("the bytes").clone()
        }
    }

    impl Write for Written {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().expect("the bytes").extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// An OTTY of the protocol before this one, whose messages have
    /// another shape, gets a mismatch before the rest of its message is
    /// read, and the process ends with no engine made.
    #[test]
    fn a_start_of_the_protocol_before_is_a_version_mismatch() {
        let start = serde_json::json!({
            "id": 1,
            "request": {"Start": {
                "build": "protocol-10/0.1.0/abc",
                "setup": "of another shape",
            }},
        });
        let mut input = Vec::new();
        write_frame(&mut input, &start).expect("written");
        let output = Written::default();

        let served = serve(
            input.as_slice(),
            output.clone(),
            |_: &EngineSetup| -> Result<PluginEngine, EngineError> {
                panic!("no engine for another build")
            },
        );

        assert!(matches!(served, Ok(Served::VersionMismatch)), "{served:?}");
        let sent: Option<FromProcess> =
            read_frame(&mut output.bytes().as_slice()).expect("read");
        assert_eq!(
            sent,
            Some(FromProcess::Mismatch {
                process_build: BUILD_ID.to_string(),
            })
        );
    }

    fn engine(cache: &TempDir) -> PluginEngine {
        PluginEngine::new(cache.path().to_path_buf()).expect("an engine")
    }

    #[test]
    fn a_value_is_answered_as_its_json() {
        let answer = answered_safely(|| Some(3_u32));

        assert_eq!(answer, Ok(serde_json::json!(3)));
    }

    /// Issue 01 of spec 2026-11-27-plugins-on-trust: a panic in a host
    /// operation fails its request only; the process answers why and goes
    /// on with the next one.
    #[test]
    fn a_panic_in_a_host_operation_is_the_reason_of_its_request() {
        let answer = answered_safely(|| -> u32 { panic!("a broken table") });
        let next = answered_safely(|| 1_u32);

        assert_eq!(
            answer,
            Err(Refusal::Panicked("a broken table".to_string()))
        );
        assert_eq!(next, Ok(serde_json::json!(1)));
    }

    /// Issue 16 of spec 2026-11-27-agents-review-followups: the manifest's
    /// error crosses as a value, not as its text.
    #[test]
    fn a_refused_manifest_is_its_error() {
        let cache = TempDir::new();

        let compiled = compile(
            &engine(&cache),
            "[plugin]\nid = \"Not Valid\"",
            &host_fixture("minimal"),
        );

        assert!(
            matches!(
                &compiled,
                Err(Refusal::Manifest(ManifestError::Shape(_)))
            ),
            "{compiled:?}"
        );
    }

    #[test]
    fn a_wasm_that_is_not_a_component_is_refused_with_the_load_error() {
        let cache = TempDir::new();
        let wasm = cache.path().join("plugin.wasm");
        std::fs::write(&wasm, b"not a component").expect("written");

        let compiled = compile(&engine(&cache), MINIMAL_MANIFEST, &wasm);

        assert!(
            matches!(&compiled, Err(Refusal::Load(LoadError::Compile(_)))),
            "{compiled:?}"
        );
    }

    #[test]
    fn a_part_the_wasm_does_not_serve_is_refused_with_the_contract_error() {
        let cache = TempDir::new();
        let manifest = format!(
            "{MINIMAL_MANIFEST}\n[[agents.provider]]\nid = \"test-provider\"\n\
             name = \"Test provider\"\nicon = \"test.svg\"\nhosts = \
             [\"api.example.com\"]\n"
        );

        let compiled =
            compile(&engine(&cache), &manifest, &host_fixture("minimal"));

        assert_eq!(
            compiled,
            Err(Refusal::Load(LoadError::Contracts(
                ContractError::PartWithoutContract(PartRef::provider(
                    "test-provider"
                ))
            )))
        );
    }
}
