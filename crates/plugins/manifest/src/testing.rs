//! Test-only values shared by the tests of this crate: the manifests of
//! the spec's plugins.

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
