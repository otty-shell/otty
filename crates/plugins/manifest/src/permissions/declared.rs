//! The permissions one part declares in the manifest, checked but not yet
//! made concrete for this computer.

use std::fmt;
use std::net::Ipv6Addr;

use globset::Glob;

use crate::manifest::raw::{
    RawAgentPermissions, RawKeyPlace, RawKeyring, RawLoginKeys, RawLogins,
    RawProgram, RawProviderPermissions,
};
use crate::manifest::{AgentPart, ManifestError};
use crate::part::PartRef;
use crate::path_glob::{FolderGlob, PathGlob, is_variable_name};
use crate::permissions::starts::StartRule;

/// What one part of a plugin declares it may do (spec
/// 2026-11-19-agent-plugins, "Permissions"). Only the part itself gets
/// these while one of its functions runs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartPermissions {
    read: Vec<PathGlob>,
    write: Vec<PathGlob>,
    sqlite: Vec<PathGlob>,
    env: Vec<String>,
    run: Vec<ProgramRule>,
    terminal: Vec<ProgramRule>,
    keyring: Vec<KeyringRule>,
    keys: Vec<KeyRule>,
    key_prefixes: Vec<String>,
    http: Vec<String>,
    logins: Vec<LoginRule>,
    starts: Vec<StartRule>,
}

impl PartPermissions {
    /// The files the part reads.
    pub fn read(&self) -> &[PathGlob] {
        &self.read
    }

    /// The files the part writes or deletes.
    pub fn write(&self) -> &[PathGlob] {
        &self.write
    }

    /// The SQLite databases the part queries, read-only.
    pub fn sqlite(&self) -> &[PathGlob] {
        &self.sqlite
    }

    /// The environment variables the part reads as text and starts its
    /// globs with.
    pub fn env(&self) -> &[String] {
        &self.env
    }

    /// The programs the part runs, with their arguments.
    pub fn run(&self) -> &[ProgramRule] {
        &self.run
    }

    /// The programs the part starts in a hidden terminal.
    pub fn terminal(&self) -> &[ProgramRule] {
        &self.terminal
    }

    /// The system keyring entries the part reads, keys as handles.
    pub fn keyring(&self) -> &[KeyringRule] {
        &self.keyring
    }

    /// Where the part's keys are: readable only as key handles.
    pub fn keys(&self) -> &[KeyRule] {
        &self.keys
    }

    /// The texts the part may compare its keys with, such as
    /// `sk-ant-admin`: one list for every key it gets, from files, the
    /// keyring, variables or the user (issue 02 of spec
    /// 2026-11-25-agents-review). `key.has-prefix` refuses any other text,
    /// so a plugin can not spell a key out by guessing it.
    pub fn key_prefixes(&self) -> &[String] {
        &self.key_prefixes
    }

    /// The hosts the part sends HTTPS requests to.
    pub fn http(&self) -> &[String] {
        &self.http
    }

    /// What a provider part reads inside the profile folders of agent
    /// parts of its plugin, during a call that gives it those folders.
    pub fn logins(&self) -> &[LoginRule] {
        &self.logins
    }

    /// The commands the part may return for OTTY to start in a terminal
    /// tab the user sees, such as a new session or a login (issue 01 of
    /// spec 2026-11-25-agents-review). Any other command it returns runs
    /// nothing.
    pub fn starts(&self) -> &[StartRule] {
        &self.starts
    }

    /// The same permissions with the `starts` rules `starts`.
    pub(crate) fn with_starts(mut self, starts: Vec<StartRule>) -> Self {
        self.starts = starts;
        self
    }

