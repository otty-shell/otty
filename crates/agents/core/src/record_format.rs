//! Whether OTTY still understands the records an agent writes (spec
//! 2026-11-19, Decision 9).
//!
//! Agents change their files without notice. A reader that quietly skips
//! what it does not understand would show fewer tokens as if true, so the
//! plugin part that reads the files counts the records of the kind it
//! reads that it saw and the ones it understood, and notes the agent's
//! version written in the file and what it could not read: the names of
//! the fields that were missing, and of the fields found where they were
//! looked for. Never a value.
//!
//! The newest files decide: once they hold enough such records and fewer
//! than half of them were understood, the format changed. A few odd lines,
//! such as the last line of a file the agent is still writing, never do.
//! The report names the plugin (spec 2026-11-19-agent-plugins, "What the
//! UI shows").

use std::collections::BTreeSet;

use otty_plugin_types::PluginPart;

/// The fewest records of the kind a reader reads, in the newest files, the
/// verdict is made on.
const FEWEST_RECORDS: u64 = 5;

/// The most field names a report lists.
const MOST_FIELDS: usize = 20;

/// The longest field name a report lists: a longer key is data, such as a
/// file path used as a key, not the name of a field.
const LONGEST_FIELD_NAME: usize = 40;

/// The kind of file a report names: what a plugin part reads.
const FILE_KIND: &str = "the spend places of the plugin part";

/// The plugin part that reads an agent's files and the newest version of
/// the agent it was checked against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordFormat {
    tested_version: String,
    plugin: PluginPart,
}

impl RecordFormat {
    /// The files and databases the plugin part `part` reads, up to the
    /// agent's version `tested_version` its manifest names, if any.
    pub fn of_plugin(part: PluginPart, tested_version: Option<&str>) -> Self {
        Self {
            tested_version: tested_version.unwrap_or("not given").to_string(),
            plugin: part,
        }
    }
}

/// What a reader saw in one file: the records of the kind it reads, the
/// ones it understood, the agent's version written in the file, and what
/// it could not read in the others.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecordCounts {
    seen: u64,
    understood: u64,
    version: Option<String>,
    missing: BTreeSet<String>,
    fields: BTreeSet<String>,
}

impl RecordCounts {
    /// The agent's version written in the file, when it writes one.
    pub(crate) fn version(&self) -> Option<&str> {
        self.version.as_deref()
    }

    /// What a plugin part said it saw in one file: `seen` records of the
    /// kind it reads, `understood` of them, the agent's `version`, and the
    /// names of the fields it `missing` and found in their place
    /// (`fields`). A text that does not look like the name of a field is
    /// left out: the report never holds a value.
    pub fn of_plugin(
        seen: u64,
        understood: u64,
        version: Option<&str>,
        missing: Vec<String>,
        fields: Vec<String>,
    ) -> Self {
        let mut counts = Self {
            seen,
            understood: understood.min(seen),
            ..Self::default()
        };
        if let Some(version) = version {
            counts.saw_version(version);
        }

        let names = |list: Vec<String>| {
            list.into_iter()
                .filter(|name| is_field_path(name))
                .take(MOST_FIELDS)
                .collect::<Vec<_>>()
        };
        counts.missing = names(missing).into_iter().collect();
        counts.fields = names(fields).into_iter().collect();

        counts
    }

    /// The agent's `version` was written in the file; the last one read
    /// stays.
    fn saw_version(&mut self, version: &str) {
        if !version.is_empty() && self.version.as_deref() != Some(version) {
            self.version = Some(version.to_string());
        }
    }

    /// Adds what `other` saw, a file older than the ones seen so far: the
    /// version of the newest file stays.
    fn add(&mut self, other: &Self) {
        self.seen += other.seen;
        self.understood += other.understood;
        if self.version.is_none() {
            self.version.clone_from(&other.version);
        }
        self.missing.extend(other.missing.iter().cloned());
        for field in &other.fields {
            if self.fields.len() >= MOST_FIELDS {
                break;
            }
            self.fields.insert(field.clone());
        }
    }
}

/// The records of an agent's files OTTY no longer understands: the agent
/// changed their format (spec 2026-11-19, Decision 9). It holds the names
/// of fields and counts, never a value of a record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatChange {
    format: RecordFormat,
    counts: RecordCounts,
}

impl FormatChange {
    /// The agent's version written in the newest files, when it writes
    /// one, such as "2.2.0".
    ///
    /// ```
    /// use otty_agents::fixtures::format_change;
    ///
    /// let change = format_change(Some("2.2.0"), 40, 0);
    ///
    /// assert_eq!(change.version(), Some("2.2.0"));
    /// ```
    pub fn version(&self) -> Option<&str> {
        self.counts.version()
    }

