//! The permissions of a part as Plugins mode shows them (issues 35, 36):
//! each one is a place, such as a folder, a command or a site, in the
//! group of what it reaches, such as Files or Sites, and each group says
//! in one line what it means. The Can access dialog of a part and the
//! install and update dialogs show the same groups, one row per group in
//! a fixed order, a group with nothing left out. The words are built here
//! from the permission lines, in the user's language; `plugins.json`
//! keeps the lines only (issue 04 of spec 2026-11-25-agents-review). A
//! key place says which of its fields are handles, and warns when a `read`
//! mask of the part also reads it whole (issue 10).

use std::collections::BTreeSet;

use otty_app_i18n::{self as i18n, Key};
use otty_plugin_manifest::{Manifest, PartRef, PermissionLine, read_whole_by};

/// What a permission reaches. A part shows one row per group, in this
/// order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum PermissionGroup {
    /// Files it reads.
    Files,
    /// Files it writes and deletes.
    ChangesFiles,
    /// SQLite databases it reads.
    Databases,
    /// Environment variables it reads.
    Variables,
    /// Commands it may start in a terminal tab the user sees, and the
    /// command that installs an agent's program.
    StartsInTab,
    /// Programs it runs, and the files OTTY runs under the name of its
    /// program.
    Programs,
    /// Programs it runs in a hidden terminal.
    HiddenTerminal,
    /// Entries of the system keyring.
    Keyring,
    /// Files, databases and variables it reads logins or keys from.
    Logins,
    /// Files a provider part reads inside the profile folders of one agent
    /// part of its plugin, the logins as handles, and the variable OTTY
    /// sets to the folder.
    ProfileLogins,
    /// Prefixes it compares its keys with, such as `sk-ant-admin`.
    KeyChecks,
    /// Sites it sends requests to, and the sites whose accounts a
    /// provider part reads.
    Sites,
}

impl PermissionGroup {
    /// The short label of the group, such as "Files"; `agent` names the
    /// agent part of the profiles of [`Self::ProfileLogins`].
    pub(crate) fn label(self, agent: &str) -> String {
        let key = match self {
            Self::Files => Key::PluginsGroupFiles,
            Self::ChangesFiles => Key::PluginsGroupChangesFiles,
            Self::Databases => Key::PluginsGroupDatabases,
            Self::Variables => Key::PluginsGroupVariables,
            Self::StartsInTab => Key::PluginsGroupStartsInTab,
            Self::Programs => Key::PluginsGroupPrograms,
            Self::HiddenTerminal => Key::PluginsGroupHiddenTerminal,
            Self::Keyring => Key::PluginsGroupKeyring,
            Self::Logins => Key::PluginsGroupLogins,
            Self::ProfileLogins => {
                return i18n::filled(
                    Key::TplPluginsGroupProfileLogins,
                    &[("agent", agent)],
                );
            },
            Self::KeyChecks => Key::PluginsGroupKeyChecks,
            Self::Sites => Key::PluginsGroupSites,
        };

        i18n::t(key).to_string()
    }

    /// One muted line on what the group means, such as "Read only".
    pub(crate) fn meaning(self) -> String {
        let key = match self {
            Self::Files => Key::PluginsGroupFilesMeaning,
            Self::ChangesFiles => Key::PluginsGroupChangesFilesMeaning,
            Self::Databases => Key::PluginsGroupDatabasesMeaning,
            Self::Variables => Key::PluginsGroupVariablesMeaning,
            Self::StartsInTab => Key::PluginsGroupStartsInTabMeaning,
            Self::Programs => Key::PluginsGroupProgramsMeaning,
            Self::HiddenTerminal => Key::PluginsGroupHiddenTerminalMeaning,
            Self::Keyring => Key::PluginsGroupKeyringMeaning,
            Self::Logins => Key::PluginsGroupLoginsMeaning,
            Self::ProfileLogins => Key::PluginsGroupProfileLoginsMeaning,
            Self::KeyChecks => Key::PluginsGroupKeyChecksMeaning,
            Self::Sites => Key::PluginsGroupSitesMeaning,
        };

        i18n::t(key).to_string()
    }
}

/// How the update dialog marks a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlaceMark {
    /// The new version asks for it.
    New,
    /// The new version no longer asks for it.
    NoLonger,
}

