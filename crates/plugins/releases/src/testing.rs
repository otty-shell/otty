//! Test-only values shared by the tests of this crate: temporary folders
//! with the plugin records kept for them, the built example test plugin of
//! `otty-plugin-host`, a made-up registry behind a mocked [`HttpClient`] and
//! a compiler that accepts every plugin.

use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use mockall::mock;
use otty_plugin_host::PluginEngine;
use otty_plugin_manifest::{
    ContractError, ContractVersion, Environment, ExportedApi, Manifest,
    PartRef, PluginVersion,
};
use otty_plugin_registry::{
    Registry, RegistryPlugin, RegistryVersion, sha256_hex,
};
use otty_plugin_types::{
    InstallError, InstallStep, InstalledPlugin, KeptCatalog, PluginRecords,
    RepositoryUrl,
};

use crate::catalog::catalog_url;
use crate::compiler::{CompilerError, MockPluginCompiler, PluginCompiler};
use crate::http::{HttpBody, HttpError, MockHttpClient, REPORT_EVERY};
use crate::installer::Installer;
use crate::package::MANIFEST_FILE;

/// The built example test plugin of `otty-plugin-host`, as an installed
/// plugin folder holds it: a test plugin based on the plugin template.
const EXAMPLE_FOLDER: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../host/tests/fixtures/example"
);
/// Where the made-up registry keeps the files of its versions.
pub(crate) const DOWNLOAD: &str =
    "https://github.com/otty-shell/plugins/releases/download";
/// The time the tests start at, in seconds since 1970.
const START: u64 = 1_800_000_000;

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

/// What each address of the made-up registry answers.
type Bodies = BTreeMap<String, Result<Vec<u8>, HttpError>>;
/// The steps an installer reported, in order.
pub(crate) type Steps = Arc<Mutex<Vec<InstallStep>>>;

mock! {
    /// The plugin records of the app's state store.
    pub(crate) Records {}

    impl PluginRecords for Records {
        fn load(&self) -> Result<Vec<InstalledPlugin>, InstallError>;
        fn save(&self, plugins: &[InstalledPlugin]) -> Result<(), InstallError>;
        fn last_update_check(&self) -> Result<Option<u64>, InstallError>;
        fn save_last_update_check(&self, seconds: u64) -> Result<(), InstallError>;
        fn kept_catalog(&self) -> Result<Option<KeptCatalog>, InstallError>;
        fn keep_catalog(&self, catalog: &KeptCatalog) -> Result<(), InstallError>;
    }
}

/// The real engine, for the one test that compiles the template plugin;
/// the app compiles in the plugin process.
impl PluginCompiler for PluginEngine {
    fn compile(
        &self,
        manifest: &Manifest,
        wasm: &Path,
    ) -> Result<(), CompilerError> {
        // The check needs no real folder: nothing is called.
        let env = Environment::new(PathBuf::from("/"));

        self.load(manifest.clone(), wasm, &env)
            .map_err(|error| CompilerError::new(error.to_string()))?;

        Ok(())
    }

    fn remove_compiled(&self, wasm_sha256: &str) -> Result<(), CompilerError> {
        PluginEngine::remove_compiled(self, wasm_sha256)
            .map_err(|error| CompilerError::new(error.to_string()))
    }
}

/// What the installers of one test kept, as the app's store keeps it
/// between runs: an installer opened again reads what one saved.
#[derive(Clone, Default)]
pub(crate) struct KeptRecords {
    plugins: Arc<Mutex<Vec<InstalledPlugin>>>,
    last_update_check: Arc<Mutex<Option<u64>>>,
    catalog: Arc<Mutex<Option<KeptCatalog>>>,
}

