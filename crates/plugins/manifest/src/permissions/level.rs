//! How far a part reaches (ADR 0001, "Two levels"; issue 10 of spec
//! 2026-11-25-agents-review): Limited or Full access, decided by OTTY from
//! the part's permission lines, never declared by the plugin.

use crate::permissions::lines::PermissionLine;

/// The level of a part. The install, update and Can access dialogs and
/// the part card show it; nothing else decides it.
///
/// ```
/// use otty_plugin_manifest::{AccessLevel, PermissionLine};
///
/// let reads = [PermissionLine::ReadsFiles(String::from("~/.x/**"))];
/// let runs = [PermissionLine::RunsProgram {
///     program: String::from("x"),
///     args: vec![String::from("--version")],
/// }];
///
/// assert_eq!(AccessLevel::of_lines(&reads), AccessLevel::Limited);
/// assert_eq!(AccessLevel::of_lines(&runs), AccessLevel::Full);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessLevel {
    /// It reads declared files and databases, gets keys only as handles
    /// and sends requests only to declared sites: what it may do is what
    /// its lines say.
    Limited,
    /// It runs programs, drives a hidden terminal, starts commands in a
    /// tab or writes outside the folders OTTY gives it, so it can do what
    /// the user can.
    Full,
}

impl AccessLevel {
    /// The level of a part with the permission lines `lines`: Full access
    /// when one of them runs a program, starts a hidden terminal, starts a
    /// command in a tab, or writes files outside the profile and login
    /// folders OTTY gives the part in a call; Limited otherwise.
    pub fn of_lines<'a>(
        lines: impl IntoIterator<Item = &'a PermissionLine>,
    ) -> Self {
        if lines.into_iter().any(gives_full_access) {
            return Self::Full;
        }

        Self::Limited
    }
}