    /// The checked permissions of the agent part `part`.
    pub(crate) fn of_agent(
        raw: &RawAgentPermissions,
        part: &PartRef,
    ) -> Result<Self, ManifestError> {
        for name in &raw.env {
            check_variable(name, part)?;
        }

        let globs = |texts: &[String]| path_globs(texts, &raw.env, part);
        let keys = raw
            .keys
            .iter()
            .map(|place| KeyRule::of_raw(place, &raw.env, part))
            .collect::<Result<_, _>>()?;

        Ok(Self {
            read: globs(&raw.read)?,
            write: globs(&raw.write)?,
            sqlite: globs(&raw.sqlite)?,
            env: raw.env.clone(),
            run: program_rules(&raw.run, part)?,
            terminal: program_rules(&raw.terminal, part)?,
            keyring: keyring_rules(&raw.keyring, part)?,
            keys,
            key_prefixes: key_prefixes(&raw.key_prefixes, part)?,
            http: Vec::new(),
            logins: Vec::new(),
            starts: Vec::new(),
        })
    }

    /// The checked permissions of the provider part `part`: its hosts,
    /// the files, variables, programs and hidden terminals of the ways it
    /// asks the agent itself, and the `logins` it reads in the profiles of
    /// the agent parts `agents` of its plugin.
    pub(crate) fn of_provider(
        raw: &RawProviderPermissions,
        logins: &[RawLogins],
        agents: &[AgentPart],
        part: &PartRef,
    ) -> Result<Self, ManifestError> {
        for host in &raw.http {
            check_host(host, part)?;
        }
        for name in &raw.env {
            check_variable(name, part)?;
        }

        let globs = |texts: &[String]| path_globs(texts, &raw.env, part);
        let logins: Vec<LoginRule> = logins
            .iter()
            .map(|login| LoginRule::of_raw(login, agents, part))
            .collect::<Result<_, _>>()?;
        let offering = logins.iter().filter(|rule| rule.offers_log_in());
        if offering.count() > 1 {
            return Err(ManifestError::BadPart {
                part: part.clone(),
                reason: "has more than one `logins` entry with `log_in`"
                    .to_string(),
            });
        }

        let keys = raw
            .keys
            .iter()
            .map(|place| provider_key_rule(place, &raw.env, part))
            .collect::<Result<_, _>>()?;

        Ok(Self {
            read: globs(&raw.read)?,
            write: globs(&raw.write)?,
            env: raw.env.clone(),
            run: program_rules(&raw.run, part)?,
            terminal: program_rules(&raw.terminal, part)?,
            keys,
            key_prefixes: key_prefixes(&raw.key_prefixes, part)?,
            http: raw.http.clone(),
            logins,
            ..Self::default()
        })
    }
}

/// A program a part may run, and the arguments it may pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramRule {
    program: String,
    args: Vec<String>,
}

impl ProgramRule {
    /// The program, looked up on `PATH`.
    pub fn program(&self) -> &str {
        &self.program
    }

    /// One pattern per argument: the text itself, where `*` stands for
    /// any text and `?` for one character.
    pub fn args(&self) -> &[String] {
        &self.args
    }

    fn of_raw(raw: &RawProgram, part: &PartRef) -> Result<Self, ManifestError> {
        let bad_part = |reason: String| ManifestError::BadPart {
            part: part.clone(),
            reason,
        };

        if raw.program.trim().is_empty() {
            return Err(bad_part("runs a program with no name".to_string()));
        }
        for arg in &raw.args {
            if Glob::new(arg).is_err() {
                return Err(bad_part(format!(
                    "runs `{}` with the argument pattern `{arg}`, which is \
                     not valid",
                    raw.program
                )));
            }
        }

        Ok(Self {
            program: raw.program.clone(),
            args: raw.args.clone(),
        })
    }
}

impl fmt::Display for ProgramRule {
    /// Writes the command line, such as `codex --version`.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.program)?;
        for arg in &self.args {
            write!(formatter, " {arg}")?;
        }

        Ok(())
    }
}

/// A system keyring entry a part may read, with the JSON fields of the
/// entry that hold keys; no fields means the whole entry is a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyringRule {
    service: String,
    user: String,
    fields: Vec<JsonPointer>,
}

impl KeyringRule {
    /// The keyring service.
    pub fn service(&self) -> &str {
        &self.service
    }

