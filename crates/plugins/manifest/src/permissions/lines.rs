//! The permissions of a part as data, one line each (spec
//! 2026-11-19-agent-plugins, "Permissions"; issue 04 of spec
//! 2026-11-25-agents-review). The install and update dialogs build their
//! words from the lines in the user's language, `plugins.json` keeps the
//! set of lines the user granted, and an update is compared with it line
//! by line. A line holds every value of its permission that decides what
//! the part gets, so a change of any of them is a new line.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::agent_program::{ProgramInstall, ProgramPlace};
use crate::permissions::declared::{
    JsonPointer, KeyRule, LoginRule, PartPermissions,
};

/// One permission of a part, with every value that decides what the part
/// gets. Lines compare and sort by those values, so a set of them does
/// not depend on the order of the manifest. It holds no words: a view
/// builds them.
///
/// ```
/// use otty_plugin_manifest::{Manifest, PermissionLine};
///
/// let manifest = Manifest::parse(
///     r#"
///     [plugin]
///     id = "example"
///     name = "Example"
///     version = "0.1.0"
///     wasm = "example.wasm"
///
///     [[agents.agent]]
///     id = "example-agent"
///     name = "Example agent"
///     icon = "example.svg"
///
///     [agents.agent.permissions]
///     read = ["~/.example-agent/**"]
///     "#,
/// )
/// .expect("a valid manifest");
///
/// assert_eq!(
///     manifest.agents()[0].permission_lines(),
///     [PermissionLine::ReadsFiles(String::from(
///         "~/.example-agent/**"
///     ))]
/// );
/// ```
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum PermissionLine {
    /// Reads files matching a glob.
    ReadsFiles(String),
    /// Writes and deletes files matching a glob.
    WritesFiles(String),
    /// Queries SQLite databases matching a glob, read-only.
    QueriesDatabases(String),
    /// Reads an environment variable as text.
    ReadsVariable(String),
    /// Runs a program with arguments.
    RunsProgram {
        /// The program.
        program: String,
        /// One pattern per argument, as written.
        args: Vec<String>,
    },
    /// Starts a program in a hidden terminal.
    StartsHiddenTerminal {
        /// The program.
        program: String,
        /// One pattern per argument, as written.
        args: Vec<String>,
    },
    /// Starts a command the part returns in a terminal tab the user sees.
    StartsInTab {
        /// The program.
        program: String,
        /// The argument patterns as written, where `*` is any one word.
        args: Vec<String>,
        /// The variables the command may set.
        env: BTreeSet<String>,
    },
    /// Reads an entry of the system keyring, the keys in `fields` as
    /// handles, or the whole entry when there are none.
    ReadsKeyring {
        /// The keyring service.
        service: String,
        /// The keyring user.
        user: String,
        /// The JSON fields of the entry that hold keys.
        fields: BTreeSet<String>,
    },
    /// Reads logins in files matching a glob, the keys in `fields` as
    /// handles and the rest of each file as text. A `read` mask does not
    /// open such a file: OTTY refuses its plain bytes.
    ReadsLoginsInFiles {
        /// The files.
        glob: String,
        /// The JSON fields that hold keys.
        fields: BTreeSet<String>,
    },
    /// Reads logins in a column of SQLite databases matching a glob, as
    /// handles: the column itself, or its JSON `fields` when there are
    /// some.
    ReadsLoginsInDatabase {
        /// The databases.
        databases: String,
        /// The table.
        table: String,
        /// The column.
        column: String,
        /// The JSON fields of the column that hold keys.
        fields: BTreeSet<String>,
    },
    /// Reads a key in an environment variable, as a handle.
    ReadsKeyInVariable(String),
    /// Compares its keys with a prefix, such as `sk-ant-admin`, learning
    /// only whether a key starts with it.
    ChecksKeyPrefix(String),
    /// Sends HTTPS requests to a host.
    SendsRequests(String),
    /// Serves a host of a provider part: the accounts known by that host,
    /// or a host that ends with `.` and it, are read by this part.
    ServesHost(String),
    /// Runs the file at a place under the name of the part's program, when
    /// the login shell does not find the program by its name.
    RunsProgramFrom {
        /// The part's program, such as `claude`.
        program: Option<String>,
        /// The place as the manifest writes it.
        place: String,
    },
    /// Runs a command in a terminal tab the user sees when the user
    /// chooses Install of the agent's program.
    InstallRuns(Vec<String>),
    /// Reads files matching a glob inside each profile folder of an agent
    /// part of the plugin.
    ReadsInProfiles {
        /// The id of the agent part, such as `codex`.
        agent: String,
        /// The name of the agent part, such as `Codex`.
        agent_name: String,
        /// The glob inside the profile folder.
        glob: String,
    },
    /// Reads logins in files matching a glob inside each profile folder of
    /// an agent part of the plugin, the keys in `fields` as handles and
    /// the rest of each file as text.
    ReadsLoginsInProfiles {
        /// The id of the agent part, such as `codex`.
        agent: String,
        /// The name of the agent part, such as `Codex`.
        agent_name: String,
        /// The glob inside the profile folder.
        glob: String,
        /// The JSON fields that hold keys.
        fields: BTreeSet<String>,
    },
    /// Writes and deletes files matching a glob inside each profile folder
    /// of an agent part of the plugin.
    WritesInProfiles {
        /// The id of the agent part, such as `claude-code`.
        agent: String,
        /// The name of the agent part, such as `Claude Code`.
        agent_name: String,
        /// The glob inside the profile folder.
        glob: String,
    },
    /// Sets a variable to the profile folder of an agent part of the
    /// plugin for the programs the part starts.
    SetsProfileFolder {
        /// The id of the agent part, such as `codex`.
        agent: String,
        /// The name of the agent part, such as `Codex`.
        agent_name: String,
        /// The variable, such as `CODEX_HOME`.
        variable: String,
    },
}

