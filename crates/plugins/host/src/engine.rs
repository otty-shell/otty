//! One wasmtime engine for all plugins: the sync API, Cranelift, the
//! component model, epoch interruption with a ticker thread, and the
//! compiled cache. Loading a plugin checks its imports and exports.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::thread;
use std::time::{Duration, Instant};

use otty_plugin_manifest::{Environment, ExportedApi, Manifest};
use wasmtime::component::{HasSelf, Linker};
use wasmtime::{Config, Engine};

use crate::cache::CompiledCache;
use crate::calls::CallState;
use crate::contract::ContractExports;
use crate::engine_error::EngineError;
use crate::imports::refused_imports;
use crate::load_error::LoadError;
use crate::operations::v0_1::Operations;
use crate::outside::Outside;
use crate::plugin::LoadedPlugin;
use crate::programs::StartProgram;
use crate::remove_error::RemoveCompiledError;
use crate::terminal::StartTerminal;

/// How often the epoch moves on: a call's deadline is counted in these
/// ticks (the spike: 1.005 s for a 1 s deadline).
pub(crate) const TICK: Duration = Duration::from_millis(10);

/// The one engine of all plugins, and the ticker thread that moves its
/// epoch on. The thread stops once the engine and every plugin loaded by
/// it are dropped.
pub struct PluginEngine {
    shared: Arc<EngineShared>,
    starters: Starters,
}

impl PluginEngine {
    /// An engine whose compiled plugins are kept in `cache_folder`, such
    /// as `~/.cache/otty/plugins/`. Its plugins reach the network and,
    /// once the user allows it, the system keyring.
    pub fn new(cache_folder: PathBuf) -> Result<Self, EngineError> {
        Self::with_outside(cache_folder, Outside::real())
    }

    /// Lets the parts of the plugins `plugins`, by their ids, read the
    /// keyring entries they declare, in place of the plugins let before,
    /// as the user allowed them in Agents mode. The keyring reads of every
    /// other plugin are refused, and before the first call every read is.
    ///
    /// The allowance is per plugin (issue 07 of spec
    /// 2026-11-25-agents-review): a plugin installed later, also one under
    /// the id of a removed plugin, reads nothing until the user allows it.
    pub fn set_keyring_plugins(&self, plugins: Vec<String>) {
        self.shared.outside.set_keyring_plugins(plugins);
    }

    /// Tells the plugins that OTTY's interface shows the language `tag`,
    /// such as `ru`, from now on: `env.language` gives it at their next
    /// call, without loading them again. English until the app names one.
    /// The plugins that export the language receiver are told with
    /// [`LoadedPlugin::language_changed`].
    pub fn set_language(&self, tag: &str) {
        self.shared.outside.set_language(tag);
    }

    /// An engine whose plugins reach the network and the keyring through
    /// `outside`, such as mocks in tests.
    pub(crate) fn with_outside(
        cache_folder: PathBuf,
        outside: Outside,
    ) -> Result<Self, EngineError> {
        let mut config = Config::new();
        config.epoch_interruption(true);
        // On macOS wasmtime catches the faults of a plugin by default on a
        // thread of its own that waits on a Mach port, and it aborts the
        // whole process when a signal handler interrupts that wait. The
        // plugin process starts hidden terminals, and otty-pty's SIGCHLD
        // handler may run on any thread, so the faults are caught with
        // signal handlers instead, as on Linux.
        config.macos_use_mach_ports(false);
        let engine = Engine::new(&config)
            .map_err(|error| EngineError::Setup(error.to_string()))?;

        let mut linker = Linker::new(&engine);
        wasmtime_wasi::p2::add_to_linker_sync(&mut linker)
            .map_err(|error| EngineError::Setup(error.to_string()))?;
        Operations::add_to_linker::<CallState, HasSelf<CallState>>(
            &mut linker,
            |state| state,
        )
        .map_err(|error| EngineError::Setup(error.to_string()))?;
        crate::agents::agent::add_types_to_linker(&mut linker)
            .map_err(|error| EngineError::Setup(error.to_string()))?;

        let shared = Arc::new(EngineShared {
            engine,
            linker,
            cache: CompiledCache::new(cache_folder),
            outside: Arc::new(outside),
        });
        start_ticker(Arc::downgrade(&shared))?;

        Ok(Self {
            shared,
            starters: Starters::default(),
        })
    }