/// One place a permission reaches, in its group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlaceViewModel {
    /// The group it belongs to.
    pub(crate) group: PermissionGroup,
    /// The place: a path, a command, a site or a variable name, shown in
    /// the monospace font and without backticks.
    pub(crate) text: String,
    /// Muted words after the place, such as "once you allow the keyring".
    pub(crate) note: Option<String>,
    /// Words in the warning colour under the place, such as that a key
    /// file is also read whole (issue 10 of spec
    /// 2026-11-25-agents-review).
    pub(crate) warning: Option<String>,
    /// The name of the agent part whose profiles a place of
    /// [`PermissionGroup::ProfileLogins`] lies in, such as "Codex": the
    /// places of each agent are a group of their own.
    pub(crate) profiles_of: Option<String>,
    /// What the update dialog says of it.
    pub(crate) mark: Option<PlaceMark>,
}

impl PlaceViewModel {
    /// The same place, marked `mark`.
    pub(crate) fn marked(mut self, mark: PlaceMark) -> Self {
        self.mark = Some(mark);
        self
    }

    /// `text` in `group`, in the monospace font.
    fn name(group: PermissionGroup, text: &str) -> Self {
        Self {
            group,
            text: text.to_string(),
            note: None,
            warning: None,
            profiles_of: None,
            mark: None,
        }
    }

    /// `text` in `group`, with the muted words `note` after it.
    fn noted(group: PermissionGroup, text: &str, note: String) -> Self {
        Self {
            note: Some(note),
            ..Self::name(group, text)
        }
    }

    /// `glob` inside each profile folder of the agent part `agent`, with
    /// the muted words `note`.
    fn in_profiles(agent: &str, glob: &str, note: String) -> Self {
        Self {
            note: Some(note),
            profiles_of: Some(agent.to_string()),
            ..Self::name(PermissionGroup::ProfileLogins, glob)
        }
    }

    /// The command `program` with the argument patterns `args` that a part
    /// may start in a tab, a pattern `*` as any word in the user's
    /// language, with the variables `env` it may set in muted words after
    /// it (issue 01 of spec 2026-11-25-agents-review).
    fn started_in_tab(
        program: &str,
        args: &[String],
        env: &BTreeSet<String>,
    ) -> Self {
        let any_word = i18n::t(Key::PluginsAnyWord);
        let words = args.iter().map(|arg| match arg.as_str() {
            "*" => any_word,
            _ => arg.as_str(),
        });
        let command = std::iter::once(program)
            .chain(words)
            .collect::<Vec<_>>()
            .join(" ");
        let note = (!env.is_empty()).then(|| {
            let variables: Vec<&str> = env.iter().map(String::as_str).collect();
            i18n::filled(
                Key::TplPluginsPlaceSetsVariables,
                &[("variables", &variables.join(", "))],
            )
        });

        Self {
            note,
            ..Self::name(PermissionGroup::StartsInTab, &command)
        }
    }
}

/// One row of a part: the label of a group with what it means, and its
/// places, one per line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PermissionGroupViewModel {
    /// "Files", "Sites", "Logins in Codex profiles"…
    pub(crate) label: String,
    /// The muted line under the label, such as "Read only".
    pub(crate) meaning: String,
    /// Its places, in the order of the manifest.
    pub(crate) places: Vec<PlaceViewModel>,
}

/// `places` of a part in their groups: the groups in their order, the
/// places inside the profiles of each agent part a group of their own,
/// the places of a group in the order given, each place once.
pub(crate) fn grouped(
    mut places: Vec<PlaceViewModel>,
) -> Vec<PermissionGroupViewModel> {
    places.sort_by(|one, other| {
        (one.group, &one.profiles_of).cmp(&(other.group, &other.profiles_of))
    });

    let mut groups: Vec<Vec<PlaceViewModel>> = Vec::new();
    for place in places {
        match groups.last_mut() {
            Some(kept) if is_same_group(&kept[0], &place) => {
                if !kept.contains(&place) {
                    kept.push(place);
                }
            },
            _ => groups.push(vec![place]),
        }
    }

    groups
        .into_iter()
        .map(|places| {
            let group = places[0].group;
            let agent = places[0].profiles_of.clone().unwrap_or_default();

            PermissionGroupViewModel {
                label: group.label(&agent),
                meaning: group.meaning(),
                places,
            }
        })
        .collect()
}