/// Whether `line` alone makes its part Full access. Every kind of line is
/// named, so a new kind does not compile until its level is decided.
fn gives_full_access(line: &PermissionLine) -> bool {
    match line {
        PermissionLine::RunsProgram { .. }
        | PermissionLine::StartsHiddenTerminal { .. }
        | PermissionLine::StartsInTab { .. }
        | PermissionLine::WritesFiles(_) => true,
        // The command of Install runs only when the user chooses Install,
        // in a tab the user sees; a program place only says which file
        // runs under the program's name, which a `run`, `terminal` or
        // `starts` line of the part starts.
        PermissionLine::InstallRuns(_)
        | PermissionLine::RunsProgramFrom { .. }
        // Inside the profile and login folders OTTY gives the part.
        | PermissionLine::WritesInProfiles { .. }
        | PermissionLine::ReadsInProfiles { .. }
        | PermissionLine::ReadsLoginsInProfiles { .. }
        | PermissionLine::SetsProfileFolder { .. }
        | PermissionLine::ReadsFiles(_)
        | PermissionLine::QueriesDatabases(_)
        | PermissionLine::ReadsVariable(_)
        | PermissionLine::ReadsKeyring { .. }
        | PermissionLine::ReadsLoginsInFiles { .. }
        | PermissionLine::ReadsLoginsInDatabase { .. }
        | PermissionLine::ReadsKeyInVariable(_)
        | PermissionLine::ChecksKeyPrefix(_)
        | PermissionLine::SendsRequests(_)
        | PermissionLine::ServesHost(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::AccessLevel;
    use crate::manifest::Manifest;
    use crate::part::PartRef;
    use crate::testing::{
        CLAUDE_MANIFEST, OPENAI_MANIFEST, OPENCODE_MANIFEST, edited,
        with_codex_logins,
    };

    /// A plugin with one agent part `coder` and one provider part `cloud`
    /// that read files, a database, a variable, the keyring, keys in a
    /// file, a database and a variable, compare key prefixes, send
    /// requests, and read, write and point a variable at the profile
    /// folders of `coder`: everything a Limited part may do.
    const LIMITED: &str = r#"
[plugin]
id = "limited"
name = "Limited"
version = "0.1.0"
wasm = "limited.wasm"

[[agents.agent]]
id = "coder"
name = "Coder"
icon = "coder.svg"
program = "coder"
program_places = ["~/.coder/bin/coder"]

[agents.agent.install]
command = ["sh", "-c", "curl -fsSL https://coder.example/install.sh | sh"]

[agents.agent.permissions]
read = ["~/.coder/**"]
sqlite = ["~/.coder/*.db"]
env = ["CODER_HOME"]
key_prefixes = ["cd-admin-"]

[[agents.agent.permissions.keyring]]
service = "coder"
user = "me"

[[agents.agent.permissions.keys]]
files = ["~/.coder/auth.json"]
fields = ["/token"]

[[agents.agent.permissions.keys]]
sqlite = ["~/.coder/*.db"]
table = "credential"
column = "value"

[[agents.agent.permissions.keys]]
env = ["CODER_API_KEY"]

[[agents.provider]]
id = "cloud"
name = "Cloud"
icon = "cloud.svg"
hosts = ["coder.example"]

[agents.provider.permissions]
http = ["api.coder.example"]

[[agents.provider.logins]]
agent = "coder"
folder_env = "CODER_HOME"
read = ["sessions/*.jsonl"]
write = ["probe/*.jsonl"]

[[agents.provider.logins.keys]]
files = ["auth.json"]
fields = ["/key"]
"#;

    fn level(text: &str, part: &PartRef) -> AccessLevel {
        let manifest = Manifest::parse(text).expect("valid");

        AccessLevel::of_lines(&manifest.permission_lines(part))
    }

    fn coder() -> PartRef {
        PartRef::agent("coder")
    }

    fn cloud() -> PartRef {
        PartRef::provider("cloud")
    }

    /// Issue 10 of spec 2026-11-25-agents-review: reading, keys as
    /// handles, sites, key checks, the install command, program places and
    /// what a part does inside the profile folders OTTY gives it keep a
    /// part Limited.
    #[test]
    fn a_part_that_runs_nothing_and_writes_only_in_profiles_is_limited() {
        assert_eq!(level(LIMITED, &coder()), AccessLevel::Limited);
        assert_eq!(level(LIMITED, &cloud()), AccessLevel::Limited);
        assert_eq!(AccessLevel::of_lines(&Vec::new()), AccessLevel::Limited);
    }

    #[test]
    fn a_run_rule_gives_full_access() {
        let text = format!(
            "{LIMITED}\n[[agents.agent.permissions.run]]\n\
             program = \"coder\"\nargs = [\"--version\"]\n"
        );

        assert_eq!(level(&text, &coder()), AccessLevel::Full);
    }

    #[test]
    fn a_hidden_terminal_gives_full_access() {
        let text = format!(
            "{LIMITED}\n[[agents.provider.permissions.terminal]]\n\
             program = \"coder\"\nargs = [\"/usage\"]\n"
        );

        assert_eq!(level(&text, &cloud()), AccessLevel::Full);
        assert_eq!(level(&text, &coder()), AccessLevel::Limited);
    }

    #[test]
    fn a_starts_rule_gives_full_access() {
        assert_eq!(
            level(CLAUDE_MANIFEST, &PartRef::agent("claude-code")),
            AccessLevel::Full
        );
        assert_eq!(
            level(CLAUDE_MANIFEST, &PartRef::provider("anthropic")),
            AccessLevel::Full
        );
    }

    /// A `write` glob starts with `~` or a variable, so it lies outside
    /// the folders OTTY gives the part; `write` of `logins` lies inside.
    #[test]
    fn writing_outside_the_profile_folders_gives_full_access() {
        let home = edited(
            LIMITED,
            "sqlite = [\"~/.coder/*.db\"]",
            "sqlite = [\"~/.coder/*.db\"]\nwrite = [\"~/.coder/cache/*\"]",
        );
        let variable = edited(
            LIMITED,
            "http = [\"api.coder.example\"]",
            "http = [\"api.coder.example\"]\nenv = [\"CODER_HOME\"]\n\
             write = [\"{CODER_HOME}/probe/*\"]",
        );

        assert_eq!(level(&home, &coder()), AccessLevel::Full);
        assert_eq!(level(&variable, &cloud()), AccessLevel::Full);
    }

    /// ADR 0001: the official agent plugins are Full access, and an
    /// OpenCode part that only reads is Limited.
    #[test]
    fn the_official_kinds_of_parts_have_their_levels() {
        assert_eq!(
            level(OPENAI_MANIFEST, &PartRef::agent("codex")),
            AccessLevel::Full
        );
        assert_eq!(
            level(&with_codex_logins(), &PartRef::provider("openai")),
            AccessLevel::Limited
        );
        assert_eq!(
            level(OPENCODE_MANIFEST, &PartRef::agent("opencode")),
            AccessLevel::Limited
        );
    }
}