    /// The same engine whose plugins run programs with `programs`, the
    /// app's way of starting them. Without it every program is refused.
    pub fn with_programs(mut self, programs: Arc<dyn StartProgram>) -> Self {
        self.starters.programs = Some(programs);
        self
    }

    /// The same engine whose plugins start hidden terminals with
    /// `terminals`, the app's way of starting them. Without it every
    /// hidden terminal is refused.
    pub fn with_terminals(mut self, terminals: Arc<dyn StartTerminal>) -> Self {
        self.starters.terminals = Some(terminals);
        self
    }

    /// The plugin of `manifest` whose component is the file `wasm`, its
    /// parts seeing the home folder and the variables of `env`. The
    /// component comes from the
    /// cache when it was compiled before; it is refused when it imports
    /// what OTTY does not give, or when the contracts it exports do not
    /// fit the manifest's parts or need a newer OTTY.
    pub fn load(
        &self,
        manifest: Manifest,
        wasm: &Path,
        env: &Environment,
    ) -> Result<LoadedPlugin, LoadError> {
        let bytes = std::fs::read(wasm)
            .map_err(|error| LoadError::Read(error.to_string()))?;

        self.load_wasm(manifest, &bytes, env)
    }

    /// The plugin of `manifest` whose component is `wasm`, the bytes of
    /// its `.wasm`, as [`PluginEngine::load`] loads a file. The app reads
    /// the `.wasm` once, checks it against the hash it recorded at install
    /// and loads these very bytes, so the file can not change between the
    /// check and the load.
    pub fn load_wasm(
        &self,
        manifest: Manifest,
        wasm: &[u8],
        env: &Environment,
    ) -> Result<LoadedPlugin, LoadError> {
        let (component, load_kind) = self
            .shared
            .cache
            .load(&self.shared.engine, wasm)
            .map_err(|error| LoadError::Compile(error.to_string()))?;

        let engine = &self.shared.engine;
        let component_type = component.component_type();
        let refused = refused_imports(
            component_type.imports(engine).map(|(name, _)| name),
        );
        if !refused.is_empty() {
            return Err(LoadError::RefusedImports(refused));
        }

        let exported = ExportedApi::of_exports(
            component_type.exports(engine).map(|(name, _)| name),
        )?;
        exported.check(&manifest)?;

        let instance_pre = self
            .shared
            .linker
            .instantiate_pre(&component)
            .map_err(|error| LoadError::Link(error.to_string()))?;
        let exports = ContractExports::of_exported(&exported, &instance_pre)?;

        LoadedPlugin::new(
            Arc::clone(&self.shared),
            manifest,
            instance_pre,
            exports,
            load_kind,
            env,
            self.starters.clone(),
        )
        .map_err(|error| LoadError::Log(error.to_string()))
    }

    /// Removes the compiled copy of the `.wasm` whose SHA-256 is
    /// `wasm_sha256` (lowercase hex) from the cache, as removing or
    /// updating a plugin does. A copy that is not there is not an error.
    pub fn remove_compiled(
        &self,
        wasm_sha256: &str,
    ) -> Result<(), RemoveCompiledError> {
        self.shared.cache.remove(&self.shared.engine, wasm_sha256)
    }
}

/// What the engine and the plugins it loaded share.
pub(crate) struct EngineShared {
    engine: Engine,
    linker: Linker<CallState>,
    cache: CompiledCache,
    outside: Arc<Outside>,
}

impl EngineShared {
    pub(crate) fn engine(&self) -> &Engine {
        &self.engine
    }