/// Each permission of the part `part` of `manifest`, in the order of the
/// manifest.
pub(crate) fn part_places(
    manifest: &Manifest,
    part: &PartRef,
) -> Vec<PlaceViewModel> {
    let lines = manifest.permission_lines(part);

    lines.iter().map(|line| line_place(line, &lines)).collect()
}

/// The permissions `granted` to a part, as `plugins.json` keeps them, in
/// their groups.
pub(crate) fn granted_groups(
    granted: &BTreeSet<PermissionLine>,
) -> Vec<PermissionGroupViewModel> {
    grouped(
        granted
            .iter()
            .map(|line| line_place(line, granted))
            .collect(),
    )
}

/// `line` of a part with the lines `part_lines` as a place in its group,
/// in the user's language; a key place warned when a `read` mask among
/// `part_lines` also reads it whole (issue 10 of spec
/// 2026-11-25-agents-review).
pub(crate) fn line_place<'a>(
    line: &PermissionLine,
    part_lines: impl IntoIterator<Item = &'a PermissionLine>,
) -> PlaceViewModel {
    let masks = read_whole_by(line, part_lines);

    let place = line_words(line);
    if masks.is_empty() {
        return place;
    }

    PlaceViewModel {
        warning: Some(i18n::filled(
            Key::TplPluginsPlaceReadWhole,
            &[("masks", &listed(&masks))],
        )),
        ..place
    }
}

/// `line` as a place in its group, in the user's language, on its own.
fn line_words(line: &PermissionLine) -> PlaceViewModel {
    match line {
        PermissionLine::ReadsFiles(glob) => {
            PlaceViewModel::name(PermissionGroup::Files, glob)
        },
        PermissionLine::WritesFiles(glob) => {
            PlaceViewModel::name(PermissionGroup::ChangesFiles, glob)
        },
        PermissionLine::QueriesDatabases(glob) => {
            PlaceViewModel::name(PermissionGroup::Databases, glob)
        },
        PermissionLine::ReadsVariable(name) => {
            PlaceViewModel::name(PermissionGroup::Variables, name)
        },
        PermissionLine::RunsProgram { program, args } => {
            let command = command_line(program, args);
            PlaceViewModel::name(PermissionGroup::Programs, &command)
        },
        PermissionLine::StartsHiddenTerminal { program, args } => {
            let command = command_line(program, args);
            PlaceViewModel::name(PermissionGroup::HiddenTerminal, &command)
        },
        PermissionLine::StartsInTab { program, args, env } => {
            PlaceViewModel::started_in_tab(program, args, env)
        },
        PermissionLine::ReadsKeyring {
            service, fields, ..
        } => PlaceViewModel::noted(
            PermissionGroup::Keyring,
            service,
            keyring_note(fields),
        ),
        PermissionLine::ReadsLoginsInFiles { glob, fields } => {
            PlaceViewModel::noted(
                PermissionGroup::Logins,
                glob,
                key_fields_note(fields),
            )
        },
        PermissionLine::ReadsLoginsInDatabase {
            databases,
            table,
            column,
            fields,
        } => PlaceViewModel::noted(
            PermissionGroup::Logins,
            databases,
            key_column_note(table, column, fields),
        ),
        PermissionLine::ReadsKeyInVariable(name) => {
            PlaceViewModel::name(PermissionGroup::Logins, name)
        },
        PermissionLine::ReadsLoginsInProfiles {
            agent_name,
            glob,
            fields,
            ..
        } => PlaceViewModel::in_profiles(
            agent_name,
            glob,
            key_fields_note(fields),
        ),
        PermissionLine::ReadsInProfiles {
            agent_name, glob, ..
        } => PlaceViewModel::in_profiles(
            agent_name,
            glob,
            i18n::t(Key::PluginsPlaceReadOnly).to_string(),
        ),
        PermissionLine::WritesInProfiles {
            agent_name, glob, ..
        } => PlaceViewModel::in_profiles(
            agent_name,
            glob,
            i18n::t(Key::PluginsPlaceMayChange).to_string(),
        ),
        PermissionLine::SetsProfileFolder {
            agent_name,
            variable,
            ..
        } => PlaceViewModel::in_profiles(
            agent_name,
            variable,
            i18n::t(Key::PluginsPlaceSetsProfileFolder).to_string(),
        ),
        PermissionLine::ChecksKeyPrefix(prefix) => {
            PlaceViewModel::name(PermissionGroup::KeyChecks, prefix)
        },
        PermissionLine::SendsRequests(host) => {
            PlaceViewModel::name(PermissionGroup::Sites, host)
        },
        PermissionLine::ServesHost(host) => PlaceViewModel::noted(
            PermissionGroup::Sites,
            host,
            i18n::t(Key::PluginsPlaceServesAccounts).to_string(),
        ),
        PermissionLine::RunsProgramFrom { program, place } => {
            let note = program.as_deref().map(|program| {
                i18n::filled(
                    Key::TplPluginsPlaceRunsAs,
                    &[("program", program)],
                )
            });
            PlaceViewModel {
                note,
                ..PlaceViewModel::name(PermissionGroup::Programs, place)
            }
        },
        PermissionLine::InstallRuns(command) => PlaceViewModel::noted(
            PermissionGroup::StartsInTab,
            &command.join(" "),
            i18n::t(Key::PluginsPlaceOnInstall).to_string(),
        ),
    }
}

