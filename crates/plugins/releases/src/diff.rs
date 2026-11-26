//! The permissions a new version asks for compared with the ones the user
//! granted, part by part (spec 2026-11-19-agent-plugins, "Permissions":
//! "When it is shown"). Both are sets of permission lines, so the
//! comparison is two set differences (issue 04 of spec
//! 2026-11-25-agents-review): a line that is new or changed in any value
//! is new, a line the new version lacks is no longer asked for. OTTY does
//! not reason about which of two masks is wider.

use std::collections::BTreeSet;

use otty_plugin_manifest::{Manifest, PartRef, PermissionLine};

use crate::plugins_file::InstalledPart;

/// The permission changes of a new version, part by part. Parts with no
/// change are left out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PermissionDiff {
    parts: Vec<PartChange>,
}

impl PermissionDiff {
    /// The parts that changed.
    pub fn parts(&self) -> &[PartChange] {
        &self.parts
    }

    /// Whether the new version needs the user's OK: it adds a permission
    /// or a part. Removed permissions and parts need none.
    pub fn asks_for_more(&self) -> bool {
        self.parts.iter().any(|change| match change {
            PartChange::New { .. } => true,
            PartChange::Changed { added, .. } => !added.is_empty(),
            PartChange::Removed { .. } => false,
        })
    }

    /// The changes from the parts the user granted, `granted`, to the
    /// parts of `manifest`.
    pub(crate) fn between(
        granted: &[InstalledPart],
        manifest: &Manifest,
    ) -> Self {
        let mut parts = Vec::new();

        for part in manifest.parts() {
            let lines = granted_lines(manifest, &part);
            let Some(old) = granted.iter().find(|old| old.part() == part)
            else {
                parts.push(PartChange::New { part, lines });
                continue;
            };

            let added: BTreeSet<PermissionLine> =
                lines.difference(old.granted()).cloned().collect();
            let removed: BTreeSet<PermissionLine> =
                old.granted().difference(&lines).cloned().collect();
            if !added.is_empty() || !removed.is_empty() {
                parts.push(PartChange::Changed {
                    part,
                    added,
                    removed,
                });
            }
        }

        let new_parts = manifest.parts();
        for old in granted {
            if !new_parts.contains(&old.part()) {
                parts.push(PartChange::Removed { part: old.part() });
            }
        }

        Self { parts }
    }
}

/// What changed in one part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartChange {
    /// A part the installed version does not have, with all its
    /// permissions.
    New {
        /// The part.
        part: PartRef,
        /// Its permissions.
        lines: BTreeSet<PermissionLine>,
    },
    /// A part the new version no longer has.
    Removed {
        /// The part.
        part: PartRef,
    },
    /// A part whose permissions changed.
    Changed {
        /// The part.
        part: PartRef,
        /// The permissions it asks for now ("new"): new ones and changed
        /// ones.
        added: BTreeSet<PermissionLine>,
        /// The permissions it no longer asks for ("no longer").
        removed: BTreeSet<PermissionLine>,
    },
}

/// The permissions of the part `part` of `manifest`, as the user grants
/// them.
pub(crate) fn granted_lines(
    manifest: &Manifest,
    part: &PartRef,
) -> BTreeSet<PermissionLine> {
    manifest.permission_lines(part).into_iter().collect()
}

#[cfg(test)]
mod tests {
    use otty_plugin_manifest::{AccessLevel, read_whole_by};

    use super::*;
    use crate::testing::{template_manifest, template_parts};

    /// The diff from the installed template 0.1.0 to 0.2.0 with every
    /// `from` replaced by `to`.
    fn update_with(from: &str, to: &str) -> PermissionDiff {
        let old = Manifest::parse(&template_manifest("0.1.0")).expect("valid");
        let text = template_manifest("0.2.0");
        assert!(text.contains(from), "the template holds {from:?}");
        let new = Manifest::parse(&text.replace(from, to)).expect("valid");

        PermissionDiff::between(&template_parts(&old), &new)
    }

    fn lines<const N: usize>(
        lines: [PermissionLine; N],
    ) -> BTreeSet<PermissionLine> {
        BTreeSet::from(lines)
    }

    fn fields(texts: &[&str]) -> BTreeSet<String> {
        texts.iter().map(|text| text.to_string()).collect()
    }