    /// The keyring user.
    pub fn user(&self) -> &str {
        &self.user
    }

    /// The JSON fields of the entry that hold keys.
    pub fn fields(&self) -> &[JsonPointer] {
        &self.fields
    }
}

/// Where a part's keys are. These places are readable only with the keys
/// replaced by key handles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyRule {
    /// JSON fields of files, such as `/tokens/access_token` of
    /// `~/.codex*/auth.json`.
    JsonFile {
        /// The files.
        files: Vec<PathGlob>,
        /// The fields that hold keys.
        fields: Vec<JsonPointer>,
    },
    /// A column of a SQLite table; with fields, the column holds JSON and
    /// those fields hold keys, else the column itself is the key.
    SqliteColumn {
        /// The databases.
        databases: Vec<PathGlob>,
        /// The table.
        table: String,
        /// The column.
        column: String,
        /// The JSON fields of the column that hold keys.
        fields: Vec<JsonPointer>,
    },
    /// Environment variables that hold keys.
    EnvVars {
        /// The variables.
        names: Vec<String>,
    },
}

impl KeyRule {
    fn of_raw(
        raw: &RawKeyPlace,
        listed_vars: &[String],
        part: &PartRef,
    ) -> Result<Self, ManifestError> {
        let bad_part = |reason: &str| ManifestError::BadPart {
            part: part.clone(),
            reason: reason.to_string(),
        };
        let fields =
            || json_pointers(raw.fields.as_deref().unwrap_or(&[]), part);

        match (&raw.files, &raw.sqlite, &raw.env) {
            (Some(files), None, None) => {
                if raw.table.is_some() || raw.column.is_some() {
                    return Err(bad_part(
                        "gives a table or a column to a key place in files",
                    ));
                }
                let fields = fields()?;
                if fields.is_empty() {
                    return Err(bad_part(
                        "lists key files with no `fields` holding the keys",
                    ));
                }

                Ok(KeyRule::JsonFile {
                    files: path_globs(files, listed_vars, part)?,
                    fields,
                })
            },
            (None, Some(databases), None) => {
                let (Some(table), Some(column)) = (&raw.table, &raw.column)
                else {
                    return Err(bad_part(
                        "lists key databases with no `table` and `column`",
                    ));
                };

                Ok(KeyRule::SqliteColumn {
                    databases: path_globs(databases, listed_vars, part)?,
                    table: table.clone(),
                    column: column.clone(),
                    fields: fields()?,
                })
            },
            (None, None, Some(names)) => {
                if raw.fields.is_some()
                    || raw.table.is_some()
                    || raw.column.is_some()
                {
                    return Err(bad_part(
                        "gives fields, a table or a column to key variables",
                    ));
                }
                for name in names {
                    check_variable(name, part)?;
                }

                Ok(KeyRule::EnvVars {
                    names: names.clone(),
                })
            },
            _ => Err(bad_part(
                "has a key place that is not exactly one of `files`, \
                 `sqlite` or `env`",
            )),
        }
    }
}

/// What a provider part reads inside each profile folder of one agent part
/// of its plugin (spec 2026-11-23-accounts-apart-from-profiles, Decision
/// 5). It applies only during a call that gives the part such folders,
/// wherever they are, so a profile the user added in any folder works
/// without a wider glob.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginRule {
    agent: String,
    agent_name: String,
    folder_env: Option<String>,
    offers_log_in: bool,
    read: Vec<FolderGlob>,
    write: Vec<FolderGlob>,
    keys: Vec<LoginKeys>,
}

impl LoginRule {
    /// The id of the agent part whose profiles the part reads.
    pub fn agent(&self) -> &str {
        &self.agent
    }

    /// The name of that agent part, such as `Codex`.
    pub fn agent_name(&self) -> &str {
        &self.agent_name
    }

    /// The variable that points the agent at a profile folder, such as
    /// `CODEX_HOME`: a program the part starts gets it only set to a login
    /// folder of the call.
    pub fn folder_env(&self) -> Option<&str> {
        self.folder_env.as_deref()
    }