/// The command line of `program` with the argument patterns `args`, such
/// as `codex --version`.
fn command_line(program: &str, args: &[String]) -> String {
    std::iter::once(program)
        .chain(args.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(" ")
}

/// What a key file gives the part: its key `fields` as handles, the rest
/// as text (issue 10 of spec 2026-11-25-agents-review).
fn key_fields_note(fields: &BTreeSet<String>) -> String {
    i18n::filled(
        Key::TplPluginsPlaceKeyFields,
        &[("fields", &listed(fields))],
    )
}

/// What a key database gives the part: the column `column` of the table
/// `table` as a handle, or its JSON `fields` when there are some.
fn key_column_note(
    table: &str,
    column: &str,
    fields: &BTreeSet<String>,
) -> String {
    if fields.is_empty() {
        return i18n::filled(
            Key::TplPluginsPlaceKeyColumn,
            &[("column", column), ("table", table)],
        );
    }

    i18n::filled(
        Key::TplPluginsPlaceKeyColumnFields,
        &[
            ("fields", &listed(fields)),
            ("column", column),
            ("table", table),
        ],
    )
}

/// When a keyring entry is read, and with key `fields` what of it is given
/// as handles; with none the whole entry is the key.
fn keyring_note(fields: &BTreeSet<String>) -> String {
    if fields.is_empty() {
        return i18n::t(Key::PluginsPlaceKeyringNote).to_string();
    }

    i18n::filled(
        Key::TplPluginsPlaceKeyringFields,
        &[("fields", &listed(fields))],
    )
}

/// `texts` one after another, such as `/key, /access`.
fn listed(texts: &BTreeSet<String>) -> String {
    texts
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Whether `one` and `other` show in one group: the same group, and for
/// the places in profiles, the profiles of the same agent part.
fn is_same_group(one: &PlaceViewModel, other: &PlaceViewModel) -> bool {
    one.group == other.group && one.profiles_of == other.profiles_of
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use otty_plugin_releases::fixtures::example_manifest;

    use super::*;
    use crate::testing::{agent, provider};

    /// `line` as a place on its own, with no other line of its part.
    fn alone(line: &PermissionLine) -> PlaceViewModel {
        line_place(line, [])
    }

    fn manifest() -> Manifest {
        Manifest::parse(&example_manifest("0.1.0")).expect("valid")
    }

    fn texts(group: &PermissionGroupViewModel) -> Vec<&str> {
        group
            .places
            .iter()
            .map(|place| place.text.as_str())
            .collect()
    }

    /// Issue 35: an agent part's permissions are grouped by what they
    /// reach, in the order of the groups, places without backticks.
    #[test]
    fn an_agent_part_is_grouped_by_what_it_reaches() {
        let groups = grouped(part_places(&manifest(), &agent()));

        let labels: Vec<&str> =
            groups.iter().map(|group| group.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                i18n::t(Key::PluginsGroupFiles),
                i18n::t(Key::PluginsGroupVariables),
                i18n::t(Key::PluginsGroupStartsInTab),
                i18n::t(Key::PluginsGroupPrograms),
                i18n::t(Key::PluginsGroupLogins),
            ]
        );
        assert_eq!(
            texts(&groups[0]),
            ["~/.example-agent*/**", "{EXAMPLE_AGENT_HOME}/**"]
        );
        assert_eq!(texts(&groups[1]), ["EXAMPLE_AGENT_HOME"]);
        let resume =
            format!("example-agent --resume {}", i18n::t(Key::PluginsAnyWord));
        assert_eq!(
            texts(&groups[2]),
            [
                "example-agent",
                resume.as_str(),
                "example-agent login",
                "sh -c curl -fsSL https://example.com/install.sh | sh",
            ]
        );
        assert_eq!(texts(&groups[3]), ["~/.example/bin/example-agent"]);
        assert_eq!(
            texts(&groups[4]),
            [
                "~/.example-agent*/auth.json",
                "{EXAMPLE_AGENT_HOME}/auth.json"
            ]
        );
        assert!(
            groups
                .iter()
                .flat_map(|group| &group.places)
                .all(|place| !place.text.contains('`'))
        );
    }

    /// Issue 35, 36: a provider part sends requests to its sites. Spec
    /// 2026-11-23-accounts-apart-from-profiles, Decision 5: it gets no
    /// key another part found, so no group of found logins shows. Issue
    /// 04 of spec 2026-11-25-agents-review: the hosts whose accounts it
    /// reads show among the sites, noted so.
    #[test]
    fn a_provider_part_shows_its_sites_and_no_found_logins() {
        let groups = grouped(part_places(&manifest(), &provider()));

        assert_eq!(groups.len(), 4);
        assert_eq!(groups[3].label, i18n::t(Key::PluginsGroupSites));
        assert_eq!(texts(&groups[3]), ["api.example.com", "example.com"]);
        assert_eq!(groups[3].places[0].note, None);
        assert_eq!(
            groups[3].places[1].note.as_deref(),
            Some(i18n::t(Key::PluginsPlaceServesAccounts))
        );
    }

    /// Issue 04: a program place shows the file OTTY runs under the
    /// program's name, the install command what runs on Install.
    #[test]
    fn program_places_and_the_install_show_what_runs() {
        let place = alone(&PermissionLine::RunsProgramFrom {
            program: Some(String::from("claude")),
            place: String::from("~/.local/bin/claude"),
        });
        let nameless = alone(&PermissionLine::RunsProgramFrom {
            program: None,
            place: String::from("~/.local/bin/claude"),
        });
        let install = alone(&PermissionLine::InstallRuns(vec![
            String::from("npm"),
            String::from("install"),
            String::from("-g"),
            String::from("@openai/codex"),
        ]));

        assert_eq!(place.group, PermissionGroup::Programs);
        assert_eq!(place.text, "~/.local/bin/claude");
        assert_eq!(
            place.note,
            Some(i18n::filled(
                Key::TplPluginsPlaceRunsAs,
                &[("program", "claude")]
            ))
        );
        assert_eq!(nameless.note, None);
        assert_eq!(install.group, PermissionGroup::StartsInTab);
        assert_eq!(install.text, "npm install -g @openai/codex");
        assert_eq!(
            install.note.as_deref(),
            Some(i18n::t(Key::PluginsPlaceOnInstall))
        );
    }

    /// Issue 02 of spec 2026-11-25-agents-review: the prefixes a part
    /// compares its keys with show in a group of their own, Key checks,
    /// which says the part learns only whether a key starts with one.
    #[test]
    fn the_key_prefixes_of_a_part_show_in_key_checks() {
        let groups = grouped(part_places(&manifest(), &provider()));

        let checks = &groups[2];
        assert_eq!(checks.label, i18n::t(Key::PluginsGroupKeyChecks));
        assert_eq!(checks.meaning, i18n::t(Key::PluginsGroupKeyChecksMeaning));
        assert_eq!(texts(checks), ["ex-admin-"]);
        assert_eq!(
            alone(&PermissionLine::ChecksKeyPrefix(String::from(
                "sk-ant-admin"
            ))),
            PlaceViewModel::name(PermissionGroup::KeyChecks, "sk-ant-admin")
        );
    }

    /// Issue 01 of spec 2026-11-25-agents-review: a command a part may
    /// start in a tab shows whole, a pattern `*` as any word in the
    /// user's language, with the variables it may set after it.
    #[test]
    fn a_command_started_in_a_tab_shows_its_words_and_variables() {
        let resume = alone(&PermissionLine::StartsInTab {
            program: String::from("claude"),
            args: vec![String::from("--resume"), String::from("*")],
            env: BTreeSet::from([
                String::from("LD_PRELOAD"),
                String::from("CLAUDE_CONFIG_DIR"),
            ]),
        });
        let plain = alone(&PermissionLine::StartsInTab {
            program: String::from("claude"),
            args: Vec::new(),
            env: BTreeSet::new(),
        });

        assert_eq!(resume.group, PermissionGroup::StartsInTab);
        assert_eq!(
            resume.text,
            format!("claude --resume {}", i18n::t(Key::PluginsAnyWord))
        );
        assert_eq!(
            resume.note,
            Some(i18n::filled(
                Key::TplPluginsPlaceSetsVariables,
                &[("variables", "CLAUDE_CONFIG_DIR, LD_PRELOAD")]
            ))
        );
        assert_eq!(plain.text, "claude");
        assert_eq!(plain.note, None);
    }

    /// Spec 2026-11-23-accounts-apart-from-profiles, Decision 5: what a
    /// provider part reads in the profiles of an agent part of its plugin
    /// is a group of its own, "Logins in Example Agent profiles": the
    /// login files given as handles and the other files read only, each
    /// inside the folder of a profile, and the variable OTTY sets to the
    /// folder (issue 04 of spec 2026-11-25-agents-review).
    #[test]
    fn what_a_provider_part_reads_in_profiles_is_a_group_of_its_own() {
        let groups = grouped(part_places(&manifest(), &provider()));

        let profiles = &groups[1];
        let notes: Vec<Option<&str>> = profiles
            .places
            .iter()
            .map(|place| place.note.as_deref())
            .collect();
        let handles = i18n::filled(
            Key::TplPluginsPlaceKeyFields,
            &[("fields", "/api_key")],
        );

        assert_eq!(
            profiles.label,
            i18n::filled(
                Key::TplPluginsGroupProfileLogins,
                &[("agent", "Example Agent")]
            )
        );
        assert_eq!(
            profiles.meaning,
            i18n::t(Key::PluginsGroupProfileLoginsMeaning)
        );
        assert_eq!(
            texts(profiles),
            ["auth.json", "sessions/*.jsonl", "EXAMPLE_AGENT_HOME"]
        );
        assert_eq!(
            notes,
            [
                Some(handles.as_str()),
                Some(i18n::t(Key::PluginsPlaceReadOnly)),
                Some(i18n::t(Key::PluginsPlaceSetsProfileFolder)),
            ]
        );
    }

    /// Issue 09 of spec 2026-11-23-accounts-apart-from-profiles: what a
    /// provider part writes and deletes inside each profile folder shows
    /// in the group of those profiles, noted so.
    #[test]
    fn what_a_part_writes_in_profiles_shows_in_their_group() {
        let place = alone(&PermissionLine::WritesInProfiles {
            agent: "claude-code".to_string(),
            agent_name: "Claude Code".to_string(),
            glob: "projects/*.jsonl".to_string(),
        });

        assert_eq!(place.group, PermissionGroup::ProfileLogins);
        assert_eq!(place.profiles_of.as_deref(), Some("Claude Code"));
        assert_eq!(
            place.note.as_deref(),
            Some(i18n::t(Key::PluginsPlaceMayChange))
        );
    }

    /// The profiles of two agent parts are two groups, each named by its
    /// agent.
    #[test]
    fn the_profiles_of_each_agent_are_a_group_of_their_own() {
        let in_profiles = |agent: &str, glob: &str| {
            alone(&PermissionLine::ReadsLoginsInProfiles {
                agent: agent.to_lowercase(),
                agent_name: agent.to_string(),
                glob: glob.to_string(),
                fields: BTreeSet::from([String::from("/key")]),
            })
        };

        let groups = grouped(vec![
            in_profiles("Codex", "auth.json"),
            in_profiles("Claude Code", ".credentials.json"),
            in_profiles("Codex", "config.json"),
        ]);

        let labels: Vec<&str> =
            groups.iter().map(|group| group.label.as_str()).collect();
        let codex = i18n::filled(
            Key::TplPluginsGroupProfileLogins,
            &[("agent", "Codex")],
        );
        let claude = i18n::filled(
            Key::TplPluginsGroupProfileLogins,
            &[("agent", "Claude Code")],
        );
        assert_eq!(labels, [claude.as_str(), codex.as_str()]);
        assert_eq!(texts(&groups[1]), ["auth.json", "config.json"]);
    }

    /// Issue 36: under each label one muted line says what the group
    /// means.
    #[test]
    fn each_group_says_what_it_means() {
        let groups = grouped(vec![
            PlaceViewModel::name(PermissionGroup::Files, "~/.x/**"),
            PlaceViewModel::name(PermissionGroup::Sites, "x.com"),
        ]);

        assert_eq!(groups[0].meaning, i18n::t(Key::PluginsGroupFilesMeaning));
        assert_eq!(groups[1].meaning, i18n::t(Key::PluginsGroupSitesMeaning));
    }

    #[test]
    fn every_group_has_its_meaning() {
        let all = [
            PermissionGroup::Files,
            PermissionGroup::ChangesFiles,
            PermissionGroup::Databases,
            PermissionGroup::Variables,
            PermissionGroup::StartsInTab,
            PermissionGroup::Programs,
            PermissionGroup::HiddenTerminal,
            PermissionGroup::Keyring,
            PermissionGroup::Logins,
            PermissionGroup::ProfileLogins,
            PermissionGroup::KeyChecks,
            PermissionGroup::Sites,
        ];

        let meanings: Vec<String> =
            all.iter().map(|group| group.meaning()).collect();

        assert!(meanings.iter().all(|meaning| !meaning.is_empty()));
    }

    fn fields(texts: &[&str]) -> BTreeSet<String> {
        texts.iter().map(|text| text.to_string()).collect()
    }

    /// Owner, 2026-11-22: a key in a variable shows only the variable; a
    /// keyring entry says when it is read.
    #[test]
    fn logins_show_where_they_are() {
        let variable = alone(&PermissionLine::ReadsKeyInVariable(
            String::from("OPENAI_API_KEY"),
        ));
        let keyring = alone(&PermissionLine::ReadsKeyring {
            service: String::from("Claude Code-credentials"),
            user: String::from("me"),
            fields: BTreeSet::new(),
        });

        assert_eq!(
            variable,
            PlaceViewModel::name(PermissionGroup::Logins, "OPENAI_API_KEY")
        );
        assert_eq!(keyring.group, PermissionGroup::Keyring);
        assert_eq!(keyring.text, "Claude Code-credentials");
        assert_eq!(
            keyring.note.as_deref(),
            Some(i18n::t(Key::PluginsPlaceKeyringNote))
        );
    }

    /// Issue 10 of spec 2026-11-25-agents-review: a key file says which of
    /// its fields are given as handles and that the rest is read as text,
    /// also in profiles and in a keyring entry, so an update that changes
    /// only the fields shows the change (issue 04).
    #[test]
    fn a_key_file_names_the_fields_given_as_handles() {
        let file = |names: &[&str]| {
            alone(&PermissionLine::ReadsLoginsInFiles {
                glob: String::from("~/.codex*/auth.json"),
                fields: fields(names),
            })
        };
        let in_profiles = alone(&PermissionLine::ReadsLoginsInProfiles {
            agent: String::from("codex"),
            agent_name: String::from("Codex"),
            glob: String::from("auth.json"),
            fields: fields(&["/OPENAI_API_KEY"]),
        });
        let keyring = alone(&PermissionLine::ReadsKeyring {
            service: String::from("opencode"),
            user: String::from("me"),
            fields: fields(&["/token"]),
        });
        let key_fields = |names: &str| {
            Some(i18n::filled(
                Key::TplPluginsPlaceKeyFields,
                &[("fields", names)],
            ))
        };

        let old = file(&["/OPENAI_API_KEY", "/tokens/access_token"]);
        let new = file(&["/tokens/id_token"]);

        assert_eq!(old.group, PermissionGroup::Logins);
        assert_eq!(old.text, "~/.codex*/auth.json");
        assert_eq!(
            old.note,
            key_fields("/OPENAI_API_KEY, /tokens/access_token")
        );
        assert_ne!(old, new);
        assert_eq!(
            grouped(vec![old.marked(PlaceMark::NoLonger), new])[0]
                .places
                .len(),
            2
        );
        assert_eq!(in_profiles.note, key_fields("/OPENAI_API_KEY"));
        assert_eq!(
            keyring.note,
            Some(i18n::filled(
                Key::TplPluginsPlaceKeyringFields,
                &[("fields", "/token")]
            ))
        );
    }

    /// Issue 10: a key database names its table and column, and the
    /// fields of the column when it holds JSON (issue 04).
    #[test]
    fn a_key_database_names_its_table_column_and_fields() {
        let database = |names: &[&str]| {
            alone(&PermissionLine::ReadsLoginsInDatabase {
                databases: String::from("~/.local/share/opencode/*.db"),
                table: String::from("credential"),
                column: String::from("value"),
                fields: fields(names),
            })
        };

        let column = database(&[]);
        let with_fields = database(&["/access", "/key"]);

        assert_eq!(column.group, PermissionGroup::Logins);
        assert_eq!(column.text, "~/.local/share/opencode/*.db");
        assert_eq!(
            column.note,
            Some(i18n::filled(
                Key::TplPluginsPlaceKeyColumn,
                &[("column", "value"), ("table", "credential")]
            ))
        );
        assert_eq!(
            with_fields.note,
            Some(i18n::filled(
                Key::TplPluginsPlaceKeyColumnFields,
                &[
                    ("fields", "/access, /key"),
                    ("column", "value"),
                    ("table", "credential"),
                ]
            ))
        );
        assert_eq!(column.warning, None);
    }

    /// Issue 10: a key place a `read` mask of the same part also covers
    /// warns that the file is read whole, naming the masks, so the key is
    /// open to the part; one no mask covers has no warning. OTTY asks
    /// `read_whole_by` of the manifest crate with the part's lines.
    #[test]
    fn a_key_place_read_whole_warns_with_its_masks() {
        let reads = |mask: &str| PermissionLine::ReadsFiles(mask.to_string());
        let key_database = PermissionLine::ReadsLoginsInDatabase {
            databases: String::from("~/.local/share/opencode/*.db"),
            table: String::from("credential"),
            column: String::from("value"),
            fields: fields(&["/key"]),
        };
        let database = line_place(
            &key_database,
            &[
                reads("~/.local/share/opencode/**"),
                reads("{XDG_DATA_HOME}/opencode/**"),
                reads("~/.local/share/opencode/storage/**"),
                key_database.clone(),
            ],
        );
        let in_profiles = |masks: &[&str]| {
            let login = PermissionLine::ReadsLoginsInProfiles {
                agent: String::from("codex"),
                agent_name: String::from("Codex"),
                glob: String::from("auth.json"),
                fields: fields(&["/OPENAI_API_KEY"]),
            };
            let lines: Vec<PermissionLine> =
                masks.iter().map(|mask| reads(mask)).collect();

            line_place(&login, &lines)
        };

        assert_eq!(
            database.warning,
            Some(i18n::filled(
                Key::TplPluginsPlaceReadWhole,
                &[(
                    "masks",
                    "{XDG_DATA_HOME}/opencode/**, ~/.local/share/opencode/**"
                )]
            ))
        );
        assert_eq!(
            in_profiles(&["~/.codex*/**"]).warning,
            Some(i18n::filled(
                Key::TplPluginsPlaceReadWhole,
                &[("masks", "~/.codex*/**")]
            ))
        );
        assert_eq!(in_profiles(&[]).warning, None);
    }

    /// Issue 04 of spec 2026-11-25-agents-review: the lines
    /// `plugins.json` keeps are data, placed by themselves in the user's
    /// language, also a line the manifest no longer has.
    #[test]
    fn granted_lines_are_placed_by_their_data_alone() {
        let granted = BTreeSet::from([
            PermissionLine::SendsRequests(String::from("api.example.com")),
            PermissionLine::ReadsFiles(String::from("~/.old/**")),
        ]);

        let groups = granted_groups(&granted);

        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].label, i18n::t(Key::PluginsGroupFiles));
        assert_eq!(texts(&groups[0]), ["~/.old/**"]);
        assert_eq!(groups[1].label, i18n::t(Key::PluginsGroupSites));
        assert_eq!(texts(&groups[1]), ["api.example.com"]);
    }

    /// A place a part reaches twice, such as a database with two login
    /// columns, shows once.
    #[test]
    fn a_place_shows_once_in_its_group() {
        let place = || PlaceViewModel::name(PermissionGroup::Logins, "a.db");

        let groups = grouped(vec![
            place(),
            PlaceViewModel::name(PermissionGroup::Files, "~/x/**"),
            place(),
        ]);

        assert_eq!(groups.len(), 2);
        assert_eq!(texts(&groups[1]), ["a.db"]);
    }
}