    /// The newest version of the agent the plugin part that reads the
    /// files was checked against.
    pub fn tested_version(&self) -> &str {
        &self.format.tested_version
    }

    /// The plugin part that reads the files.
    pub fn plugin(&self) -> &PluginPart {
        &self.format.plugin
    }

    /// How many records of the kind OTTY reads the newest files hold.
    pub fn seen(&self) -> u64 {
        self.counts.seen
    }

    /// How many of them OTTY understood.
    pub fn understood(&self) -> u64 {
        self.counts.understood
    }

    /// The plain text report of the change, for the user to send to the
    /// makers of OTTY or of the plugin that reads the files: the agent
    /// named `agent`, its version, the plugin, its version, repository and
    /// part, the `folder` of the profile as the
    /// user reads it, the kind of file, the counts and the names of the
    /// fields that were missing or found in their place. It is in
    /// English, the language of OTTY's issues, and holds no key, token or
    /// text of a session.
    ///
    /// ```
    /// use otty_agents::fixtures::format_change;
    ///
    /// let report =
    ///     format_change(Some("2.2.0"), 40, 0).report("Coder", "~/.coder");
    ///
    /// assert!(report.contains("Version: 2.2.0"));
    /// ```
    pub fn report(&self, agent: &str, folder: &str) -> String {
        let counts = &self.counts;
        let version = counts.version().unwrap_or("not written in the files");
        let missing: Vec<&str> =
            counts.missing.iter().map(String::as_str).collect();
        let fields: Vec<&str> =
            counts.fields.iter().map(String::as_str).collect();

        let mut lines = vec![
            format!("OTTY could not read the files of {agent}."),
            String::new(),
            format!("Agent: {agent}"),
            format!("Version: {version}"),
            format!("Tested up to: {}", self.format.tested_version),
        ];
        lines.extend(self.format.plugin.report_lines());
        lines.extend([
            format!("Folder: {folder}"),
            format!("File kind: {FILE_KIND}"),
            format!(
                "Records: {} seen, {} understood",
                counts.seen, counts.understood
            ),
            format!("Missing or changed: {}", missing.join(", ")),
        ]);
        if !fields.is_empty() {
            lines.push(format!("Fields found there: {}", fields.join(", ")));
        }

        lines.join("\n")
    }
}

/// The change of the format the newest files show, judged by the
/// `newest_first` counts of the files read with `format`: none until the
/// newest files hold [`FEWEST_RECORDS`] records of the kind, and none when
/// at least half of them were understood.
pub(crate) fn format_change<'a>(
    format: RecordFormat,
    newest_first: impl IntoIterator<Item = &'a RecordCounts>,
) -> Option<FormatChange> {
    let mut newest = RecordCounts::default();
    for counts in newest_first {
        newest.add(counts);
        if newest.seen >= FEWEST_RECORDS {
            break;
        }
    }

    let is_changed = newest.seen >= FEWEST_RECORDS
        && newest.understood.saturating_mul(2) < newest.seen;
    is_changed.then_some(FormatChange {
        format,
        counts: newest,
    })
}

/// Whether `path`, a name a plugin gave, is the name of a field or names
/// of fields joined by `.`, such as `message.usage`, and not data.
fn is_field_path(path: &str) -> bool {
    path.split('.').all(is_field_name)
}