    /// Whether Add account offers "Log in with" this agent part (spec
    /// 2026-11-23-accounts-apart-from-profiles, Decision 6): OTTY makes a
    /// folder of its own and runs the agent's login there. The part reads
    /// that folder as it reads a profile folder of this entry.
    pub fn offers_log_in(&self) -> bool {
        self.offers_log_in
    }

    /// The files the part reads inside each profile folder.
    pub fn read(&self) -> &[FolderGlob] {
        &self.read
    }

    /// The files the part may write and delete inside each profile
    /// folder, such as the session files a probe of the agent left there.
    pub fn write(&self) -> &[FolderGlob] {
        &self.write
    }

    /// The key files inside each profile folder, read only with their keys
    /// replaced by handles.
    pub fn keys(&self) -> &[LoginKeys] {
        &self.keys
    }

    fn of_raw(
        raw: &RawLogins,
        agents: &[AgentPart],
        part: &PartRef,
    ) -> Result<Self, ManifestError> {
        let Some(agent) = agents.iter().find(|agent| agent.id() == raw.agent)
        else {
            return Err(ManifestError::BadPart {
                part: part.clone(),
                reason: format!(
                    "reads the logins of `{}`, which is not an agent part of \
                     this plugin",
                    raw.agent
                ),
            });
        };
        if let Some(name) = &raw.folder_env {
            check_variable(name, part)?;
        }

        let keys = raw
            .keys
            .iter()
            .map(|keys| LoginKeys::of_raw(keys, part))
            .collect::<Result<_, _>>()?;

        Ok(Self {
            agent: agent.id().to_string(),
            agent_name: agent.name().to_string(),
            folder_env: raw.folder_env.clone(),
            offers_log_in: raw.log_in,
            read: folder_globs(&raw.read, part)?,
            write: folder_globs(&raw.write, part)?,
            keys,
        })
    }
}

/// Key files inside each profile folder of a [`LoginRule`], with the JSON
/// fields that hold keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginKeys {
    files: Vec<FolderGlob>,
    fields: Vec<JsonPointer>,
}

impl LoginKeys {
    /// The key files, inside the profile folder.
    pub fn files(&self) -> &[FolderGlob] {
        &self.files
    }

    /// The fields that hold keys.
    pub fn fields(&self) -> &[JsonPointer] {
        &self.fields
    }

    fn of_raw(
        raw: &RawLoginKeys,
        part: &PartRef,
    ) -> Result<Self, ManifestError> {
        let fields = json_pointers(&raw.fields, part)?;
        if fields.is_empty() {
            return Err(ManifestError::BadPart {
                part: part.clone(),
                reason: "lists login key files with no `fields` holding the \
                         keys"
                    .to_string(),
            });
        }

        Ok(Self {
            files: folder_globs(&raw.files, part)?,
            fields,
        })
    }
}

/// A JSON pointer such as `/tokens/access_token`, where a `*` part stands
/// for any one key, as in `/*/key`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonPointer {
    text: String,
}

impl JsonPointer {
    /// The pointer as written.
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// Whether the concrete pointer `pointer` is one this pattern names.
    ///
    /// ```
    /// # use otty_plugin_manifest::Manifest;
    /// # let manifest = Manifest::parse(r#"
    /// # [plugin]
    /// # id = "example"
    /// # name = "Example"
    /// # version = "0.1.0"
    /// # wasm = "example.wasm"
    /// # [[agents.agent]]
    /// # id = "example-agent"
    /// # name = "Example agent"
    /// # icon = "example.svg"
    /// # [[agents.agent.permissions.keys]]
    /// # files = ["~/.example-agent/auth.json"]
    /// # fields = ["/*/key"]
    /// # "#).expect("valid");
    /// # let otty_plugin_manifest::KeyRule::JsonFile { fields, .. } =
    /// #     &manifest.agents()[0].permissions().keys()[0] else { panic!() };
    /// let pointer = &fields[0]; // `/*/key`
    ///
    /// assert!(pointer.matches("/work/key"));
    /// assert!(!pointer.matches("/work/token"));
    /// ```
    pub fn matches(&self, pointer: &str) -> bool {
        let wanted: Vec<&str> = self.text.split('/').collect();
        let given: Vec<&str> = pointer.split('/').collect();

        wanted.len() == given.len()
            && wanted
                .iter()
                .zip(&given)
                .all(|(wanted, given)| *wanted == "*" || wanted == given)
    }
}

