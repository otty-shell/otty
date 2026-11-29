//! Test helpers of the plugin adapters: a made-up home folder with the
//! example test plugin of `otty-plugin-host` loaded for it, run by a
//! plugin process on threads of the test.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use otty_plugin_manifest::{Environment, Manifest};
use otty_plugin_process::RunningPlugin;
use otty_plugin_process::fixtures::in_thread_process;

use crate::agent::AgentId;
use crate::profile::Profile;
use crate::testing::{TempDir, at, set_file_time, write_file};

/// A made-up home folder with the files of the example plugin's agent,
/// `~/.example-agent`, and the example test plugin of `otty-plugin-host`,
/// a copy of the plugin template (issue 03), loaded for it from its built
/// copy.
pub(crate) struct TemplateHome {
    home: TempDir,
    cache: TempDir,
}

impl TemplateHome {
    /// The home folder.
    pub(crate) fn home(&self) -> &Path {
        self.home.path()
    }

    /// The default config folder of the made-up agent.
    pub(crate) fn folder(&self) -> PathBuf {
        self.home().join(".example-agent")
    }

    /// A home whose made-up agent holds a key for `dev@example.com` and
    /// wrote its version 1.4.2, with no session yet.
    pub(crate) fn new() -> Self {
        let home = Self {
            home: TempDir::new(),
            cache: TempDir::new(),
        };

        write_file(
            &home.folder().join("auth.json"),
            r#"{"api_key": "ex-made-up-key-0001", "email": "dev@example.com"}"#,
        );
        write_file(
            &home.folder().join("state.json"),
            r#"{"last_version": "1.4.2"}"#,
        );
        home
    }

    /// The default profile of the made-up agent.
    pub(crate) fn profile(&self) -> Profile {
        let agent = AgentId::new("example-agent");

        Profile::default_for(agent, "Example Agent", self.folder())
    }

    /// Writes the session file `name` of `folder` in the home folder with
    /// `lines`, last changed `changed` seconds after the epoch.
    pub(crate) fn write_session(
        &self,
        folder: &str,
        name: &str,
        lines: &[String],
        changed: u64,
    ) {
        let path = self.home().join(folder).join("sessions").join(name);

        write_file(&path, &format!("{}\n", lines.join("\n")));
        set_file_time(&path, at(changed));
    }

    /// The example plugin, loaded by a plugin process of its own for this
    /// home.
    pub(crate) fn plugin(&self) -> Arc<RunningPlugin> {
        self.plugin_with_manifest(&example_manifest())
    }

    /// The example plugin with the manifest `text`, such as
    /// [`example_manifest`] with a `starts` rule changed, loaded by a
    /// plugin process of its own for this home.
    pub(crate) fn plugin_with_manifest(
        &self,
        text: &str,
    ) -> Arc<RunningPlugin> {
        self.plugin_with_vars(text, &[])
    }

    /// The example plugin with the manifest `text` and the variables
    /// `vars` set, loaded by a plugin process of its own for this home.
    pub(crate) fn plugin_with_vars(
        &self,
        text: &str,
        vars: &[(&str, &Path)],
    ) -> Arc<RunningPlugin> {
        let copy = example_copy();
        let manifest = Manifest::parse(text).expect("a valid manifest");
        let wasm = std::fs::read(copy.join("example.wasm")).expect("the .wasm");
        let process = in_thread_process(self.cache.path());

        let env = vars.iter().fold(
            Environment::new(self.home().to_path_buf()),
            |env, (name, value)| {
                env.with_var(name, &value.display().to_string())
            },
        );
        let plugin = process
            .load_wasm(manifest, wasm, &env)
            .expect("the example");
        Arc::new(plugin)
    }
}

/// The built example test plugin of `otty-plugin-host`, as an installed
/// plugin folder holds it.
fn example_copy() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../plugins/host/tests/fixtures/example")
}

/// The manifest of the example test plugin.
pub(crate) fn example_manifest() -> String {
    std::fs::read_to_string(example_copy().join("otty-plugin.toml"))
        .expect("the example's manifest")
}

/// `text` with the first `from` replaced by `to`; `from` must be there.
pub(crate) fn edited(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "the text holds {from:?}");

    text.replacen(from, to, 1)
}