/// Whether `name`, a key of a record, is the name of a field and not data:
/// short, and only ASCII letters, digits, `_` and `-`.
fn is_field_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= LONGEST_FIELD_NAME
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugin_part() -> PluginPart {
        PluginPart::new(
            "example",
            "Example",
            "0.1.0",
            "https://github.com/otty-shell/otty-plugin-example",
            "example-agent",
        )
    }

    /// The files of the part, tested up to 2.1.328.
    fn format() -> RecordFormat {
        RecordFormat::of_plugin(plugin_part(), Some("2.1.328"))
    }

    fn counts(understood: u64, not_understood: u64) -> RecordCounts {
        counts_of(understood, not_understood, None)
    }

    /// The counts of a file that names the agent's `version`.
    fn counts_of(
        understood: u64,
        not_understood: u64,
        version: Option<&str>,
    ) -> RecordCounts {
        RecordCounts::of_plugin(
            understood + not_understood,
            understood,
            version,
            vec![String::from("message.usage")],
            Vec::new(),
        )
    }

    #[test]
    fn records_that_are_not_understood_change_the_format() {
        let file = counts_of(0, 40, Some("2.2.0"));

        let change = format_change(format(), [&file]);

        let change = change.expect("no record was understood");
        assert_eq!(change.version(), Some("2.2.0"));
        assert_eq!(change.tested_version(), "2.1.328");
        assert_eq!((change.seen(), change.understood()), (40, 0));
    }

    #[test]
    fn far_fewer_understood_records_change_the_format() {
        assert!(format_change(format(), [&counts(4, 36)]).is_some());
        assert!(format_change(format(), [&counts(19, 21)]).is_some());
    }

    #[test]
    fn a_few_odd_lines_do_not_change_the_format() {
        let one_odd = counts(39, 1);
        let half = counts(20, 20);
        let too_few = counts(0, 4);

        assert_eq!(format_change(format(), [&one_odd]), None);
        assert_eq!(format_change(format(), [&half]), None);
        assert_eq!(format_change(format(), [&too_few]), None);
        assert_eq!(format_change(format(), []), None);
    }

    /// The newest files decide: old files read well do not hide new
    /// records OTTY does not understand, and new files read well do not
    /// keep an old odd file a change.
    #[test]
    fn the_newest_files_decide() {
        let old = counts(1000, 0);
        let new = counts(0, 6);

        let after_update = format_change(format(), [&new, &old]);
        let after_fix = format_change(format(), [&old, &new]);

        assert!(after_update.is_some());
        assert_eq!(format_change(format(), [&counts(0, 2), &old]), None);
        assert_eq!(after_fix, None);
    }

    /// Several small new files together make enough records.
    #[test]
    fn small_newest_files_are_judged_together() {
        let small = counts(0, 2);
        let old = counts(1000, 0);

        let change = format_change(format(), [&small, &small, &small, &old]);

        let change = change.expect("six new records, none understood");
        assert_eq!((change.seen(), change.understood()), (6, 0));
    }

    #[test]
    fn a_report_says_when_the_files_name_no_version() {
        let change =
            format_change(format(), [&counts(0, 5)]).expect("a change");

        let report = change.report("Codex", "~/.codex");

        assert!(report.contains("Version: not written in the files"));
    }

    #[test]
    fn only_short_plain_keys_are_field_names() {
        assert!(is_field_name("cache_read_input_tokens"));
        assert!(is_field_name("tokenUsage"));
        assert!(!is_field_name(""));
        assert!(!is_field_name("/home/user/project/file.rs"));
        assert!(!is_field_name("a key with spaces"));
        assert!(!is_field_name(&"x".repeat(41)));
    }

    /// Spec "What the UI shows": the report of a change a plugin part saw
    /// names the agent, its version, the plugin, its version, its
    /// repository and the part, the folder, the kind of file and what was
    /// not understood (spec 2026-11-19, Decision 9).
    #[test]
    fn the_report_of_a_plugin_part_names_the_plugin() {
        let format = RecordFormat::of_plugin(plugin_part(), Some("1.4.2"));
        let file = RecordCounts::of_plugin(
            6,
            1,
            Some("1.5.0"),
            vec!["tokens".to_string()],
            vec!["usage".to_string()],
        );

        let change = format_change(format, [&file]).expect("a change");
        let report = change.report("Example Agent", "~/.example-agent");

        assert_eq!(change.plugin(), &plugin_part());
        assert_eq!(change.tested_version(), "1.4.2");
        for line in [
            "Agent: Example Agent",
            "Version: 1.5.0",
            "Tested up to: 1.4.2",
            "Plugin: example 0.1.0",
            "Repository: https://github.com/otty-shell/otty-plugin-example",
            "Part: example-agent",
            "Folder: ~/.example-agent",
            "File kind: the spend places of the plugin part",
            "Records: 6 seen, 1 understood",
            "Missing or changed: tokens",
            "Fields found there: usage",
        ] {
            assert!(report.contains(line), "{line} in {report}");
        }
    }

    /// A plugin is not trusted to give only names: what does not look
    /// like the name of a field is left out of the report, so it never
    /// holds a value of a record.
    #[test]
    fn a_plugin_gives_only_names_of_fields_to_the_report() {
        let file = RecordCounts::of_plugin(
            5,
            0,
            None,
            vec!["message.usage".to_string(), "sk-ant 123 secret".to_string()],
            vec!["usage".to_string(), "/home/user/secret".to_string()],
        );

        let change = format_change(
            RecordFormat::of_plugin(plugin_part(), None),
            [&file],
        )
        .expect("a change");
        let report = change.report("Example Agent", "~/.example-agent");

        assert!(report.contains("Missing or changed: message.usage"));
        assert!(report.contains("Fields found there: usage"));
        assert!(report.contains("Tested up to: not given"));
        assert!(!report.contains("secret"), "{report}");
    }
}
