//! The install dialog of Plugins mode (spec 2026-11-19-agent-plugins,
//! "Install and update flow"): who reviewed the plugin and who made it,
//! the warning that a plugin gets full access to the computer (ADR 0002),
//! and each part with what it does (issues 35, 36).

use otty_app_i18n::{self as i18n, Key};
use otty_plugin_types::{InstallPlan, Trust};

use super::progress::{ProgressViewModel, dialog_progress};
use crate::state::PluginsState;
use crate::types::{part_description, part_name};
use crate::words::{kind_text, trust_note};

/// One part of a plugin found: its name, its kind and what it does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InstallPartViewModel {
    /// The part's name, such as "Coder".
    pub(crate) name: String,
    /// Its kind for its tag: "Agent" or "Provider".
    pub(crate) kind: &'static str,
    /// What it does, one sentence from the manifest.
    pub(crate) description: Option<String>,
}

/// The install dialog of a plugin found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InstallDialogViewModel {
    /// "Install Example 0.1.0".
    pub(crate) title: String,
    /// "By OTTY team", when the manifest names its authors.
    pub(crate) authors: Option<String>,
    /// The repository the manifest names.
    pub(crate) repository: Option<String>,
    /// Who reviewed it: official, community or local.
    pub(crate) trust: &'static str,
    /// Whether `trust` shows as a warning: a community plugin is reviewed
    /// by its author only.
    pub(crate) is_trust_warn: bool,
    /// "This plugin gets full access to your computer. Install only
    /// plugins from authors you trust.", a warning over the parts.
    pub(crate) full_access: &'static str,
    /// Each part with what it does.
    pub(crate) parts: Vec<InstallPartViewModel>,
    /// Why the install failed.
    pub(crate) error: Option<String>,
    /// The step of the install while it runs: its buttons are off.
    pub(crate) progress: Option<ProgressViewModel>,
}

/// The install dialog of `plan`.
pub(crate) fn install_dialog(
    state: &PluginsState,
    plan: &InstallPlan,
) -> InstallDialogViewModel {
    let manifest = plan.manifest();
    let plugin = manifest.plugin();

    let authors = (!plugin.authors().is_empty()).then(|| {
        i18n::filled(
            Key::TplPluginsAuthors,
            &[("authors", &i18n::list(plugin.authors()))],
        )
    });
    let parts = manifest
        .parts()
        .iter()
        .map(|part| InstallPartViewModel {
            name: part_name(Some(manifest), part),
            kind: kind_text(part),
            description: part_description(Some(manifest), part),
        })
        .collect();

    InstallDialogViewModel {
        title: i18n::filled(
            Key::TplPluginsInstallTitle,
            &[
                ("name", plugin.name()),
                ("version", &plugin.version().to_string()),
            ],
        ),
        authors,
        repository: plugin.repository().map(String::from),
        trust: trust_note(plan.trust()),
        is_trust_warn: plan.trust() == Trust::Community,
        full_access: i18n::t(Key::PluginsFullAccessWarning),
        parts,
        error: state.error().map(String::from),
        progress: dialog_progress(state, Key::PluginsStepInstalling),
    }
}

#[cfg(test)]
mod tests {
    use otty_plugin_types::Source;
    use otty_plugin_types::fixtures::{example_manifest, install_plan};

    use super::*;

    /// Issue 02 of spec 2026-11-27-plugins-on-trust: the install dialog
    /// says that the plugin gets full access to the computer, and lists
    /// each part with its kind and what it does; who reviewed the plugin
    /// shows too.
    #[test]
    fn the_install_dialog_warns_of_full_access_and_lists_the_parts() {
        let state = PluginsState::new(Vec::new());
        let plan = install_plan(
            &example_manifest("0.1.0"),
            Source::Registry {
                repository: String::from("https://github.com/someone/example"),
            },
        );

        let dialog = install_dialog(&state, &plan);

        assert_eq!(
            dialog.title,
            i18n::filled(
                Key::TplPluginsInstallTitle,
                &[("name", "Example"), ("version", "0.1.0")]
            )
        );
        assert_eq!(dialog.full_access, i18n::t(Key::PluginsFullAccessWarning));
        assert_eq!(dialog.trust, i18n::t(Key::PluginsCommunityNote));
        assert!(dialog.is_trust_warn);
        let names: Vec<(&str, &str)> = dialog
            .parts
            .iter()
            .map(|part| (part.name.as_str(), part.kind))
            .collect();
        assert_eq!(
            names,
            [
                ("Example Agent", i18n::t(Key::PluginsPartAgent)),
                ("Example Cloud", i18n::t(Key::PluginsPartProvider)),
            ]
        );
        assert_eq!(
            dialog.parts[0].description.as_deref(),
            Some("Finds Example Agent sessions, tokens and their money.")
        );
    }

    /// The warning is the same for every source: a local plugin and an
    /// official one get full access too.
    #[test]
    fn every_install_warns_of_full_access() {
        let state = PluginsState::new(Vec::new());
        let local = install_plan(
            &example_manifest("0.1.0"),
            Source::Local {
                folder: std::path::PathBuf::from("/home/dev/example"),
            },
        );

        let dialog = install_dialog(&state, &local);

        assert_eq!(dialog.full_access, i18n::t(Key::PluginsFullAccessWarning));
        assert!(!dialog.is_trust_warn);
    }
}