    pub(crate) fn outside(&self) -> &Arc<Outside> {
        &self.outside
    }
}

/// What the app gives the host to start programs and hidden terminals
/// with; the plugins of an engine without them start none.
#[derive(Clone, Default)]
pub(crate) struct Starters {
    programs: Option<Arc<dyn StartProgram>>,
    terminals: Option<Arc<dyn StartTerminal>>,
}

impl Starters {
    /// How programs are started, if the app gave a way.
    pub(crate) fn programs(&self) -> Option<Arc<dyn StartProgram>> {
        self.programs.clone()
    }

    /// How hidden terminals are started, if the app gave a way.
    pub(crate) fn terminals(&self) -> Option<Arc<dyn StartTerminal>> {
        self.terminals.clone()
    }
}

/// Starts the thread that moves the epoch on by one for every [`TICK`] of
/// the clock while the engine or one of its plugins lives. A sleep may
/// last much longer than a tick on a busy machine, so after each wake the
/// thread catches up with the clock instead of counting its wakes.
fn start_ticker(shared: Weak<EngineShared>) -> Result<(), EngineError> {
    thread::Builder::new()
        .name("otty-plugin-epoch".to_string())
        .spawn(move || {
            let started = Instant::now();
            let mut moved = 0;

            while let Some(shared) = shared.upgrade() {
                let behind = ticks_behind(started.elapsed(), moved);
                for _ in 0..behind {
                    shared.engine.increment_epoch();
                }
                moved += behind;
                drop(shared);

                thread::sleep(TICK);
            }
        })
        .map(|_| ())
        .map_err(|error| EngineError::Ticker(error.to_string()))
}

/// How many ticks the epoch is behind the clock: whole [`TICK`]s in
/// `elapsed` since the ticker started, less the `moved` ones.
fn ticks_behind(elapsed: Duration, moved: u64) -> u64 {
    let due = elapsed.as_nanos() / TICK.as_nanos();

    u64::try_from(due).unwrap_or(u64::MAX).saturating_sub(moved)
}

#[cfg(test)]
mod tests {
    use otty_plugin_manifest::{ContractError, PartRef};

    use super::*;
    use crate::cache::LoadKind;
    use crate::testing::{
        TEST_PLUGIN_MANIFEST, TempDir, fixture, fixture_with_agent_0_2,
        load_fixture, test_env,
    };

    fn load(
        engine: &PluginEngine,
        manifest: &str,
        name: &str,
    ) -> Result<LoadedPlugin, LoadError> {
        let manifest = Manifest::parse(manifest).expect("valid");

        engine.load(manifest, &fixture(name), &test_env())
    }

    #[test]
    fn a_minimal_plugin_loads_and_its_second_load_comes_from_the_cache() {
        let cache = TempDir::new();
        let engine =
            PluginEngine::new(cache.path().to_path_buf()).expect("engine");

        let first = load_fixture(&engine, "minimal");
        let second = load_fixture(&engine, "minimal");

        assert_eq!(first.load_kind(), LoadKind::Compiled);
        assert_eq!(second.load_kind(), LoadKind::Cached);
        assert_eq!(second.manifest().plugin().id(), "test-plugin");
    }

    /// Issue 23 of spec 2026-11-25-agents-review: the app reads the
    /// `.wasm` once, checks its hash and loads the plugin from those
    /// bytes, so the file is not read a second time; the second load of
    /// the same bytes comes from the cache.
    #[test]
    fn a_plugin_loads_from_the_bytes_of_its_wasm() {
        let cache = TempDir::new();
        let engine =
            PluginEngine::new(cache.path().to_path_buf()).expect("engine");
        let bytes = std::fs::read(fixture("minimal")).expect("the .wasm");
        let manifest = || Manifest::parse(TEST_PLUGIN_MANIFEST).expect("valid");

        let first = engine
            .load_wasm(manifest(), &bytes, &test_env())
            .expect("loaded");
        let second = engine
            .load_wasm(manifest(), &bytes, &test_env())
            .expect("loaded again");

        assert_eq!(first.manifest().plugin().id(), "test-plugin");
        assert_eq!(first.load_kind(), LoadKind::Compiled);
        assert_eq!(second.load_kind(), LoadKind::Cached);
    }