impl KeptRecords {
    /// The installed plugins kept so far.
    pub(crate) fn plugins(&self) -> Vec<InstalledPlugin> {
        self.plugins
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The catalog kept so far.
    pub(crate) fn catalog(&self) -> Option<KeptCatalog> {
        self.catalog
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// A mock of the records that reads and keeps these.
    pub(crate) fn mock(&self) -> MockRecords {
        let mut records = MockRecords::new();

        let kept = self.clone();
        records.expect_load().returning(move || Ok(kept.plugins()));
        let kept = self.clone();
        records.expect_save().returning(move |plugins| {
            *kept.plugins.lock().unwrap_or_else(PoisonError::into_inner) =
                plugins.to_vec();
            Ok(())
        });
        let kept = self.clone();
        records.expect_last_update_check().returning(move || {
            Ok(*kept
                .last_update_check
                .lock()
                .unwrap_or_else(PoisonError::into_inner))
        });
        let kept = self.clone();
        records
            .expect_save_last_update_check()
            .returning(move |seconds| {
                *kept
                    .last_update_check
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner) = Some(seconds);
                Ok(())
            });
        let kept = self.clone();
        records
            .expect_kept_catalog()
            .returning(move || Ok(kept.catalog()));
        let kept = self.clone();
        records.expect_keep_catalog().returning(move |catalog| {
            *kept.catalog.lock().unwrap_or_else(PoisonError::into_inner) =
                Some(catalog.clone());
            Ok(())
        });

        records
    }
}

/// A folder of its own for one test, removed when dropped, with the plugin
/// records kept for the installers of the test.
pub(crate) struct TempDir {
    path: PathBuf,
    records: KeptRecords,
}

impl TempDir {
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// The plugin records kept for this folder.
    pub(crate) fn kept(&self) -> &KeptRecords {
        &self.records
    }

    pub(crate) fn new() -> Self {
        let number = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let name =
            format!("otty-plugin-releases-{}-{number}", std::process::id());
        let path = std::env::temp_dir().join(name);

        std::fs::create_dir_all(&path).expect("create test dir");

        Self {
            path,
            records: KeptRecords::default(),
        }
    }