impl fmt::Display for JsonPointer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.text)
    }
}

fn path_globs(
    texts: &[String],
    listed_vars: &[String],
    part: &PartRef,
) -> Result<Vec<PathGlob>, ManifestError> {
    texts
        .iter()
        .map(|text| {
            PathGlob::parse(text, listed_vars).map_err(|problem| {
                ManifestError::BadGlob {
                    part: part.clone(),
                    glob: text.clone(),
                    problem,
                }
            })
        })
        .collect()
}

fn folder_globs(
    texts: &[String],
    part: &PartRef,
) -> Result<Vec<FolderGlob>, ManifestError> {
    texts
        .iter()
        .map(|text| {
            FolderGlob::parse(text).map_err(|problem| ManifestError::BadGlob {
                part: part.clone(),
                glob: text.clone(),
                problem,
            })
        })
        .collect()
}

fn program_rules(
    raw: &[RawProgram],
    part: &PartRef,
) -> Result<Vec<ProgramRule>, ManifestError> {
    raw.iter()
        .map(|program| ProgramRule::of_raw(program, part))
        .collect()
}

/// A key place of a provider part: JSON fields of files only, such as a
/// login file outside every profile folder. A database column or a
/// variable that holds a key is the agent parts'.
fn provider_key_rule(
    raw: &RawKeyPlace,
    listed_vars: &[String],
    part: &PartRef,
) -> Result<KeyRule, ManifestError> {
    if raw.files.is_none() || raw.sqlite.is_some() || raw.env.is_some() {
        return Err(ManifestError::BadPart {
            part: part.clone(),
            reason: "a provider part's keys are JSON fields of files"
                .to_string(),
        });
    }

    KeyRule::of_raw(raw, listed_vars, part)
}

fn keyring_rules(
    raw: &[RawKeyring],
    part: &PartRef,
) -> Result<Vec<KeyringRule>, ManifestError> {
    raw.iter()
        .map(|entry| {
            if entry.service.is_empty() || entry.user.is_empty() {
                return Err(ManifestError::BadPart {
                    part: part.clone(),
                    reason: "reads a keyring entry with no service or user"
                        .to_string(),
                });
            }

            Ok(KeyringRule {
                service: entry.service.clone(),
                user: entry.user.clone(),
                fields: json_pointers(&entry.fields, part)?,
            })
        })
        .collect()
}

/// The prefixes `texts` a part compares its keys with; an empty or blank
/// one is refused, as it would compare a key with nothing.
fn key_prefixes(
    texts: &[String],
    part: &PartRef,
) -> Result<Vec<String>, ManifestError> {
    if texts.iter().any(|text| text.trim().is_empty()) {
        return Err(ManifestError::BadPart {
            part: part.clone(),
            reason: "lists an empty key prefix".to_string(),
        });
    }

    Ok(texts.to_vec())
}

fn json_pointers(
    texts: &[String],
    part: &PartRef,
) -> Result<Vec<JsonPointer>, ManifestError> {
    texts
        .iter()
        .map(|text| {
            if !text.starts_with('/') {
                return Err(ManifestError::BadPart {
                    part: part.clone(),
                    reason: format!(
                        "names the key field `{text}`, which is not a JSON \
                         pointer such as /tokens/access_token"
                    ),
                });
            }

            Ok(JsonPointer { text: text.clone() })
        })
        .collect()
}

