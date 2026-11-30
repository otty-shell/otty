//! Test-only values shared by the tests of this crate: temporary folders
//! with the plugin records kept for them, the built example test plugin of
//! `otty-plugin-host`, a made-up GitHub behind a mocked [`HttpClient`] and a
//! compiler that accepts every plugin.

use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use mockall::mock;
use otty_plugin_host::{ContractError, PluginEngine};
use otty_plugin_manifest::{
    Contract, ContractVersion, Environment, Manifest, PartRef,
};
use otty_plugin_types::{
    InstallError, InstallStep, InstalledPlugin, PluginRecords,
};
use serde_json::json;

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

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

/// What each address of the made-up GitHub answers.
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
}

impl KeptRecords {
    /// The installed plugins kept so far.
    pub(crate) fn plugins(&self) -> Vec<InstalledPlugin> {
        self.plugins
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

/// A made-up GitHub: the bodies of its addresses, shared with every
/// mocked client made from it, so a test can publish a new release
/// between two checks.
#[derive(Clone, Default)]
pub(crate) struct FakeGithub {
    bodies: Arc<Mutex<Bodies>>,
}

impl FakeGithub {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Publishes `releases` as the whole releases list of `repo`
    /// (`owner/name`), with their files.
    pub(crate) fn publish(&self, repo: &str, releases: Vec<FakeRelease>) {
        let mut bodies =
            self.bodies.lock().unwrap_or_else(PoisonError::into_inner);
        let mut list = Vec::new();

        for release in releases {
            let mut assets = Vec::new();
            for (name, bytes) in release.files {
                let url = format!(
                    "https://github.com/{repo}/releases/download/{}/{name}",
                    release.tag
                );
                assets
                    .push(json!({ "name": name, "browser_download_url": url }));
                bodies.insert(url, Ok(bytes));
            }
            list.push(json!({
                "tag_name": release.tag,
                "prerelease": release.prerelease,
                "assets": assets,
            }));
        }

        let api = format!(
            "https://api.github.com/repos/{repo}/releases?per_page=100"
        );
        let body = serde_json::to_vec(&list).expect("JSON");
        bodies.insert(api, Ok(body));
    }

    /// Makes the address `url` answer `error`.
    pub(crate) fn fail(&self, url: &str, error: HttpError) {
        let mut bodies =
            self.bodies.lock().unwrap_or_else(PoisonError::into_inner);

        bodies.insert(url.to_string(), Err(error));
    }

    /// A mocked client that answers from this GitHub, each body with its
    /// length; unknown addresses are not found.
    pub(crate) fn client(&self) -> MockHttpClient {
        let bodies = Arc::clone(&self.bodies);
        let mut client = MockHttpClient::new();

        client.expect_get().returning(move |url| {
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

/// One made-up release: its tag and files.
pub(crate) struct FakeRelease {
    tag: String,
    prerelease: bool,
    files: BTreeMap<String, Vec<u8>>,
}

impl FakeRelease {
    /// A release of the example plugin with the tag `tag` and the
    /// manifest version `version`.
    pub(crate) fn example(tag: &str, version: &str) -> Self {
        Self {
            tag: tag.to_string(),
            prerelease: false,
            files: example_files(version),
        }
    }

    /// The same release, marked a pre-release on GitHub.
    pub(crate) fn marked_prerelease(mut self) -> Self {
        self.prerelease = true;

        self
    }

    /// The same release with the file `name` replaced.
    pub(crate) fn with_file(mut self, name: &str, bytes: &[u8]) -> Self {
        self.files.insert(name.to_string(), bytes.to_vec());

        self
    }

    /// The same release without the file `name`.
    pub(crate) fn without_file(mut self, name: &str) -> Self {
        self.files.remove(name);

        self
    }

    /// The same release with `from` in its manifest replaced by `to`.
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
}

/// The release `release` whose `.wasm` exports the `agents.agent`
/// contract 0.2, which this OTTY does not know.
pub(crate) fn needs_agent_0_2(release: FakeRelease) -> FakeRelease {
    release.with_file("example.wasm", &wasm_with_agent_0_2())
}

/// Why a plugin whose `.wasm` exports the `agents.agent` contract 0.2 is
/// refused.
pub(crate) fn needs_agent_0_2_error() -> InstallError {
    InstallError::NeedsNewerOtty {
        contract: Contract::Agent,
        version: ContractVersion::new(0, 2),
    }
}

/// Why the example plugin with [`agent_only_wasm`] is refused: its
/// provider part `example-cloud` has no contract in the `.wasm`.
pub(crate) fn no_provider_contract_error() -> InstallError {
    let missing =
        ContractError::PartWithoutContract(PartRef::provider("example-cloud"));

    InstallError::Compile(missing.to_string())
}

/// The example's `.wasm` with the agent contract 0.2 in place of 0.1: the
/// version is part of each name of the contract's interface, so every
/// name is changed, in bytes of the same length.
pub(crate) fn wasm_with_agent_0_2() -> Vec<u8> {
    let old = b"otty:agents-agent/agent@0.1.0";
    let new = b"otty:agents-agent/agent@0.2.0";
    let mut bytes = example_wasm();

    let mut start = 0;
    while let Some(found) = bytes[start..]
        .windows(old.len())
        .position(|window| window == old)
    {
        let at = start + found;
        bytes[at..at + new.len()].copy_from_slice(new);
        start = at + new.len();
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

/// The releases list body of `releases`: (tag, pre-release, file names).
pub(crate) fn releases_json(releases: &[(&str, bool, &[&str])]) -> Vec<u8> {
    let list: Vec<_> = releases
        .iter()
        .map(|(tag, prerelease, names)| {
            let assets: Vec<_> = names
                .iter()
                .map(|name| {
                    json!({
                        "name": name,
                        "browser_download_url": format!("https://example.test/{tag}/{name}"),
                    })
                })
                .collect();
            json!({ "tag_name": tag, "prerelease": prerelease, "assets": assets })
        })
        .collect();

    serde_json::to_vec(&list).expect("JSON")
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

/// An installer inside `folder`, with its records, that talks to `github`
/// and accepts every plugin.
pub(crate) fn test_installer(
    folder: &TempDir,
    github: &FakeGithub,
) -> Installer {
    Installer::open(
        plugins_folder_in(folder.path()),
        folder.records(),
        Box::new(github.client()),
        Box::new(accepting_compiler()),
    )
    .expect("an installer")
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
/// made-up GitHub: nothing yet, then each 64 KiB that came and the end,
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