    /// The plugin records of an installer in this folder.
    pub(crate) fn records(&self) -> Arc<dyn PluginRecords> {
        Arc::new(self.records.mock())
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// A made-up registry: its catalog at the address OTTY reads it from and
/// the files of each version under [`DOWNLOAD`], shared with every mocked
/// client made from it, so a test can publish a new version between two
/// reads of the catalog.
#[derive(Clone, Default)]
pub(crate) struct FakeRegistry {
    bodies: Arc<Mutex<Bodies>>,
    plugins: Arc<Mutex<BTreeMap<String, RegistryPlugin>>>,
    requested: Arc<Mutex<Vec<String>>>,
}

impl FakeRegistry {
    /// Every address the clients made from it asked for, in order.
    pub(crate) fn requested(&self) -> Vec<String> {
        self.requested
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// The catalog as it is published now.
    pub(crate) fn catalog(&self) -> Registry {
        let plugins =
            self.plugins.lock().unwrap_or_else(PoisonError::into_inner);

        Registry::new(DOWNLOAD, plugins.clone())
    }

    /// The text of the catalog as it is published now.
    pub(crate) fn catalog_text(&self) -> String {
        self.catalog().to_json().expect("the catalog as JSON")
    }

    /// Publishes `versions` as every version of the plugin `id` of the
    /// repository `repo` (`owner/name`), with their files, and the catalog
    /// with it.
    pub(crate) fn publish(
        &self,
        id: &str,
        repo: &str,
        versions: Vec<FakeVersion>,
    ) {
        let repository = format!("https://github.com/{repo}");
        let official = RepositoryUrl::parse(&repository)
            .is_some_and(|url| url.is_official());
        let name = versions.first().map_or_else(
            || String::from("Example"),
            |version| version.name.clone(),
        );

        let mut listed = Vec::new();
        {
            let mut bodies =
                self.bodies.lock().unwrap_or_else(PoisonError::into_inner);
            for version in versions {
                let catalog = Registry::new(DOWNLOAD, BTreeMap::new());
                let number =
                    PluginVersion::parse(&version.version).expect("a version");
                for (name, bytes) in version.served() {
                    let url = catalog.file_url(id, number.semver(), &name);
                    bodies.insert(url, Ok(bytes));
                }
                listed.push(version.listed());
            }
        }
        let plugin = RegistryPlugin::new(
            &name,
            "An example plugin.",
            &repository,
            official,
            listed,
        );

        self.plugins
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id.to_string(), plugin);
        self.serve_catalog(&self.catalog_text());
    }

    /// Takes the plugin `id` out of the catalog.
    pub(crate) fn unlist(&self, id: &str) {
        self.plugins
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id);

        self.serve_catalog(&self.catalog_text());
    }

    /// Serves `text` as the catalog.
    pub(crate) fn serve_catalog(&self, text: &str) {
        let mut bodies =
            self.bodies.lock().unwrap_or_else(PoisonError::into_inner);

        bodies.insert(catalog_url(), Ok(text.as_bytes().to_vec()));
    }

    /// Makes the catalog and every file unreachable, as with no network.
    pub(crate) fn go_offline(&self) {
        let mut bodies =
            self.bodies.lock().unwrap_or_else(PoisonError::into_inner);

        for body in bodies.values_mut() {
            *body = Err(HttpError::Network(String::from("no route")));
        }
        bodies.insert(
            catalog_url(),
            Err(HttpError::Network(String::from("no route"))),
        );
    }

    /// A mocked client that answers from this registry, each body with its
    /// length; unknown addresses are not found.
    pub(crate) fn client(&self) -> MockHttpClient {
        let bodies = Arc::clone(&self.bodies);
        let requested = Arc::clone(&self.requested);
        let mut client = MockHttpClient::new();

        client.expect_get().returning(move |url| {
            requested
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(url.to_string());
            let bodies = bodies.lock().unwrap_or_else(PoisonError::into_inner);
            match bodies.get(url) {
                Some(Ok(body)) => Ok(HttpBody::new(
                    Some(body.len() as u64),
                    Box::new(Cursor::new(body.clone())),
                )),
                Some(Err(error)) => Err(error.clone()),
                None => Err(HttpError::NotFound),
            }
        });

        client
    }
}

/// One made-up version of the registry: its files, the contracts the
/// catalog lists for it, its marks, whether the catalog names its icon,
/// and any file served in other bytes than the catalog's hash says.
pub(crate) struct FakeVersion {
    name: String,
    version: String,
    files: BTreeMap<String, Vec<u8>>,
    contracts: Option<BTreeMap<String, ContractVersion>>,
    yanked: Option<String>,
    blocked: Option<String>,
    names_icon: bool,
    served: BTreeMap<String, Vec<u8>>,
}

impl FakeVersion {
    /// The version `version` of the example plugin.
    pub(crate) fn example(version: &str) -> Self {
        Self {
            name: String::from("Example"),
            version: version.to_string(),
            files: example_files(version),
            contracts: None,
            yanked: None,
            blocked: None,
            names_icon: true,
            served: BTreeMap::new(),
        }
    }

    /// The same version as a catalog written before versions named their
    /// icon lists it: with no `icon`.
    pub(crate) fn without_icon(mut self) -> Self {
        self.names_icon = false;

        self
    }

    /// The same version, the catalog naming the plugin `name`.
    pub(crate) fn named(mut self, name: &str) -> Self {
        self.name = name.to_string();

        self
    }

    /// The same version, yanked for `reason`.
    pub(crate) fn yanked(mut self, reason: &str) -> Self {
        self.yanked = Some(reason.to_string());

        self
    }

    /// The same version, blocked for `reason`.
    pub(crate) fn blocked(mut self, reason: &str) -> Self {
        self.blocked = Some(reason.to_string());

        self
    }

    /// The same version whose `.wasm` exports the `agents.agent` contract
    /// 0.2, which this OTTY does not know, as the catalog lists it.
    pub(crate) fn needs_agent_v2(mut self) -> Self {
        let mut contracts = self.listed_contracts();
        contracts
            .insert(String::from("agents.agent"), ContractVersion::stable(2));
        self.contracts = Some(contracts);

        self.with_file("example.wasm", &wasm_with_agent_v2())
    }

