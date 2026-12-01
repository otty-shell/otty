//! What Plugins mode and Agents mode tell each other about the
//! installed plugins (spec 2026-11-19-agent-plugins, "What the UI shows"):
//! where Plugins mode opens, the parts that are off and the parts of broken
//! plugins.

use otty_plugin_manifest::PartKind;

/// Where Plugins mode opens: what it selects or which dialog it shows.
///
/// # Examples
///
/// ```
/// use otty_app_domain::plugins::PluginsPlace;
///
/// let read_by = PluginsPlace::Plugin(String::from("example"));
///
/// assert_ne!(read_by, PluginsPlace::List);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginsPlace {
    /// The installed plugins, nothing selected.
    List,
    /// Add plugin…, with the catalog of the registry.
    AddPlugin,
    /// The plugin with this id selected, as "Read by" links to it.
    Plugin(String),
}

/// A part of an installed plugin that is off: the account need "<Part> of
/// the <Plugin> plugin is off [Turn on]" and "Read by: <Plugin> <version>
/// (off)" name it. A plain bag of names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OffPart {
    /// The plugin id, such as `example`.
    pub plugin: String,
    /// The plugin's name, such as "Example Cloud".
    pub plugin_name: String,
    /// The plugin's installed version, such as `0.2.0`.
    pub version: String,
    /// Whether the part serves an agent or a provider.
    pub kind: PartKind,
    /// The part id: the agent id or the provider id it serves.
    pub part: String,
    /// The part's name, such as "Example Cloud".
    pub part_name: String,
}

/// A part of an installed plugin that is broken: the manifest of its
/// installed version can not be read, or the plugin failed to load, so no
/// part of it serves. Agents mode draws the broken plugin icon for what it
/// serves (issue 17 of spec 2026-11-23-accounts-apart-from-profiles). A
/// plain bag of names, from the records of the installed plugins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokenPart {
    /// The plugin id, such as `openai`.
    pub plugin: String,
    /// The plugin's name, such as "OpenAI".
    pub plugin_name: String,
    /// Whether the part serves an agent or a provider.
    pub kind: PartKind,
    /// The part id: the agent id or the provider id it serves.
    pub part: String,
}

/// What Agents mode knows of the installed plugins besides the registry,
/// which holds only the parts that are on.
///
/// # Examples
///
/// ```
/// use otty_app_domain::plugins::PluginNotes;
///
/// let none = PluginNotes::default();
///
/// assert!(none.off_parts.is_empty());
/// assert!(none.broken_parts.is_empty());
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PluginNotes {
    /// The parts of installed plugins that are off.
    pub off_parts: Vec<OffPart>,
    /// The parts of installed plugins that are broken.
    pub broken_parts: Vec<BrokenPart>,
}

impl PluginNotes {
    /// The part of `kind` that serves the agent or provider `id` and is
    /// off, if any.
    pub fn off_part(&self, kind: PartKind, id: &str) -> Option<&OffPart> {
        self.off_parts
            .iter()
            .find(|off| off.kind == kind && off.part == id)
    }

    /// The part of `kind` of a broken plugin that would serve the agent or
    /// provider `id`, if any.
    pub fn broken_part(&self, kind: PartKind, id: &str) -> Option<&BrokenPart> {
        self.broken_parts
            .iter()
            .find(|broken| broken.kind == kind && broken.part == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn off(kind: PartKind, part: &str) -> OffPart {
        OffPart {
            plugin: String::from("example"),
            plugin_name: String::from("Example"),
            version: String::from("0.2.0"),
            kind,
            part: part.to_string(),
            part_name: part.to_string(),
        }
    }

    fn broken(kind: PartKind, part: &str) -> BrokenPart {
        BrokenPart {
            plugin: String::from("example"),
            plugin_name: String::from("Example"),
            kind,
            part: part.to_string(),
        }
    }

    #[test]
    fn an_off_part_is_found_by_its_kind_and_id() {
        let notes = PluginNotes {
            off_parts: vec![
                off(PartKind::Agent, "example"),
                off(PartKind::Provider, "example-cloud"),
            ],
            broken_parts: Vec::new(),
        };

        let found = notes.off_part(PartKind::Provider, "example-cloud");

        assert_eq!(found, Some(&notes.off_parts[1]));
        assert_eq!(notes.off_part(PartKind::Provider, "example"), None);
        assert_eq!(notes.off_part(PartKind::Agent, "other"), None);
    }

    #[test]
    fn a_broken_part_is_found_by_its_kind_and_id() {
        let notes = PluginNotes {
            off_parts: Vec::new(),
            broken_parts: vec![broken(PartKind::Agent, "example")],
        };

        let found = notes.broken_part(PartKind::Agent, "example");

        assert_eq!(found, Some(&notes.broken_parts[0]));
        assert_eq!(notes.broken_part(PartKind::Provider, "example"), None);
    }
}