    #[test]
    fn a_plugin_that_imports_the_filesystem_is_refused_by_name() {
        let cache = TempDir::new();
        let engine =
            PluginEngine::new(cache.path().to_path_buf()).expect("engine");

        let error = load(&engine, TEST_PLUGIN_MANIFEST, "read-files")
            .err()
            .expect("refused");

        let LoadError::RefusedImports(refused) = &error else {
            panic!("refused for its imports: {error}");
        };
        assert!(
            refused
                .iter()
                .any(|name| name.starts_with("wasi:filesystem/")),
            "{refused:?}"
        );
        assert!(error.to_string().contains("wasi:filesystem/"));
    }

    /// Issue 15 of spec 2026-11-23-accounts-apart-from-profiles: the
    /// manifest names no contract, so a part whose contract the `.wasm`
    /// does not export refuses the plugin.
    #[test]
    fn a_part_whose_contract_the_wasm_does_not_export_is_refused() {
        let cache = TempDir::new();
        let engine =
            PluginEngine::new(cache.path().to_path_buf()).expect("engine");
        let with_provider = format!(
            "{TEST_PLUGIN_MANIFEST}\n[[agents.provider]]\nid = \
             \"test-provider\"\nname = \"Test provider\"\nicon = \
             \"test.svg\"\nhosts = [\"example.com\"]\n"
        );

        let error = load(&engine, &with_provider, "minimal")
            .err()
            .expect("refused");

        assert_eq!(
            error,
            LoadError::Contracts(ContractError::PartWithoutContract(
                PartRef::provider("test-provider")
            ))
        );
    }

    #[test]
    fn a_wasm_that_exports_an_unknown_contract_version_needs_a_newer_otty() {
        let cache = TempDir::new();
        let engine =
            PluginEngine::new(cache.path().to_path_buf()).expect("engine");
        let wasm = fixture_with_agent_0_2("minimal", cache.path());
        let manifest = Manifest::parse(TEST_PLUGIN_MANIFEST).expect("valid");

        let error = engine
            .load(manifest, &wasm, &test_env())
            .err()
            .expect("refused");

        assert_eq!(
            error.to_string(),
            "Needs a newer OTTY (agents.agent contract 0.2)"
        );
    }

    #[test]
    fn a_file_that_is_not_a_component_is_refused() {
        let cache = TempDir::new();
        let engine =
            PluginEngine::new(cache.path().to_path_buf()).expect("engine");
        let wasm = cache.path().join("broken.wasm");
        std::fs::write(&wasm, b"not wasm").expect("write");
        let manifest = Manifest::parse(TEST_PLUGIN_MANIFEST).expect("valid");

        let error = engine
            .load(manifest, &wasm, &test_env())
            .err()
            .expect("refused");

        assert!(matches!(error, LoadError::Compile(_)));
    }

    /// A busy macOS runner wakes the ticker every ~45 ms instead of every
    /// 10 ms; the epoch still follows the clock, so a 2 s deadline is not
    /// stretched to 9 s.
    #[test]
    fn the_ticker_catches_up_with_the_clock_after_a_late_wake() {
        assert_eq!(ticks_behind(Duration::ZERO, 0), 0);
        assert_eq!(ticks_behind(Duration::from_millis(10), 0), 1);
        assert_eq!(ticks_behind(Duration::from_millis(45), 0), 4);
        assert_eq!(ticks_behind(Duration::from_millis(95), 4), 5);
        assert_eq!(ticks_behind(Duration::from_millis(45), 4), 0);
        assert_eq!(ticks_behind(Duration::from_millis(5), 4), 0);
    }
}