    /// The same version as the catalog lists it with the `agents.agent`
    /// contract at `agent`, such as a beta of v1; nothing of a skipped
    /// version is downloaded, so its `.wasm` stays as it is.
    pub(crate) fn lists_agent_at(mut self, agent: ContractVersion) -> Self {
        let mut contracts = self.listed_contracts();
        contracts.insert(String::from("agents.agent"), agent);
        self.contracts = Some(contracts);

        self
    }

    /// The same version with the file `name` replaced.
    pub(crate) fn with_file(mut self, name: &str, bytes: &[u8]) -> Self {
        self.files.insert(name.to_string(), bytes.to_vec());

        self
    }

    /// The same version without the file `name`.
    pub(crate) fn without_file(mut self, name: &str) -> Self {
        self.files.remove(name);

        self
    }

    /// The same version whose file `name` is served as `bytes`, while the
    /// catalog lists the hash of the file it built.
    pub(crate) fn serving(mut self, name: &str, bytes: &[u8]) -> Self {
        self.served.insert(name.to_string(), bytes.to_vec());

        self
    }

    /// The same version with `from` in its manifest replaced by `to`.
    pub(crate) fn with_manifest_edit(mut self, from: &str, to: &str) -> Self {
        let manifest = self.files.get(MANIFEST_FILE).expect("a manifest");
        let text = String::from_utf8(manifest.clone()).expect("text");
        assert!(text.contains(from), "the manifest holds {from:?}");

        self.files.insert(
            MANIFEST_FILE.to_string(),
            text.replacen(from, to, 1).into_bytes(),
        );

        self
    }

    /// The version as the catalog lists it.
    fn listed(&self) -> RegistryVersion {
        let number = PluginVersion::parse(&self.version).expect("a version");
        let hashes = self
            .files
            .iter()
            .map(|(name, bytes)| (name.clone(), sha256_hex(bytes)))
            .collect();
        let contracts = self
            .contracts
            .clone()
            .unwrap_or_else(|| self.listed_contracts());

        let manifest = self
            .files
            .get(MANIFEST_FILE)
            .and_then(|bytes| Manifest::parse_bytes(bytes).ok());
        let icon = manifest
            .as_ref()
            .and_then(Manifest::icon)
            .filter(|_| self.names_icon);

        RegistryVersion::new(number.semver(), "c0ffee", contracts, hashes)
            .with_icon(icon)
            .with_marks(self.yanked.as_deref(), self.blocked.as_deref())
    }

