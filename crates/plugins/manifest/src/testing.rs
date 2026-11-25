//! Test-only values shared by the tests of this crate: the manifests of
//! the spec's plugins and a temporary folder.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The number of the next temporary folder of this test run.
static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

/// A folder under the system temp folder, removed with what it holds
/// when the value goes.
pub(crate) struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn new() -> Self {
        let number = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let name =
            format!("otty-plugin-manifest-{}-{number}", std::process::id());
        let path = std::env::temp_dir().join(name);

        std::fs::create_dir_all(&path).expect("create test dir");

        Self { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// The manifest of the spec's OpenAI plugin: one agent part and one
/// provider part.
pub(crate) const OPENAI_MANIFEST: &str = r#"
[plugin]
id = "openai"
name = "OpenAI"
version = "0.4.0"
description = "Codex sessions, tokens and limits; ChatGPT and OpenAI account numbers."
repository = "https://github.com/otty-shell/otty-plugin-openai"
license = "Apache-2.0"
authors = ["OTTY team"]
wasm = "openai.wasm"

[[agents.agent]]
id = "codex"
name = "Codex"
icon = "codex.svg"
program = "codex"
tested_version = "0.169.0"

[agents.agent.permissions]
read = ["~/.codex*/**", "{CODEX_HOME}/**"]
env = ["CODEX_HOME"]

[[agents.agent.permissions.run]]
program = "codex"
args = ["--version"]

[[agents.agent.permissions.run]]
program = "codex"
args = ["-s", "read-only", "-a", "never", "app-server"]

[[agents.agent.permissions.keys]]
files = ["~/.codex*/auth.json", "{CODEX_HOME}/auth.json"]
fields = ["/OPENAI_API_KEY", "/tokens/access_token"]

[[agents.provider]]
id = "openai"
name = "OpenAI"
icon = "openai.svg"
hosts = ["openai.com", "chatgpt.com"]
usage_page = "https://platform.openai.com/usage"

[agents.provider.permissions]
http = ["chatgpt.com", "api.openai.com"]
"#;

/// The manifest of the spec's OpenCode plugin: one agent part with a
/// database and a key column.
pub(crate) const OPENCODE_MANIFEST: &str = r#"
[plugin]
id = "opencode"
name = "OpenCode"
version = "0.2.0"
wasm = "opencode.wasm"

[[agents.agent]]
id = "opencode"
name = "OpenCode"
icon = "opencode.svg"
program = "opencode"

[agents.agent.permissions]
read = ["~/.local/share/opencode/**", "{XDG_DATA_HOME}/opencode/**"]
sqlite = ["~/.local/share/opencode/*.db", "{XDG_DATA_HOME}/opencode/*.db"]
env = ["XDG_DATA_HOME"]

[[agents.agent.permissions.keys]]
sqlite = ["~/.local/share/opencode/*.db", "{XDG_DATA_HOME}/opencode/*.db"]
table = "credential"
column = "value"
fields = ["/key", "/access", "/refresh"]
"#;

/// The manifest of a plugin like the official Anthropic one, with the
/// `starts` rules of issue 01 of spec 2026-11-25-agents-review: the agent
/// part starts `claude`, in a non-default profile with
/// `CLAUDE_CONFIG_DIR`, and `claude --resume <session>`; the provider part
/// starts the login of Claude Code, a program of its own rule.
pub(crate) const CLAUDE_MANIFEST: &str = r#"
[plugin]
id = "anthropic"
name = "Anthropic"
version = "0.1.0"
wasm = "anthropic.wasm"

[[agents.agent]]
id = "claude-code"
name = "Claude Code"
icon = "claude.svg"
program = "claude"

[[agents.agent.starts]]
args = []

[[agents.agent.starts]]
args = []
env = ["CLAUDE_CONFIG_DIR"]

[[agents.agent.starts]]
args = ["--resume", "*"]
env = ["CLAUDE_CONFIG_DIR"]

[[agents.provider]]
id = "anthropic"
name = "Anthropic"
icon = "anthropic.svg"
hosts = ["anthropic.com"]

[[agents.provider.starts]]
program = "claude"
args = ["auth", "login", "--claudeai"]
env = ["CLAUDE_CONFIG_DIR"]
"#;

/// The manifest of a plugin with one provider part and no agent part,
/// whose login is a program of its own, `gcloud auth login`.
pub(crate) const GCLOUD_MANIFEST: &str = r#"
[plugin]
id = "vertex"
name = "Vertex"
version = "0.1.0"
wasm = "vertex.wasm"

[[agents.provider]]
id = "vertex"
name = "Vertex AI"
icon = "vertex.svg"
hosts = ["googleapis.com"]
program = "gcloud"
program_places = ["~/google-cloud-sdk/bin/gcloud"]

[[agents.provider.starts]]
args = ["auth", "login"]
"#;

/// A `logins` entry of the provider part of [`OPENAI_MANIFEST`]: inside
/// each Codex profile folder it reads `sessions/**`, and the keys of
/// `auth.json` as handles, and points `codex` at the folder with
/// `CODEX_HOME`.
pub(crate) const CODEX_LOGINS: &str = r#"
[[agents.provider.logins]]
agent = "codex"
folder_env = "CODEX_HOME"
read = ["sessions/**"]

[[agents.provider.logins.keys]]
files = ["auth.json"]
fields = ["/OPENAI_API_KEY", "/tokens/access_token"]
"#;

/// [`OPENAI_MANIFEST`] whose provider part reads the logins of Codex
/// profiles, [`CODEX_LOGINS`].
pub(crate) fn with_codex_logins() -> String {
    format!("{OPENAI_MANIFEST}{CODEX_LOGINS}")
}

/// `text` with the first `from` replaced by `to`; `from` must be there.
pub(crate) fn edited(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "the text holds {from:?}");

    text.replacen(from, to, 1)
}