fn check_variable(name: &str, part: &PartRef) -> Result<(), ManifestError> {
    if is_variable_name(name) {
        return Ok(());
    }

    Err(ManifestError::BadPart {
        part: part.clone(),
        reason: format!("names `{name}`, which is not a variable name"),
    })
}

/// Checks that `host` is a lowercase host name such as `api.openai.com`,
/// not an IP address and not `localhost`.
pub(crate) fn check_host(
    host: &str,
    part: &PartRef,
) -> Result<(), ManifestError> {
    if is_address(host) {
        return Err(ManifestError::AddressHost {
            part: part.clone(),
            host: host.to_string(),
        });
    }

    let label_ok = |label: &str| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.bytes().all(|byte| {
                byte.is_ascii_lowercase()
                    || byte.is_ascii_digit()
                    || byte == b'-'
            })
    };

    if host.split('.').all(label_ok) {
        return Ok(());
    }

    Err(ManifestError::BadHost {
        part: part.clone(),
        host: host.to_string(),
    })
}

/// Whether `host` names no site: an IPv6 address, a host whose last label
/// is a number, which a browser reads as an IPv4 address in any spelling
/// (`127.0.0.1`, `127.1`, `2130706433`, `0x7f000001`), or `localhost`
/// and the names under it, which always lead to this computer.
fn is_address(host: &str) -> bool {
    let last_label = host.rsplit('.').next().unwrap_or_default();
    let is_number = |label: &str| {
        let hex = label
            .strip_prefix("0x")
            .or_else(|| label.strip_prefix("0X"));
        match hex {
            Some(digits) => digits.bytes().all(|byte| byte.is_ascii_hexdigit()),
            None => {
                !label.is_empty()
                    && label.bytes().all(|byte| byte.is_ascii_digit())
            },
        }
    };

    let in_brackets = host
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .unwrap_or(host);

    in_brackets.parse::<Ipv6Addr>().is_ok()
        || is_number(last_label)
        || host == "localhost"
        || host.ends_with(".localhost")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pointer(text: &str) -> JsonPointer {
        JsonPointer {
            text: text.to_string(),
        }
    }

    #[test]
    fn a_star_in_a_pointer_stands_for_any_one_key() {
        assert!(pointer("/*/key").matches("/openai/key"));
        assert!(!pointer("/*/key").matches("/openai/x/key"));
        assert!(!pointer("/*/key").matches("/openai/access"));
        assert!(pointer("/tokens/id_token").matches("/tokens/id_token"));
    }

    #[test]
    fn a_program_rule_reads_as_its_command_line() {
        let rule = ProgramRule {
            program: "codex".to_string(),
            args: vec!["--version".to_string()],
        };

        assert_eq!(rule.to_string(), "codex --version");
    }

    #[test]
    fn hosts_are_lowercase_names() {
        let part = PartRef::provider("openai");

        assert!(check_host("api.openai.com", &part).is_ok());
        for host in ["", "API.openai.com", "https://openai.com", "a..b", "-a.b"]
        {
            assert!(check_host(host, &part).is_err(), "{host}");
        }
    }

    /// Issue 10 of spec 2026-11-25-agents-review: no plugin sends requests
    /// to this computer or to an address with no name, so an IP address in
    /// any spelling a browser reads as one, and `localhost`, are refused.
    #[test]
    fn ip_addresses_and_localhost_are_refused() {
        let part = PartRef::provider("openai");
        let refused = [
            "127.0.0.1",
            "10.0.0.8",
            "127.1",
            "2130706433",
            "0x7f000001",
            "0x7f.0.0.1",
            "::1",
            "[::1]",
            "fe80::1",
            "localhost",
            "api.localhost",
        ];

        for host in refused {
            let error = check_host(host, &part).expect_err(host);

            assert!(
                matches!(error, ManifestError::AddressHost { .. }),
                "{host}: {error:?}"
            );
        }
        for host in ["1password.com", "api.0x.org", "localhost.example.com"] {
            assert!(check_host(host, &part).is_ok(), "{host}");
        }
    }
}