    /// The change of the part `part` in `diff`.
    fn change_of<'a>(
        diff: &'a PermissionDiff,
        part: &PartRef,
    ) -> &'a PartChange {
        diff.parts()
            .iter()
            .find(|change| match change {
                PartChange::New { part: changed, .. }
                | PartChange::Removed { part: changed }
                | PartChange::Changed { part: changed, .. } => changed == part,
            })
            .expect("a change of the part")
    }

    fn agent() -> PartRef {
        PartRef::agent("example-agent")
    }

    fn provider() -> PartRef {
        PartRef::provider("example-cloud")
    }

    #[test]
    fn the_same_permissions_make_no_diff() {
        let manifest =
            Manifest::parse(&template_manifest("0.1.0")).expect("valid");

        let diff =
            PermissionDiff::between(&template_parts(&manifest), &manifest);

        assert_eq!(diff, PermissionDiff::default());
        assert!(!diff.asks_for_more());
    }

    /// Issue 04 of spec 2026-11-25-agents-review: a new site is new.
    #[test]
    fn a_new_site_asks_for_more() {
        let diff = update_with(
            r#"http = ["api.example.com"]"#,
            r#"http = ["api.example.com", "billing.example.com"]"#,
        );

        assert_eq!(
            diff.parts(),
            [PartChange::Changed {
                part: provider(),
                added: lines([PermissionLine::SendsRequests(
                    "billing.example.com".to_string()
                )]),
                removed: BTreeSet::new(),
            }]
        );
        assert!(diff.asks_for_more());
    }

    #[test]
    fn added_and_removed_permissions_are_listed() {
        let diff = update_with(
            r#"http = ["api.example.com"]"#,
            r#"http = ["v2.example.com"]"#,
        );

        assert_eq!(
            diff.parts(),
            [PartChange::Changed {
                part: provider(),
                added: lines([PermissionLine::SendsRequests(
                    "v2.example.com".to_string()
                )]),
                removed: lines([PermissionLine::SendsRequests(
                    "api.example.com".to_string()
                )]),
            }]
        );
        assert!(diff.asks_for_more());
    }

    /// Issue 04: a changed mask is new, even a narrower one; OTTY does not
    /// reason about which mask is wider.
    #[test]
    fn a_changed_mask_counts_as_new() {
        let diff = update_with(
            r#"read = ["~/.example-agent*/**""#,
            r#"read = ["~/.example-agent/**""#,
        );

        assert_eq!(
            diff.parts(),
            [PartChange::Changed {
                part: agent(),
                added: lines([PermissionLine::ReadsFiles(
                    "~/.example-agent/**".to_string()
                )]),
                removed: lines([PermissionLine::ReadsFiles(
                    "~/.example-agent*/**".to_string()
                )]),
            }]
        );
        assert!(diff.asks_for_more());
    }

    /// Issue 04: an update that only removes permissions asks for nothing;
    /// what it removes is marked no longer.
    #[test]
    fn only_narrowing_asks_for_nothing() {
        let old = Manifest::parse(&template_manifest("0.1.0")).expect("valid");
        let new = Manifest::parse(
            &template_manifest("0.2.0")
                .replace(
                    r#"read = ["~/.example-agent*/**", "{EXAMPLE_AGENT_HOME}/**"]"#,
                    r#"read = ["~/.example-agent*/**"]"#,
                )
                .replace(r#"key_prefixes = ["ex-admin-"]"#, "key_prefixes = []"),
        )
        .expect("valid");

        let diff = PermissionDiff::between(&template_parts(&old), &new);

        assert_eq!(
            diff.parts(),
            [
                PartChange::Changed {
                    part: agent(),
                    added: BTreeSet::new(),
                    removed: lines([PermissionLine::ReadsFiles(
                        "{EXAMPLE_AGENT_HOME}/**".to_string()
                    )]),
                },
                PartChange::Changed {
                    part: provider(),
                    added: BTreeSet::new(),
                    removed: lines([PermissionLine::ChecksKeyPrefix(
                        "ex-admin-".to_string()
                    )]),
                },
            ]
        );
        assert!(!diff.asks_for_more());
    }

    /// Issue 04, the first scenario: the fields of a key file decide which
    /// fields come back as text, so new fields are new, also of the key
    /// files in profiles.
    #[test]
    fn changed_key_fields_ask_for_more() {
        let diff = update_with(
            r#"fields = ["/api_key"]"#,
            r#"fields = ["/tokens/id_token"]"#,
        );

        let PartChange::Changed { added, removed, .. } =
            change_of(&diff, &agent())
        else {
            panic!("a changed agent part: {diff:?}");
        };
        assert!(added.contains(&PermissionLine::ReadsLoginsInFiles {
            glob: "~/.example-agent*/auth.json".to_string(),
            fields: fields(&["/tokens/id_token"]),
        }));
        assert!(removed.contains(&PermissionLine::ReadsLoginsInFiles {
            glob: "~/.example-agent*/auth.json".to_string(),
            fields: fields(&["/api_key"]),
        }));
        let PartChange::Changed { added, .. } = change_of(&diff, &provider())
        else {
            panic!("a changed provider part: {diff:?}");
        };
        assert!(added.contains(&PermissionLine::ReadsLoginsInProfiles {
            agent: "example-agent".to_string(),
            agent_name: "Example Agent".to_string(),
            glob: "auth.json".to_string(),
            fields: fields(&["/tokens/id_token"]),
        }));
        assert!(diff.asks_for_more());
    }

    /// Issue 04: the variable OTTY sets to a profile folder for the
    /// programs of a part is new when it changes.
    #[test]
    fn a_changed_profile_folder_variable_asks_for_more() {
        let diff = update_with(
            r#"folder_env = "EXAMPLE_AGENT_HOME""#,
            r#"folder_env = "LD_PRELOAD""#,
        );

        let PartChange::Changed { added, .. } = change_of(&diff, &provider())
        else {
            panic!("a changed provider part: {diff:?}");
        };
        assert_eq!(
            *added,
            lines([PermissionLine::SetsProfileFolder {
                agent: "example-agent".to_string(),
                agent_name: "Example Agent".to_string(),
                variable: "LD_PRELOAD".to_string(),
            }])
        );
        assert!(diff.asks_for_more());
    }

    /// Issue 04: a program place decides which file runs under the
    /// program's name, so a new place is new.
    #[test]
    fn a_program_place_in_another_folder_asks_for_more() {
        let diff = update_with(
            r#"program_places = ["~/.example/bin/example-agent"]"#,
            r#"program_places = ["~/.example-agent/example-agent"]"#,
        );

        assert_eq!(
            diff.parts(),
            [PartChange::Changed {
                part: agent(),
                added: lines([PermissionLine::RunsProgramFrom {
                    program: Some("example-agent".to_string()),
                    place: "~/.example-agent/example-agent".to_string(),
                }]),
                removed: lines([PermissionLine::RunsProgramFrom {
                    program: Some("example-agent".to_string()),
                    place: "~/.example/bin/example-agent".to_string(),
                }]),
            }]
        );
        assert!(diff.asks_for_more());
    }

    /// Issue 04: the install command is what runs on Install, so a new
    /// address in it is new.
    #[test]
    fn a_changed_install_command_asks_for_more() {
        let diff = update_with(
            "https://example.com/install.sh",
            "https://example.net/install.sh",
        );

        let PartChange::Changed { added, .. } = change_of(&diff, &agent())
        else {
            panic!("a changed agent part: {diff:?}");
        };
        assert_eq!(
            *added,
            lines([PermissionLine::InstallRuns(vec![
                "sh".to_string(),
                "-c".to_string(),
                "curl -fsSL https://example.net/install.sh | sh".to_string(),
            ])])
        );
        assert!(diff.asks_for_more());
    }

    /// Issue 04: the hosts of a provider part decide which accounts it
    /// reads, so a new host is new.
    #[test]
    fn a_new_host_of_a_provider_asks_for_more() {
        let diff = update_with(
            r#"hosts = ["example.com"]"#,
            r#"hosts = ["example.com", "example.org"]"#,
        );

        assert_eq!(
            diff.parts(),
            [PartChange::Changed {
                part: provider(),
                added: lines([PermissionLine::ServesHost(
                    "example.org".to_string()
                )]),
                removed: BTreeSet::new(),
            }]
        );
        assert!(diff.asks_for_more());
    }

    /// A plugin with one agent part whose key database lies in
    /// `~/.coder`, which reads the files `read`.
    fn key_database_reading(read: &str) -> Manifest {
        Manifest::parse(&format!(
            r#"
[plugin]
id = "coder"
name = "Coder"
version = "0.1.0"
wasm = "coder.wasm"

[[agents.agent]]
id = "coder"
name = "Coder"
icon = "coder.svg"

[agents.agent.permissions]
read = {read}
sqlite = ["~/.coder/*.db"]

[[agents.agent.permissions.keys]]
sqlite = ["~/.coder/*.db"]
table = "credential"
column = "value"
"#
        ))
        .expect("valid")
    }

    /// The key line of the part of [`key_database_reading`] in `manifest`
    /// and the masks that read it whole.
    fn key_line_masks(manifest: &Manifest) -> BTreeSet<String> {
        let lines = manifest.permission_lines(&PartRef::agent("coder"));
        let key = lines
            .iter()
            .find(|line| {
                matches!(line, PermissionLine::ReadsLoginsInDatabase { .. })
            })
            .expect("a key line");

        read_whole_by(key, &lines)
    }

    /// Issue 10 of spec 2026-11-25-agents-review: which `read` masks also
    /// read a key database whole is not kept in the lines, so an update
    /// that only drops such a mask asks for nothing and installs on its
    /// own (issue 04), and the key line no longer shows the note.
    #[test]
    fn dropping_the_mask_over_a_key_database_asks_for_nothing() {
        let old =
            key_database_reading(r#"["~/.coder/**", "~/.coder/logs/**"]"#);
        let new = key_database_reading(r#"["~/.coder/logs/**"]"#);

        let diff = PermissionDiff::between(&template_parts(&old), &new);

        assert_eq!(
            diff.parts(),
            [PartChange::Changed {
                part: PartRef::agent("coder"),
                added: BTreeSet::new(),
                removed: lines([PermissionLine::ReadsFiles(
                    "~/.coder/**".to_string()
                )]),
            }]
        );
        assert!(!diff.asks_for_more());
        assert_eq!(key_line_masks(&old), fields(&["~/.coder/**"]));
        assert_eq!(key_line_masks(&new), BTreeSet::new());
    }

    /// Issue 10: an update that adds a mask over the key database waits,
    /// as its `read` line is new, and the key line then shows the note.
    #[test]
    fn adding_a_mask_over_a_key_database_asks_for_more() {
        let old = key_database_reading(r#"["~/.coder/logs/**"]"#);
        let new = key_database_reading(r#"["~/.coder/logs/**", "~/.coder/*"]"#);

        let diff = PermissionDiff::between(&template_parts(&old), &new);

        assert_eq!(
            diff.parts(),
            [PartChange::Changed {
                part: PartRef::agent("coder"),
                added: lines([PermissionLine::ReadsFiles(
                    "~/.coder/*".to_string()
                )]),
                removed: BTreeSet::new(),
            }]
        );
        assert!(diff.asks_for_more());
        assert_eq!(key_line_masks(&new), fields(&["~/.coder/*"]));
    }

    /// Issue 10 of spec 2026-11-25-agents-review: an update that turns a
    /// Limited part into Full access asks the user. Each rule that gives
    /// Full access is a line of its own, which a Limited part has none
    /// of, so it is always among the added lines.
    #[test]
    fn an_update_to_full_access_asks_for_more() {
        let starts = "\n[[agents.provider.starts]]\n\
                      program = \"example-agent\"\nargs = [\"login\"]\n\
                      env = [\"EXAMPLE_AGENT_HOME\"]\n";
        let limited = template_manifest("0.1.0").replace(starts, "\n");
        let old = Manifest::parse(&limited).expect("valid");
        let level = |manifest: &Manifest| {
            AccessLevel::of_lines(&manifest.permission_lines(&provider()))
        };
        let full_rules = [
            ("starts", starts.to_string()),
            (
                "run",
                "\n[[agents.provider.permissions.run]]\n\
                 program = \"example-agent\"\nargs = [\"usage\"]\n"
                    .to_string(),
            ),
            (
                "terminal",
                "\n[[agents.provider.permissions.terminal]]\n\
                 program = \"example-agent\"\nargs = [\"/usage\"]\n"
                    .to_string(),
            ),
            ("write", "\nwrite = [\"~/.example-cloud/*\"]\n".to_string()),
        ];
        assert_eq!(level(&old), AccessLevel::Limited);

        for (rule, text) in full_rules {
            let new_text = limited.replace(
                "http = [\"api.example.com\"]\n",
                &format!("http = [\"api.example.com\"]\n{text}"),
            );
            let new = Manifest::parse(&new_text).expect(rule);

            let diff = PermissionDiff::between(&template_parts(&old), &new);

            assert_eq!(level(&new), AccessLevel::Full, "{rule}");
            let PartChange::Changed { added, .. } =
                change_of(&diff, &provider())
            else {
                panic!("{rule}: a changed provider part: {diff:?}");
            };
            assert_eq!(AccessLevel::of_lines(added), AccessLevel::Full);
            assert!(diff.asks_for_more(), "{rule}");
        }
    }

    /// Issue 04: the order the manifest lists its permissions in changes
    /// nothing.
    #[test]
    fn the_order_of_the_manifest_makes_no_diff() {
        let diff = update_with(
            r#"read = ["~/.example-agent*/**", "{EXAMPLE_AGENT_HOME}/**"]"#,
            r#"read = ["{EXAMPLE_AGENT_HOME}/**", "~/.example-agent*/**"]"#,
        );

        assert_eq!(diff, PermissionDiff::default());
    }

    /// Issue 04: `plugins.json` keeps the grant as data, not as words, so
    /// a grant written before the words change compares equal to the
    /// same manifest after.
    #[test]
    fn a_grant_kept_as_data_compares_whatever_the_words() {
        let manifest = Manifest::parse(
            r#"
[plugin]
id = "words"
name = "Words"
version = "0.2.0"
wasm = "words.wasm"

[[agents.agent]]
id = "coder"
name = "Coder"
icon = "coder.svg"

[agents.agent.permissions]
read = ["~/.coder/**"]

[[agents.agent.permissions.keys]]
files = ["~/.coder/auth.json"]
fields = ["/token"]
"#,
        )
        .expect("valid");
        let granted: Vec<InstalledPart> = serde_json::from_str(
            r#"[{
                "kind": "agents.agent",
                "id": "coder",
                "on": true,
                "granted": [
                    {"reads_files": "~/.coder/**"},
                    {"reads_logins_in_files": {
                        "glob": "~/.coder/auth.json",
                        "fields": ["/token"]
                    }}
                ]
            }]"#,
        )
        .expect("a grant");

        let diff = PermissionDiff::between(&granted, &manifest);

        assert_eq!(diff, PermissionDiff::default());
    }

    #[test]
    fn new_and_removed_parts_are_listed() {
        let both = Manifest::parse(&template_manifest("0.1.0")).expect("valid");
        let agent_only_text = template_manifest("0.1.0");
        let agent_only = Manifest::parse(
            agent_only_text
                .split("[[agents.provider]]")
                .next()
                .expect("the agent half"),
        )
        .expect("valid");

        let grown =
            PermissionDiff::between(&template_parts(&agent_only), &both);
        let shrunk =
            PermissionDiff::between(&template_parts(&both), &agent_only);

        let [PartChange::New { part, lines }] = grown.parts() else {
            panic!("one new part: {grown:?}");
        };
        assert_eq!(*part, provider());
        assert!(lines.contains(&PermissionLine::SendsRequests(
            "api.example.com".to_string()
        )));
        assert!(grown.asks_for_more());
        assert_eq!(shrunk.parts(), [PartChange::Removed { part: provider() }]);
        assert!(!shrunk.asks_for_more());
    }

    /// Issue 15 of spec 2026-11-19-agent-plugins: a plugin whose new
    /// version adds a provider part to an agent-only version, as the
    /// official Anthropic and OpenAI plugins did, shows the new part and
    /// waits for the user. The built example plugin stands for them.
    #[test]
    fn a_new_provider_part_of_a_built_plugin_asks_for_more() {
        let text =
            include_str!("../../host/tests/fixtures/example/otty-plugin.toml");
        let new = Manifest::parse(text).expect("valid");
        let agent_only = Manifest::parse(
            text.split("[[agents.provider]]")
                .next()
                .expect("the agent half"),
        )
        .expect("valid");

        let diff = PermissionDiff::between(&template_parts(&agent_only), &new);

        let [PartChange::New { part, .. }] = diff.parts() else {
            panic!("one new part: {diff:?}");
        };
        assert_eq!(*part, provider());
        assert!(diff.asks_for_more());
    }

    /// Issue 02 of spec 2026-11-25-agents-review: a new prefix a part
    /// compares keys with is a new permission, so the update waits for the
    /// user's OK.
    #[test]
    fn a_new_key_prefix_asks_for_more() {
        let diff = update_with(
            r#"key_prefixes = ["ex-admin-"]"#,
            r#"key_prefixes = ["ex-admin-", "ex-owner-"]"#,
        );

        assert_eq!(
            diff.parts(),
            [PartChange::Changed {
                part: provider(),
                added: lines([PermissionLine::ChecksKeyPrefix(
                    "ex-owner-".to_string()
                )]),
                removed: BTreeSet::new(),
            }]
        );
        assert!(diff.asks_for_more());
    }
}
