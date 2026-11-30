//! What a plugin part asks the user to do (spec 2026-11-19-agent-plugins,
//! issue 20): a need with its title, its text and the one thing its button
//! does, in the language the host told the part. OTTY shows it as it is,
//! with the name of the plugin that asks; it writes none of it itself.

use std::path::{Path, PathBuf};

use otty_plugin_manifest::is_plugin_page;
use otty_plugin_types::PluginPart;

use crate::command::AgentCommand;

/// One thing a plugin part asks the user to do, with one button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartNeed {
    part: PluginPart,
    profile: Option<PathBuf>,
    id: String,
    title: String,
    text: String,
    action: PartNeedAction,
}

impl PartNeed {
    /// The plugin part that asks.
    pub fn part(&self) -> &PluginPart {
        &self.part
    }

    /// The config folder of the profile an agent part gave the need
    /// about; `None` for a need of a provider part.
    pub fn profile(&self) -> Option<&Path> {
        self.profile.as_deref()
    }

    /// The part's id of the need: the same need from two reads has the
    /// same id, so it shows once.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// What is needed, in a few words.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Why, and what the button does.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// What the button does.
    pub fn action(&self) -> &PartNeedAction {
        &self.action
    }

    /// Whether `other` is the same need: of the same part of the same
    /// plugin, about the same profile, with the same id. The same need of
    /// two profiles is two needs: each button runs in its own folder.
    pub fn is_same_need(&self, other: &PartNeed) -> bool {
        self.part.plugin() == other.part.plugin()
            && self.part.part() == other.part.part()
            && self.profile == other.profile
            && self.id == other.id
    }

    /// The need `id` of `part`, with its texts and its action.
    ///
    /// ```
    /// use otty_agents::{PartNeed, PartNeedAction};
    /// use otty_plugin_types::PluginPart;
    ///
    /// let part = PluginPart::new("example", "Example", "0.1.0", "", "coder");
    /// let need = PartNeed::new(
    ///     part,
    ///     "new-key",
    ///     "The key was refused",
    ///     "Make a new key.",
    ///     PartNeedAction::OpenPage("https://example.com/keys".into()),
    /// );
    ///
    /// assert_eq!(need.part().name(), "Example");
    /// ```
    pub fn new(
        part: PluginPart,
        id: impl Into<String>,
        title: impl Into<String>,
        text: impl Into<String>,
        action: PartNeedAction,
    ) -> Self {
        Self {
            part,
            profile: None,
            id: id.into(),
            title: title.into(),
            text: text.into(),
            action,
        }
    }

    /// The same need, given about the profile in `config_dir`.
    pub fn about_profile(mut self, config_dir: &Path) -> Self {
        self.profile = Some(config_dir.to_path_buf());
        self
    }
}

/// What the button of a part's need does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartNeedAction {
    /// Run the command in a terminal tab, such as the agent's login.
    Run(AgentCommand),
    /// Show a field for a key the part asks for.
    AskKey(KeyAsk),
    /// Open this `https` page in the browser.
    OpenPage(String),
    /// Put this text on the clipboard.
    CopyReport(String),
}

/// A key a part asks the user for: OTTY keeps only where the user keeps
/// it and gives it back to the part under `slot`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyAsk {
    slot: String,
    label: String,
    hint: String,
    prefix: Option<String>,
    page: Option<String>,
}

impl KeyAsk {
    /// The part's own name for the key, such as `admin`.
    pub fn slot(&self) -> &str {
        &self.slot
    }

    /// The name of the field, such as "Admin key".
    pub fn label(&self) -> &str {
        &self.label
    }

    /// One line under the field.
    pub fn hint(&self) -> &str {
        &self.hint
    }

    /// What the key starts with, when the part tells.
    pub fn prefix(&self) -> Option<&str> {
        self.prefix.as_deref()
    }

    /// The `https` page where the user makes the key.
    pub fn page(&self) -> Option<&str> {
        self.page.as_deref()
    }

    /// A key asked for under `slot`, with the field's `label` and `hint`.
    pub fn new(
        slot: impl Into<String>,
        label: impl Into<String>,
        hint: impl Into<String>,
    ) -> Self {
        Self {
            slot: slot.into(),
            label: label.into(),
            hint: hint.into(),
            prefix: None,
            page: None,
        }
    }

    /// The same ask with the key's `prefix` and the `page` of the key.
    pub fn with_prefix_and_page(
        mut self,
        prefix: Option<String>,
        page: Option<String>,
    ) -> Self {
        self.prefix = prefix;
        self.page = page.filter(|page| is_plugin_page(page));
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part() -> PluginPart {
        PluginPart::new("example", "Example", "0.1.0", "", "example-agent")
    }

    #[test]
    fn two_needs_are_the_same_by_plugin_and_id() {
        let page = || PartNeedAction::OpenPage("https://example.com".into());
        let one = PartNeed::new(part(), "new-key", "A", "a", page());
        let again = PartNeed::new(part(), "new-key", "B", "b", page());
        let other = PartNeed::new(part(), "bill-key", "A", "a", page());

        assert!(one.is_same_need(&again));
        assert!(!one.is_same_need(&other));
    }

    /// Issue 20: the same need of the same part about two profiles is two
    /// needs; about one profile it is one.
    #[test]
    fn the_same_need_of_two_profiles_is_two_needs() {
        let run = || PartNeedAction::Run(AgentCommand::new("example-agent"));
        let need = || PartNeed::new(part(), "login-refused", "A", "a", run());
        let home = need().about_profile(Path::new("/home/dev/.example"));
        let again = need().about_profile(Path::new("/home/dev/.example"));
        let work = need().about_profile(Path::new("/home/dev/.example-work"));
        let other_part = PartNeed::new(
            PluginPart::new("example", "Example", "0.1.0", "", "other"),
            "login-refused",
            "A",
            "a",
            run(),
        )
        .about_profile(Path::new("/home/dev/.example"));

        assert!(home.is_same_need(&again));
        assert!(!home.is_same_need(&work));
        assert!(!home.is_same_need(&other_part));
    }
}