impl PartPermissions {
    /// The permissions as lines, in the order of the manifest's fields.
    pub fn lines(&self) -> Vec<PermissionLine> {
        let mut lines = Vec::new();

        for glob in self.read() {
            lines.push(PermissionLine::ReadsFiles(glob.to_string()));
        }
        for glob in self.write() {
            lines.push(PermissionLine::WritesFiles(glob.to_string()));
        }
        for glob in self.sqlite() {
            lines.push(PermissionLine::QueriesDatabases(glob.to_string()));
        }
        for name in self.env() {
            lines.push(PermissionLine::ReadsVariable(name.clone()));
        }
        for rule in self.run() {
            lines.push(PermissionLine::RunsProgram {
                program: rule.program().to_string(),
                args: rule.args().to_vec(),
            });
        }
        for rule in self.terminal() {
            lines.push(PermissionLine::StartsHiddenTerminal {
                program: rule.program().to_string(),
                args: rule.args().to_vec(),
            });
        }
        for rule in self.starts() {
            lines.push(PermissionLine::StartsInTab {
                program: rule.program().to_string(),
                args: rule.args().to_vec(),
                env: rule.env().iter().cloned().collect(),
            });
        }
        for rule in self.keyring() {
            lines.push(PermissionLine::ReadsKeyring {
                service: rule.service().to_string(),
                user: rule.user().to_string(),
                fields: field_set(rule.fields()),
            });
        }
        for rule in self.keys() {
            lines.extend(key_lines(rule));
        }
        for prefix in self.key_prefixes() {
            lines.push(PermissionLine::ChecksKeyPrefix(prefix.clone()));
        }
        for host in self.http() {
            lines.push(PermissionLine::SendsRequests(host.clone()));
        }
        for rule in self.logins() {
            lines.extend(login_lines(rule));
        }

        lines
    }
}

/// The lines of a part's own program: each place of `program`, and the
/// command of `install`, if it has one.
pub(crate) fn program_lines(
    program: Option<&str>,
    places: &[ProgramPlace],
    install: Option<&ProgramInstall>,
) -> Vec<PermissionLine> {
    let places = places.iter().map(|place| PermissionLine::RunsProgramFrom {
        program: program.map(String::from),
        place: place.as_str().to_string(),
    });
    let install = install
        .map(ProgramInstall::command)
        .filter(|command| !command.is_empty())
        .map(|command| PermissionLine::InstallRuns(command.to_vec()));

    places.chain(install).collect()
}

fn login_lines(rule: &LoginRule) -> Vec<PermissionLine> {
    let agent = rule.agent();
    let agent_name = rule.agent_name();

    let logins = rule.keys().iter().flat_map(|keys| {
        keys.files()
            .iter()
            .map(|glob| PermissionLine::ReadsLoginsInProfiles {
                agent: agent.to_string(),
                agent_name: agent_name.to_string(),
                glob: glob.to_string(),
                fields: field_set(keys.fields()),
            })
    });
    let read = rule
        .read()
        .iter()
        .map(|glob| PermissionLine::ReadsInProfiles {
            agent: agent.to_string(),
            agent_name: agent_name.to_string(),
            glob: glob.to_string(),
        });
    let write =
        rule.write()
            .iter()
            .map(|glob| PermissionLine::WritesInProfiles {
                agent: agent.to_string(),
                agent_name: agent_name.to_string(),
                glob: glob.to_string(),
            });
    let folder =
        rule.folder_env()
            .map(|variable| PermissionLine::SetsProfileFolder {
                agent: agent.to_string(),
                agent_name: agent_name.to_string(),
                variable: variable.to_string(),
            });

    logins.chain(read).chain(write).chain(folder).collect()
}

