use otty_app_i18n::{self as i18n, Key};

use crate::keyring::allowance::{parts_to_allow, services_to_allow};
use crate::state::AgentsState;

/// The dialog that asks the user to allow the plugin parts to read the
/// system keyring (spec 2026-11-19, Decision 8): which parts read which
/// entries, that they never change them, and that the system may ask to
/// unlock the keyring. It names only the parts of the plugins not allowed
/// yet, which Allow allows (issue 07 of spec 2026-11-25-agents-review).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeyringDialogViewModel {
    pub(crate) title: &'static str,
    pub(crate) text: String,
    pub(crate) services: String,
}

impl KeyringDialogViewModel {
    /// Build the dialog; `None` while it is closed, or before
    /// the agents setup is read.
    pub(crate) fn from_state(state: &AgentsState) -> Option<Self> {
        if !state.dialogs().is_keyring_open() {
            return None;
        }
        let saved = state.saved()?;

        let parts = i18n::list(&parts_to_allow(state.registry(), saved));
        let services = i18n::list(&services_to_allow(state.registry(), saved));

        Some(Self {
            title: i18n::t(Key::AgentsKeyringDialogTitle),
            text: i18n::filled(
                Key::TplAgentsKeyringDialogText,
                &[("agents", &parts)],
            ),
            services: i18n::filled(
                Key::TplAgentsKeyringService,
                &[("services", &services)],
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use otty_agents::{AgentEntry, AgentId, Registry};
    use otty_plugin_types::PluginPart;

    use super::*;
    use crate::agents_setup::AgentsSetup;
    use crate::event::AgentsIntent;
    use crate::need::NeedAction;
    use crate::reducer::reduce;
    use crate::testing::{
        agents, claude, connected, env, profiles_loaded_from,
    };

    #[test]
    fn the_dialog_names_the_parts_and_the_services_they_read() {
        let part = PluginPart::new("example", "Example", "0.1.0", "", "keeper");
        let keeper = AgentEntry::new(
            AgentId::new("keeper"),
            "Keeper",
            "keeper",
            "Example",
            part,
        )
        .with_keyring_services(vec![String::from("example-keyring")]);
        let registry = Arc::new(Registry::new(vec![keeper], Vec::new()));
        let mut state = AgentsState::new(agents(), registry, env());
        let _ = reduce(
            &mut state,
            profiles_loaded_from(
                &[(claude(), connected())],
                AgentsSetup::default().with_found_report_shown(),
            ),
        );
        let closed = KeyringDialogViewModel::from_state(&state);

        let _ =
            reduce(&mut state, AgentsIntent::FixNeed(NeedAction::AllowKeyring));
        let vm = KeyringDialogViewModel::from_state(&state);

        assert_eq!(closed, None);
        assert_eq!(
            vm,
            Some(KeyringDialogViewModel {
                title: i18n::t(Key::AgentsKeyringDialogTitle),
                text: i18n::filled(
                    Key::TplAgentsKeyringDialogText,
                    &[("agents", "Keeper")]
                ),
                services: i18n::filled(
                    Key::TplAgentsKeyringService,
                    &[("services", "example-keyring")]
                ),
            })
        );
    }
}