    /// The contracts its `.wasm` exports, by key; none when it can not be
    /// read.
    fn listed_contracts(&self) -> BTreeMap<String, ContractVersion> {
        let wasm = self.files.get("example.wasm").cloned().unwrap_or_default();

        ExportedApi::of_wasm(&wasm)
            .map(|exported| {
                exported
                    .versions()
                    .iter()
                    .map(|(contract, version)| {
                        (contract.key().to_string(), *version)
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The bytes served for each file.
    fn served(&self) -> BTreeMap<String, Vec<u8>> {
        let mut served = self.files.clone();
        served.extend(self.served.clone());

        served
    }
}

/// Why a plugin whose `.wasm` exports v2 of the `agents.agent` contract is
/// refused.
pub(crate) fn needs_agent_v2_error() -> InstallError {
    InstallError::NeedsNewerOtty {
        contract: String::from("agents.agent"),
        version: ContractVersion::stable(2),
    }
}

/// Why a plugin whose catalog lists only a beta of v1 of the
/// `agents.agent` contract is refused.
pub(crate) fn agent_beta_error() -> InstallError {
    InstallError::UnsupportedContractVersion {
        contract: String::from("agents.agent"),
        version: String::from("v1beta1"),
        supported: ContractVersion::stable(1),
    }
}

/// Why the example plugin with [`agent_only_wasm`] is refused: its
/// provider part `example-cloud` has no contract in the `.wasm`.
pub(crate) fn no_provider_contract_error() -> InstallError {
    let missing =
        ContractError::PartWithoutContract(PartRef::provider("example-cloud"));

    InstallError::Compile(missing.to_string())
}

/// The example's `.wasm` with the agent contract v2 in place of v1: the
/// version is part of each name of the contract's interface, so every
/// name is changed, in bytes of the same length.
pub(crate) fn wasm_with_agent_v2() -> Vec<u8> {
    wasm_with_agent_at(b"otty:agents-agent/agent@2.0.0")
}

/// The example's `.wasm` with the agent contract `0.9.0` in place of v1,
/// a version before the one this OTTY supports.
pub(crate) fn wasm_with_agent_0_9() -> Vec<u8> {
    wasm_with_agent_at(b"otty:agents-agent/agent@0.9.0")
}

/// The example's `.wasm` with every name of the agent contract's v1
/// interface changed to `agent`, a name of the same length.
fn wasm_with_agent_at(agent: &[u8]) -> Vec<u8> {
    let agent_v1 = b"otty:agents-agent/agent@1.0.0";
    let mut bytes = example_wasm();

    let mut start = 0;
    while let Some(found) = bytes[start..]
        .windows(agent_v1.len())
        .position(|window| window == agent_v1)
    {
        let at = start + found;
        bytes[at..at + agent.len()].copy_from_slice(agent);
        start = at + agent.len();
    }

    bytes
}

/// The example's `.wasm` built again: the same component in other bytes,
/// with an empty custom section `rebuilt` at its end.
pub(crate) fn rebuilt_wasm() -> Vec<u8> {
    let mut bytes = example_wasm();

    // Section id 0 (custom), 8 bytes long: the name's length, then the name.
    bytes.extend_from_slice(&[0, 8, 7]);
    bytes.extend_from_slice(b"rebuilt");

    bytes
}

/// The smallest test plugin of `otty-plugin-host`: its `.wasm` exports the
/// agent contract only.
pub(crate) fn agent_only_wasm() -> Vec<u8> {
    std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../host/tests/fixtures/minimal.wasm"
    ))
    .expect("a test plugin")
}

/// The example's `.wasm`.
pub(crate) fn example_wasm() -> Vec<u8> {
    std::fs::read(Path::new(EXAMPLE_FOLDER).join("example.wasm"))
        .expect("the example's .wasm")
}

/// The manifest of the example plugin with the version `version`.
pub(crate) fn template_manifest(version: &str) -> String {
    otty_plugin_types::fixtures::example_manifest(version)
}

/// The files of the example plugin with the version `version`.
pub(crate) fn example_files(version: &str) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    for name in ["example.wasm", "example-agent.svg", "example-cloud.svg"] {
        let bytes = std::fs::read(Path::new(EXAMPLE_FOLDER).join(name))
            .expect("a file");
        files.insert(name.to_string(), bytes);
    }
    files.insert(
        MANIFEST_FILE.to_string(),
        template_manifest(version).into_bytes(),
    );

    files
}

/// Writes `files` into `folder`.
pub(crate) fn write_folder(folder: &Path, files: &BTreeMap<String, Vec<u8>>) {
    std::fs::create_dir_all(folder).expect("a folder");
    for (name, bytes) in files {
        std::fs::write(folder.join(name), bytes).expect("a file");
    }
}

/// Makes a FIFO, a named pipe, at `path` with the system's `mkfifo`.
/// Opening one to read waits for a writer, so a read that opens it hangs.
#[cfg(unix)]
pub(crate) fn make_fifo(path: &Path) {
    let status = std::process::Command::new("mkfifo")
        .arg(path)
        .status()
        .expect("mkfifo runs");

    assert!(status.success(), "mkfifo made {}", path.display());
}

/// A compiler that accepts every plugin and removes any compiled copy.
pub(crate) fn accepting_compiler() -> MockPluginCompiler {
    let mut compiler = MockPluginCompiler::new();
    compiler.expect_compile().returning(|_, _| Ok(()));
    compiler.expect_remove_compiled().returning(|_| Ok(()));

    compiler
}

/// The folder of the installed plugins of an installer inside `folder`.
pub(crate) fn plugins_folder_in(folder: &Path) -> PathBuf {
    folder.join("data/plugins")
}

/// The folder of the kept icons of the catalog inside `folder`.
pub(crate) fn icons_folder_in(folder: &Path) -> PathBuf {
    folder.join("cache/catalog-icons")
}

/// `hours` hours after the start of a test, in seconds since 1970.
pub(crate) fn hours(hours: u64) -> u64 {
    START + hours * 60 * 60
}

/// `hours` hours after the start of a test.
pub(crate) fn at(hours_later: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(hours(hours_later))
}

/// An installer inside `folder`, with its records, that talks to
/// `registry`, compiles with `compiler` and has read the catalog at the
/// start of the test.
pub(crate) fn open_installer(
    folder: &TempDir,
    registry: &FakeRegistry,
    compiler: Box<dyn PluginCompiler>,
) -> Installer {
    let mut installer = Installer::open(
        plugins_folder_in(folder.path()),
        icons_folder_in(folder.path()),
        folder.records(),
        Box::new(registry.client()),
        compiler,
    )
    .expect("an installer");
    installer.refresh_catalog(at(0));

    installer
}

/// An installer inside `folder`, with its records, that talks to
/// `registry`, accepts every plugin and has read the catalog.
pub(crate) fn test_installer(
    folder: &TempDir,
    registry: &FakeRegistry,
) -> Installer {
    open_installer(folder, registry, Box::new(accepting_compiler()))
}

/// A report of steps that keeps each step in the returned list.
pub(crate) fn step_recorder() -> (impl Fn(InstallStep) + Send + 'static, Steps)
{
    let steps = Steps::default();
    let kept = Arc::clone(&steps);

    let report = move |step| {
        kept.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(step);
    };

    (report, steps)
}

/// The steps kept in `steps` so far.
pub(crate) fn recorded(steps: &Steps) -> Vec<InstallStep> {
    steps.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// The steps of the download of the file `name` of `bytes` from the
/// made-up registry: nothing yet, then each 64 KiB that came and the end,
/// of its length.
pub(crate) fn download_steps(name: &str, bytes: &[u8]) -> Vec<InstallStep> {
    let total = bytes.len() as u64;
    let step = |received, total| InstallStep::Downloading {
        name: name.to_string(),
        received,
        total,
    };

    let mut steps = vec![step(0, None)];
    let mut so_far = REPORT_EVERY;
    while so_far < total {
        steps.push(step(so_far, Some(total)));
        so_far += REPORT_EVERY;
    }
    steps.push(step(total, Some(total)));

    steps
}

/// The agent part of the example plugin.
pub(crate) fn agent() -> PartRef {
    PartRef::agent("example-agent")
}

/// The provider part of the example plugin.
pub(crate) fn provider() -> PartRef {
    PartRef::provider("example-cloud")
}

/// The version `version` of the example as another plugin,
/// `example-fork`, with the same parts.
pub(crate) fn fork_version(version: &str) -> FakeVersion {
    FakeVersion::example(version)
        .with_manifest_edit("id = \"example\"", "id = \"example-fork\"")
}

/// `version` with its agent part only, whose `.wasm` exports the agent
/// contract only.
pub(crate) fn agent_only(version: FakeVersion) -> FakeVersion {
    let text = template_manifest("0.1.0");
    let provider_half = text
        .split_once("[[agents.provider]]")
        .expect("a provider")
        .1
        .to_string();

    version
        .with_manifest_edit(&provider_half, "")
        .with_manifest_edit("[[agents.provider]]", "")
        .with_file("example.wasm", &agent_only_wasm())
}

/// Installs the plugin `id` from the catalog `installer` read.
pub(crate) fn install_from_catalog(installer: &mut Installer, id: &str) {
    let plan = installer.find_in_catalog(id).expect("a plan");

    installer.install(&plan).expect("installed");
}

/// Whether the part `part` of the installed plugin `plugin` is on.
pub(crate) fn part_is_on(
    installer: &Installer,
    plugin: &str,
    part: &PartRef,
) -> bool {
    installer
        .plugin(plugin)
        .and_then(|plugin| plugin.part(part))
        .expect("the part")
        .is_on()
}

/// The installed version of the plugin `plugin`.
pub(crate) fn version_of(installer: &Installer, plugin: &str) -> String {
    installer
        .plugin(plugin)
        .expect("installed")
        .version()
        .to_string()
}