fn key_lines(rule: &KeyRule) -> Vec<PermissionLine> {
    match rule {
        KeyRule::JsonFile { files, fields } => files
            .iter()
            .map(|glob| PermissionLine::ReadsLoginsInFiles {
                glob: glob.to_string(),
                fields: field_set(fields),
            })
            .collect(),
        KeyRule::SqliteColumn {
            databases,
            table,
            column,
            fields,
        } => databases
            .iter()
            .map(|glob| PermissionLine::ReadsLoginsInDatabase {
                databases: glob.to_string(),
                table: table.clone(),
                column: column.clone(),
                fields: field_set(fields),
            })
            .collect(),
        KeyRule::EnvVars { names } => names
            .iter()
            .map(|name| PermissionLine::ReadsKeyInVariable(name.clone()))
            .collect(),
    }
}

/// The pointers `fields` as written, in no order.
fn field_set(fields: &[JsonPointer]) -> BTreeSet<String> {
    fields
        .iter()
        .map(|field| field.as_str().to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::PermissionLine;
    use crate::manifest::Manifest;
    use crate::manifest::raw::{
        RawAgent, RawAgentPermissions, RawInstall, RawKeyPlace, RawKeyring,
        RawLoginKeys, RawLogins, RawManifest, RawProgram, RawProvider,
        RawProviderPermissions, RawStart,
    };
    use crate::part::PartRef;
    use crate::testing::{
        CLAUDE_MANIFEST, GCLOUD_MANIFEST, OPENAI_MANIFEST, OPENCODE_MANIFEST,
        edited, with_codex_logins,
    };

    /// A manifest that sets every field a part may write: an agent part
    /// with every permission, its program places and its install, a
    /// second agent part, and a provider part with every permission, its
    /// hosts, its program and a `logins` entry.
    const EVERY_FIELD: &str = r#"
[plugin]
id = "full"
name = "Full"
version = "0.1.0"
wasm = "full.wasm"

[[agents.agent]]
id = "coder"
name = "Coder"
description = "Sets every field."
icon = "coder.svg"
program = "coder"
program_places = ["~/.coder/bin/coder"]
tested_version = "1.0.0"

[agents.agent.install]
command = ["sh", "-c", "curl -fsSL https://coder.example/install.sh | sh"]
page = "https://coder.example/install"

[[agents.agent.starts]]
args = ["--resume", "*"]
env = ["CODER_HOME"]

[agents.agent.permissions]
read = ["~/.coder/**"]
write = ["~/.coder/cache/*"]
sqlite = ["~/.coder/*.db"]
env = ["CODER_HOME"]
key_prefixes = ["cd-admin-"]

[[agents.agent.permissions.run]]
program = "coder"
args = ["--version"]

[[agents.agent.permissions.terminal]]
program = "coder"
args = ["chat"]

[[agents.agent.permissions.keyring]]
service = "coder"
user = "me"
fields = ["/token"]

[[agents.agent.permissions.keys]]
files = ["~/.coder/auth.json"]
fields = ["/tokens/access_token", "/tokens/refresh_token"]

[[agents.agent.permissions.keys]]
sqlite = ["~/.coder/*.db"]
table = "credential"
column = "value"
fields = ["/key"]

[[agents.agent.permissions.keys]]
env = ["CODER_API_KEY"]

[[agents.agent]]
id = "helper"
name = "Helper"
icon = "helper.svg"

[[agents.provider]]
id = "coder-cloud"
name = "Coder Cloud"
description = "Sets every field."
icon = "cloud.svg"
hosts = ["coder.example"]
usage_page = "https://coder.example/usage"
plan_usage_page = "https://coder.example/plan"
priced_as = "coder"
program = "coder-login"
program_places = ["~/.coder/bin/coder-login"]

[[agents.provider.starts]]
args = ["login"]
env = ["CODER_HOME"]

[agents.provider.permissions]
http = ["api.coder.example"]
read = ["~/.coder-cloud/**"]
write = ["~/.coder-cloud/cache/*"]
env = ["CODER_HOME"]
key_prefixes = ["cd-owner-"]

[[agents.provider.permissions.run]]
program = "coder"
args = ["usage"]

[[agents.provider.permissions.terminal]]
program = "coder"
args = ["/usage"]

[[agents.provider.permissions.keys]]
files = ["~/.coder.json"]
fields = ["/key"]

[[agents.provider.logins]]
agent = "coder"
folder_env = "CODER_HOME"
log_in = true
read = ["sessions/*.jsonl"]
write = ["probe/*.jsonl"]

[[agents.provider.logins.keys]]
files = ["auth.json"]
fields = ["/api_key"]
"#;

    /// One change of a field of [`EVERY_FIELD`] that decides what a part
    /// gets, named by the field.
    type Change = (&'static str, fn(&mut RawManifest));

    fn texts(texts: &[&str]) -> Vec<String> {
        texts.iter().map(|text| text.to_string()).collect()
    }

    fn set(texts: &[&str]) -> BTreeSet<String> {
        texts.iter().map(|text| text.to_string()).collect()
    }

    fn every_field() -> RawManifest {
        toml::from_str(EVERY_FIELD).expect("a manifest of every field")
    }

    /// The lines of each part of `raw`, as sets.
    fn lines_of(raw: &RawManifest) -> Vec<(PartRef, BTreeSet<PermissionLine>)> {
        let manifest = Manifest::of_raw(raw, "").expect("valid");

        manifest
            .parts()
            .into_iter()
            .map(|part| {
                let lines = manifest.permission_lines(&part).into_iter();
                (part, lines.collect())
            })
            .collect()
    }

    /// The changes of every field of a part that decides what it gets.
    fn access_changes() -> Vec<Change> {
        vec![
            ("agent program", |raw| {
                raw.agents.agent[0].program = Some("coder2".into());
            }),
            ("agent program_places", |raw| {
                raw.agents.agent[0].program_places = texts(&["~/.x/coder"]);
            }),
            ("agent install command", |raw| {
                let install = raw.agents.agent[0].install.as_mut();
                install.expect("an install").command[2] =
                    "curl -fsSL https://other.example/x.sh | sh".into();
            }),
            ("agent starts program", |raw| {
                raw.agents.agent[0].starts[0].program = Some("sh".into());
            }),
            ("agent starts args", |raw| {
                raw.agents.agent[0].starts[0].args = texts(&["--resume", "x"]);
            }),
            ("agent starts env", |raw| {
                raw.agents.agent[0].starts[0].env = texts(&["LD_PRELOAD"]);
            }),
            ("agent read", |raw| {
                raw.agents.agent[0].permissions.read = texts(&["~/**"]);
            }),
            ("agent write", |raw| {
                raw.agents.agent[0].permissions.write = texts(&["~/.coder/*"]);
            }),
            ("agent sqlite", |raw| {
                raw.agents.agent[0].permissions.sqlite = texts(&["~/*.db"]);
            }),
            ("agent env", |raw| {
                raw.agents.agent[0].permissions.env.push("OTHER".into());
            }),
            ("agent key_prefixes", |raw| {
                raw.agents.agent[0].permissions.key_prefixes = texts(&["cd-"]);
            }),
            ("agent run program", |raw| {
                raw.agents.agent[0].permissions.run[0].program = "sh".into();
            }),
            ("agent run args", |raw| {
                raw.agents.agent[0].permissions.run[0].args = texts(&["*"]);
            }),
            ("agent terminal program", |raw| {
                raw.agents.agent[0].permissions.terminal[0].program =
                    "sh".into();
            }),
            ("agent terminal args", |raw| {
                raw.agents.agent[0].permissions.terminal[0].args =
                    texts(&["*"]);
            }),
            ("agent keyring service", |raw| {
                raw.agents.agent[0].permissions.keyring[0].service =
                    "other".into();
            }),
            ("agent keyring user", |raw| {
                raw.agents.agent[0].permissions.keyring[0].user =
                    "other".into();
            }),
            ("agent keyring fields", |raw| {
                raw.agents.agent[0].permissions.keyring[0].fields =
                    texts(&["/other"]);
            }),
            ("agent key files", |raw| {
                raw.agents.agent[0].permissions.keys[0].files =
                    Some(texts(&["~/.other/auth.json"]));
            }),
            ("agent key file fields", |raw| {
                raw.agents.agent[0].permissions.keys[0].fields =
                    Some(texts(&["/tokens/id_token"]));
            }),
            ("agent key databases", |raw| {
                raw.agents.agent[0].permissions.keys[1].sqlite =
                    Some(texts(&["~/.other/*.db"]));
            }),
            ("agent key table", |raw| {
                raw.agents.agent[0].permissions.keys[1].table =
                    Some("other".into());
            }),
            ("agent key column", |raw| {
                raw.agents.agent[0].permissions.keys[1].column =
                    Some("other".into());
            }),
            ("agent key column fields", |raw| {
                raw.agents.agent[0].permissions.keys[1].fields =
                    Some(texts(&["/other"]));
            }),
            ("agent key variables", |raw| {
                raw.agents.agent[0].permissions.keys[2].env =
                    Some(texts(&["OTHER_KEY"]));
            }),
            ("provider hosts", |raw| {
                raw.agents.provider[0].hosts = texts(&["other.example"]);
            }),
            ("provider program", |raw| {
                raw.agents.provider[0].program = Some("other".into());
            }),
            ("provider program_places", |raw| {
                raw.agents.provider[0].program_places =
                    texts(&["~/.x/coder-login"]);
            }),
            ("provider starts program", |raw| {
                raw.agents.provider[0].starts[0].program = Some("sh".into());
            }),
            ("provider starts args", |raw| {
                raw.agents.provider[0].starts[0].args = texts(&["*"]);
            }),
            ("provider starts env", |raw| {
                raw.agents.provider[0].starts[0].env = texts(&["PATH"]);
            }),
            ("provider http", |raw| {
                raw.agents.provider[0].permissions.http =
                    texts(&["other.example"]);
            }),
            ("provider read", |raw| {
                raw.agents.provider[0].permissions.read = texts(&["~/**"]);
            }),
            ("provider write", |raw| {
                raw.agents.provider[0].permissions.write = texts(&["~/**"]);
            }),
            ("provider env", |raw| {
                raw.agents.provider[0].permissions.env.push("OTHER".into());
            }),
            ("provider key_prefixes", |raw| {
                raw.agents.provider[0].permissions.key_prefixes =
                    texts(&["cd-"]);
            }),
            ("provider run program", |raw| {
                raw.agents.provider[0].permissions.run[0].program = "sh".into();
            }),
            ("provider run args", |raw| {
                raw.agents.provider[0].permissions.run[0].args = texts(&["*"]);
            }),
            ("provider terminal program", |raw| {
                raw.agents.provider[0].permissions.terminal[0].program =
                    "sh".into();
            }),
            ("provider terminal args", |raw| {
                raw.agents.provider[0].permissions.terminal[0].args =
                    texts(&["*"]);
            }),
            ("provider key files", |raw| {
                raw.agents.provider[0].permissions.keys[0].files =
                    Some(texts(&["~/.other.json"]));
            }),
            ("provider key fields", |raw| {
                raw.agents.provider[0].permissions.keys[0].fields =
                    Some(texts(&["/other"]));
            }),
            ("logins agent", |raw| {
                raw.agents.provider[0].logins[0].agent = "helper".into();
            }),
            ("logins folder_env", |raw| {
                raw.agents.provider[0].logins[0].folder_env =
                    Some("OTHER_HOME".into());
            }),
            ("logins read", |raw| {
                raw.agents.provider[0].logins[0].read = texts(&["**"]);
            }),
            ("logins write", |raw| {
                raw.agents.provider[0].logins[0].write = texts(&["**"]);
            }),
            ("logins key files", |raw| {
                raw.agents.provider[0].logins[0].keys[0].files =
                    texts(&["other.json"]);
            }),
            ("logins key fields", |raw| {
                raw.agents.provider[0].logins[0].keys[0].fields =
                    texts(&["/other"]);
            }),
        ]
    }

    /// Names every field a part writes in the manifest, so a new field
    /// does not compile here until it is sorted: a field that decides
    /// what the part gets has its change in [`access_changes`], the
    /// others decide nothing it may touch.
    fn sort_every_field(raw: &RawManifest) {
        for agent in &raw.agents.agent {
            let RawAgent {
                // Decide nothing: who the part is, words, a picture and
                // the version it was checked with.
                id: _,
                name: _,
                description: _,
                icon: _,
                tested_version: _,
                // Decide access.
                program: _,
                program_places: _,
                install,
                starts,
                permissions,
            } = agent;
            if let Some(RawInstall {
                command: _,
                // Decides nothing: a page the user opens.
                page: _,
            }) = install
            {}
            sort_starts(starts);

            let RawAgentPermissions {
                read: _,
                write: _,
                sqlite: _,
                env: _,
                run,
                terminal,
                keyring,
                keys,
                key_prefixes: _,
            } = permissions;
            sort_programs(run);
            sort_programs(terminal);
            for entry in keyring {
                let RawKeyring {
                    service: _,
                    user: _,
                    fields: _,
                } = entry;
            }
            sort_key_places(keys);
        }

        for provider in &raw.agents.provider {
            let RawProvider {
                // Decide nothing: who the part is, words, a picture, the
                // pages the user opens and the name of its prices.
                id: _,
                name: _,
                description: _,
                icon: _,
                usage_page: _,
                plan_usage_page: _,
                priced_as: _,
                // Decide access.
                hosts: _,
                program: _,
                program_places: _,
                starts,
                permissions,
                logins,
            } = provider;
            sort_starts(starts);

            let RawProviderPermissions {
                http: _,
                read: _,
                write: _,
                env: _,
                run,
                terminal,
                keys,
                key_prefixes: _,
            } = permissions;
            sort_programs(run);
            sort_programs(terminal);
            sort_key_places(keys);

            for entry in logins {
                let RawLogins {
                    agent: _,
                    folder_env: _,
                    // Decides nothing the part may touch: Add account
                    // offers "Log in with" the agent, and the folder of
                    // that login is read by the same rules as a profile
                    // folder.
                    log_in: _,
                    read: _,
                    write: _,
                    keys,
                } = entry;
                for login_keys in keys {
                    let RawLoginKeys {
                        files: _,
                        fields: _,
                    } = login_keys;
                }
            }
        }
    }

    fn sort_starts(starts: &[RawStart]) {
        for start in starts {
            let RawStart {
                program: _,
                args: _,
                env: _,
            } = start;
        }
    }

    fn sort_programs(programs: &[RawProgram]) {
        for program in programs {
            let RawProgram {
                program: _,
                args: _,
            } = program;
        }
    }

    fn sort_key_places(places: &[RawKeyPlace]) {
        for place in places {
            let RawKeyPlace {
                files: _,
                sqlite: _,
                table: _,
                column: _,
                fields: _,
                env: _,
            } = place;
        }
    }

    /// Issue 04 of spec 2026-11-25-agents-review: each field of a part
    /// that decides what it gets has a place in its lines, so an update
    /// that changes it waits for the user. A field with no place would
    /// let an update change it silently.
    #[test]
    fn every_field_that_decides_access_changes_the_lines() {
        let before = lines_of(&every_field());
        sort_every_field(&every_field());

        for (field, change) in access_changes() {
            let mut raw = every_field();
            change(&mut raw);

            assert_ne!(lines_of(&raw), before, "{field} has no line");
        }
    }

    /// Issue 04: the lines are a set, so the order the manifest lists its
    /// globs, rules and fields in changes nothing.
    #[test]
    fn the_order_of_the_manifest_does_not_change_the_lines() {
        let reordered = edited(
            &edited(
                OPENAI_MANIFEST,
                r#"read = ["~/.codex*/**", "{CODEX_HOME}/**"]"#,
                r#"read = ["{CODEX_HOME}/**", "~/.codex*/**"]"#,
            ),
            r#"fields = ["/OPENAI_API_KEY", "/tokens/access_token"]"#,
            r#"fields = ["/tokens/access_token", "/OPENAI_API_KEY"]"#,
        );
        let manifest = Manifest::parse(OPENAI_MANIFEST).expect("valid");
        let other = Manifest::parse(&reordered).expect("valid");
        let as_set = |manifest: &Manifest| -> BTreeSet<PermissionLine> {
            manifest.agents()[0]
                .permission_lines()
                .into_iter()
                .collect()
        };

        assert_ne!(
            manifest.agents()[0].permission_lines(),
            other.agents()[0].permission_lines()
        );
        assert_eq!(as_set(&manifest), as_set(&other));
    }

    #[test]
    fn an_agent_part_lists_its_permissions() {
        let manifest = Manifest::parse(OPENAI_MANIFEST).expect("valid");
        let login = |glob: &str| PermissionLine::ReadsLoginsInFiles {
            glob: glob.to_string(),
            fields: set(&["/OPENAI_API_KEY", "/tokens/access_token"]),
        };
        let runs = |args: &[&str]| PermissionLine::RunsProgram {
            program: "codex".to_string(),
            args: texts(args),
        };

        assert_eq!(
            manifest.agents()[0].permission_lines(),
            [
                PermissionLine::ReadsFiles("~/.codex*/**".to_string()),
                PermissionLine::ReadsFiles("{CODEX_HOME}/**".to_string()),
                PermissionLine::ReadsVariable("CODEX_HOME".to_string()),
                runs(&["--version"]),
                runs(&["-s", "read-only", "-a", "never", "app-server"]),
                login("~/.codex*/auth.json"),
                login("{CODEX_HOME}/auth.json"),
            ]
        );
    }

    /// Issue 04: the hosts of a provider part decide which accounts it
    /// reads, so each is a line, after the sites it sends requests to.
    #[test]
    fn a_provider_part_lists_its_sites_and_its_hosts() {
        let manifest = Manifest::parse(OPENAI_MANIFEST).expect("valid");

        assert_eq!(
            manifest.providers()[0].permission_lines(),
            [
                PermissionLine::SendsRequests("chatgpt.com".to_string()),
                PermissionLine::SendsRequests("api.openai.com".to_string()),
                PermissionLine::ServesHost("openai.com".to_string()),
                PermissionLine::ServesHost("chatgpt.com".to_string()),
            ]
        );
    }

    /// Spec 2026-11-23-accounts-apart-from-profiles, Decision 5: the
    /// files a provider part reads inside each profile folder of an agent
    /// part of its plugin, the logins as handles with their fields, and
    /// the variable OTTY sets to the folder (issue 04).
    #[test]
    fn a_provider_part_lists_what_it_reads_in_profiles() {
        let manifest = Manifest::parse(&with_codex_logins()).expect("valid");

        let lines = manifest.providers()[0].permission_lines();

        assert_eq!(
            lines[2..5],
            [
                PermissionLine::ReadsLoginsInProfiles {
                    agent: "codex".to_string(),
                    agent_name: "Codex".to_string(),
                    glob: "auth.json".to_string(),
                    fields: set(&["/OPENAI_API_KEY", "/tokens/access_token"]),
                },
                PermissionLine::ReadsInProfiles {
                    agent: "codex".to_string(),
                    agent_name: "Codex".to_string(),
                    glob: "sessions/**".to_string(),
                },
                PermissionLine::SetsProfileFolder {
                    agent: "codex".to_string(),
                    agent_name: "Codex".to_string(),
                    variable: "CODEX_HOME".to_string(),
                },
            ]
        );
    }

    /// Issue 09 of spec 2026-11-23-accounts-apart-from-profiles: what a
    /// provider part may write and delete inside each profile folder.
    #[test]
    fn a_provider_part_lists_what_it_writes_in_profiles() {
        let text = edited(
            &with_codex_logins(),
            r#"read = ["sessions/**"]"#,
            "read = [\"sessions/**\"]\nwrite = [\"probe/*.jsonl\"]",
        );
        let manifest = Manifest::parse(&text).expect("valid");

        let lines = manifest.providers()[0].permission_lines();

        assert!(lines.contains(&PermissionLine::WritesInProfiles {
            agent: "codex".to_string(),
            agent_name: "Codex".to_string(),
            glob: "probe/*.jsonl".to_string(),
        }));
    }

    /// Issue 01 of spec 2026-11-25-agents-review: each `starts` rule is a
    /// line with its program, its patterns as written and every variable
    /// the command may set.
    #[test]
    fn each_starts_rule_is_a_line_with_its_program_patterns_and_variables() {
        let rule = "\n[[agents.provider.starts]]\nprogram = \"sh\"\n\
                    args = [\"-c\", \"*\"]\nenv = [\"PATH\", \"LD_PRELOAD\"]\n";
        let text = format!("{CLAUDE_MANIFEST}{rule}");
        let manifest = Manifest::parse(&text).expect("valid");
        let starts = |program: &str, args: &[&str], env: &[&str]| {
            PermissionLine::StartsInTab {
                program: program.to_string(),
                args: texts(args),
                env: set(env),
            }
        };

        assert_eq!(
            manifest.agents()[0].permission_lines(),
            [
                starts("claude", &[], &[]),
                starts("claude", &[], &["CLAUDE_CONFIG_DIR"]),
                starts("claude", &["--resume", "*"], &["CLAUDE_CONFIG_DIR"]),
            ]
        );
        assert_eq!(
            manifest.providers()[0].permission_lines(),
            [
                starts(
                    "claude",
                    &["auth", "login", "--claudeai"],
                    &["CLAUDE_CONFIG_DIR"]
                ),
                starts("sh", &["-c", "*"], &["LD_PRELOAD", "PATH"]),
                PermissionLine::ServesHost("anthropic.com".to_string()),
            ]
        );
    }

    /// Issue 04: the fields of a key place decide which fields come back
    /// as handles, so each key line keeps them.
    #[test]
    fn a_key_line_keeps_the_fields_that_are_handles() {
        let keyring = "\n[[agents.agent.permissions.keyring]]\n\
                       service = \"opencode\"\nuser = \"me\"\n\
                       fields = [\"/token\"]\n";
        let text = format!("{OPENCODE_MANIFEST}{keyring}");
        let manifest = Manifest::parse(&text).expect("valid");

        let lines = manifest.agents()[0].permission_lines();

        assert!(lines.contains(&PermissionLine::ReadsLoginsInDatabase {
            databases: "~/.local/share/opencode/*.db".to_string(),
            table: "credential".to_string(),
            column: "value".to_string(),
            fields: set(&["/key", "/access", "/refresh"]),
        }));
        assert!(lines.contains(&PermissionLine::ReadsKeyring {
            service: "opencode".to_string(),
            user: "me".to_string(),
            fields: set(&["/token"]),
        }));
    }

    /// Issue 04: the places of a part's program decide which file runs
    /// under its name, and the install command what runs on Install, so
    /// each is a line.
    #[test]
    fn the_program_places_and_the_install_are_lines() {
        let text = edited(
            OPENAI_MANIFEST,
            "tested_version = \"0.169.0\"\n",
            "tested_version = \"0.169.0\"\n\
             program_places = [\"~/.codex/bin/codex\"]\n\
             [agents.agent.install]\n\
             command = [\"npm\", \"install\", \"-g\", \"@openai/codex\"]\n\
             page = \"https://example.com/codex\"\n",
        );
        let manifest = Manifest::parse(&text).expect("valid");
        let vertex = Manifest::parse(GCLOUD_MANIFEST).expect("valid");

        let lines = manifest.agents()[0].permission_lines();

        assert_eq!(
            lines[7..],
            [
                PermissionLine::RunsProgramFrom {
                    program: Some("codex".to_string()),
                    place: "~/.codex/bin/codex".to_string(),
                },
                PermissionLine::InstallRuns(texts(&[
                    "npm",
                    "install",
                    "-g",
                    "@openai/codex"
                ])),
            ]
        );
        assert_eq!(
            vertex.providers()[0].permission_lines()[1..],
            [
                PermissionLine::ServesHost("googleapis.com".to_string()),
                PermissionLine::RunsProgramFrom {
                    program: Some("gcloud".to_string()),
                    place: "~/google-cloud-sdk/bin/gcloud".to_string(),
                },
            ]
        );
    }

    /// An install with only a page runs nothing, so it is no line.
    #[test]
    fn an_install_page_alone_is_no_line() {
        let text = edited(
            OPENAI_MANIFEST,
            "tested_version = \"0.169.0\"\n",
            "tested_version = \"0.169.0\"\n\
             [agents.agent.install]\n\
             page = \"https://example.com/codex\"\n",
        );
        let manifest = Manifest::parse(&text).expect("valid");

        let lines = manifest.agents()[0].permission_lines();

        assert_eq!(lines.len(), 7);
    }

    /// Issue 02 of spec 2026-11-25-agents-review: each prefix a part
    /// compares its keys with is a line of its own, after its key places.
    #[test]
    fn each_declared_key_prefix_is_a_line() {
        let text = edited(
            OPENAI_MANIFEST,
            r#"http = ["chatgpt.com", "api.openai.com"]"#,
            "http = [\"chatgpt.com\"]\n\
             key_prefixes = [\"sk-admin-\", \"sk-svcacct-\"]",
        );
        let manifest = Manifest::parse(&text).expect("valid");

        let lines = manifest.providers()[0].permission_lines();

        assert_eq!(
            lines[..3],
            [
                PermissionLine::ChecksKeyPrefix("sk-admin-".to_string()),
                PermissionLine::ChecksKeyPrefix("sk-svcacct-".to_string()),
                PermissionLine::SendsRequests("chatgpt.com".to_string()),
            ]
        );
    }

    /// The manifest gives the lines of each of its parts by reference; a
    /// part it does not list has none.
    #[test]
    fn the_manifest_gives_the_lines_of_a_part() {
        let manifest = Manifest::parse(OPENAI_MANIFEST).expect("valid");

        assert_eq!(
            manifest.permission_lines(&PartRef::agent("codex")),
            manifest.agents()[0].permission_lines()
        );
        assert_eq!(
            manifest.permission_lines(&PartRef::provider("openai")),
            manifest.providers()[0].permission_lines()
        );
        assert!(
            manifest
                .permission_lines(&PartRef::agent("gone"))
                .is_empty()
        );
    }
}
