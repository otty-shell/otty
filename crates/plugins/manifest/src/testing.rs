//! Test-only values shared by the tests of this crate: the manifests of
//! the spec's plugins and the built test plugins of `otty-plugin-host`.

use std::path::{Path, PathBuf};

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

[[agents.provider]]
id = "openai"
name = "OpenAI"
icon = "openai.svg"
hosts = ["openai.com", "chatgpt.com"]
usage_page = "https://platform.openai.com/usage"
"#;

/// The manifest of the spec's OpenCode plugin: one agent part.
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
"#;

/// A `logins` entry of the provider part of [`OPENAI_MANIFEST`]: it reads
/// the logins of Codex profile folders and points `codex` at a folder
/// with `CODEX_HOME`.
pub(crate) const CODEX_LOGINS: &str = r#"
[[agents.provider.logins]]
agent = "codex"
folder_env = "CODEX_HOME"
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

/// The bytes of the built test plugin `name`, such as `minimal`, from the
/// fixtures of `otty-plugin-host`.
pub(crate) fn host_fixture(name: &str) -> Vec<u8> {
    let path = host_fixtures().join(format!("{name}.wasm"));

    std::fs::read(path).expect("a test plugin of otty-plugin-host")
}

/// The bytes of the `.wasm` of the example test plugin of
/// `otty-plugin-host`.
pub(crate) fn host_example_wasm() -> Vec<u8> {
    let path = host_fixtures().join("example/example.wasm");

    std::fs::read(path).expect("the example test plugin")
}

/// `bytes` of a test plugin with the agent contract v2 in place of v1:
/// the version is part of each name of the contract's interface, so every
/// name is changed, in bytes of the same length.
pub(crate) fn with_agent_v2(mut bytes: Vec<u8>) -> Vec<u8> {
    let agent_v1 = b"otty:agents-agent/agent@1.0.0";
    let agent_v2 = b"otty:agents-agent/agent@2.0.0";

    let mut start = 0;
    while let Some(found) = bytes[start..]
        .windows(agent_v1.len())
        .position(|window| window == agent_v1)
    {
        let at = start + found;
        bytes[at..at + agent_v2.len()].copy_from_slice(agent_v2);
        start = at + agent_v2.len();
    }

    bytes
}

/// The folder of the built test plugins of `otty-plugin-host`.
fn host_fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../host/tests/fixtures")
}
