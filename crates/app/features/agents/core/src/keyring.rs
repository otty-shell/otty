//! The system keyring (spec 2026-11-19, Decision 8): a plugin part may
//! declare entries of the system keyring where its agent keeps keys, and
//! read them through the plugin host. The user allows it per plugin in the
//! keyring dialog, and `agents.json` keeps the ids of the plugins allowed
//! (issue 07 of spec 2026-11-25-agents-review). A plugin reads nothing
//! there before; the user is asked only while a part that is on declares
//! an entry and its plugin is not allowed yet, so a plugin installed later
//! is asked and one allowed before is not. Removing a plugin takes the
//! keyring back from it at once and forgets its allowance.
//!
//! A read may make the system ask the user to unlock the keyring, so the
//! plugins are let read it only once Agents mode is on screen: at the first
//! Enter of a run that finds an allowance, or at once after Allow. The
//! profiles are then read again, and the keys the parts find in the
//! keyring are listed with the others.

use otty_agents::{Registry, SavedProfiles};
use otty_plugin_host::PluginPart;

use super::event::AgentsOutcome;
use super::profile_actions::{save, unread_file};
use super::state::AgentsState;

/// The names of the parts of `registry` that declare an entry of the
/// system keyring and whose plugins `saved` does not allow yet, agents
/// first, such as "Coder, Example Cloud".
pub(crate) fn parts_to_allow<'a>(
    registry: &'a Registry,
    saved: &SavedProfiles,
) -> Vec<&'a str> {
    keyring_parts(registry)
        .filter(|(part, _, _)| !saved.is_keyring_allowed_for(part.plugin()))
        .map(|(_, name, _)| name)
        .collect()
}

/// The services of the keyring entries the parts of [`parts_to_allow`]
/// declare, each once, in their order.
pub(crate) fn services_to_allow<'a>(
    registry: &'a Registry,
    saved: &SavedProfiles,
) -> Vec<&'a str> {
    let mut services: Vec<&str> = Vec::new();
    let to_allow = keyring_parts(registry)
        .filter(|(part, _, _)| !saved.is_keyring_allowed_for(part.plugin()));
    for (_, _, declared) in to_allow {
        for service in declared {
            if !services.contains(&service.as_str()) {
                services.push(service);
            }
        }
    }

    services
}

/// Let the allowed plugins read the keyring when Agents mode is on screen
/// and they are not the plugins let read it in this run: at the first
/// Enter, and after the installed plugins changed.
pub(crate) fn ask(state: &mut AgentsState) -> Vec<AgentsOutcome> {
    let Some(saved) = state.profiles().saved() else {
        return Vec::new();
    };
    let allowed = allowed_plugins(state.registry(), saved);
    if !state.is_active() || allowed == state.keyring_given() {
        return Vec::new();
    }

    give(state, allowed)
}

/// Open the keyring dialog, which asks the user to allow the read.
pub(crate) fn open_dialog(state: &mut AgentsState) {
    state.set_keyring_dialog_open(true);
}

/// Allow of the keyring dialog: save the allowance of the plugins whose
/// parts the dialog named in `agents.json` and let the allowed plugins
/// read the keyring at once.
pub(crate) fn allow(state: &mut AgentsState) -> Vec<AgentsOutcome> {
    state.set_keyring_dialog_open(false);
    let Some(saved) = state.profiles().saved() else {
        return vec![unread_file()];
    };

    let mut changed = saved.clone();
    for (part, _, _) in keyring_parts(state.registry()) {
        changed = changed.with_keyring_allowed_for(part.plugin());
    }
    let allowed = allowed_plugins(state.registry(), &changed);
    state.profiles_mut().apply_saved(changed.clone());

    let mut outcomes = vec![save(changed)];
    outcomes.extend(give(state, allowed));
    outcomes
}

/// Not now of the keyring dialog: close it; nothing is read or saved.
pub(crate) fn not_now(state: &mut AgentsState) {
    state.set_keyring_dialog_open(false);
}

/// Take the keyring back from the removed plugin `plugin` at once, with
/// Agents mode on screen or not, so a plugin installed later under its id
/// reads nothing there before the user allows it. Nothing when it was not
/// let read it.
pub(crate) fn take_back(
    state: &mut AgentsState,
    plugin: &str,
) -> Vec<AgentsOutcome> {
    if !state.keyring_given().iter().any(|given| given == plugin) {
        return Vec::new();
    }

    let left: Vec<String> = state
        .keyring_given()
        .iter()
        .filter(|given| *given != plugin)
        .cloned()
        .collect();
    state.give_keyring(left.clone());

    vec![AgentsOutcome::AllowPluginKeyring(left)]
}

/// The ids of the plugins of `registry` whose parts declare an entry of
/// the system keyring and that `saved` allows, each once, in their order.
fn allowed_plugins(registry: &Registry, saved: &SavedProfiles) -> Vec<String> {
    let mut plugins: Vec<String> = Vec::new();
    for (part, _, _) in keyring_parts(registry) {
        let plugin = part.plugin();
        let is_new = !plugins.iter().any(|kept| kept == plugin);
        if is_new && saved.is_keyring_allowed_for(plugin) {
            plugins.push(plugin.to_string());
        }
    }

    plugins
}

/// The parts of `registry` that declare an entry of the system keyring,
/// agents first: each with its plugin part, its name and the services it
/// declares.
fn keyring_parts(
    registry: &Registry,
) -> impl Iterator<Item = (&PluginPart, &str, &[String])> {
    let agents = registry
        .agents()
        .iter()
        .map(|entry| (entry.part(), entry.name(), entry.keyring_services()));
    let providers = registry
        .providers()
        .iter()
        .map(|entry| (entry.part(), entry.name(), entry.keyring_services()));

    agents
        .chain(providers)
        .filter(|(_, _, services)| !services.is_empty())
}

/// Let the plugins `plugins` read the keyring for the rest of the run, in
/// place of the plugins let before, and read the profiles again so the
/// parts find the keys there.
fn give(state: &mut AgentsState, plugins: Vec<String>) -> Vec<AgentsOutcome> {
    state.give_keyring(plugins.clone());

    let mut outcomes = vec![AgentsOutcome::AllowPluginKeyring(plugins)];
    if state.profiles_mut().start_reload() {
        outcomes.push(AgentsOutcome::LoadProfiles);
    }
    outcomes
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use otty_agents::{AgentEntry, AgentId, SavedProfiles};
    use otty_plugin_host::PluginPart;

    use super::*;
    use crate::event::AgentsIntent;
    use crate::model::{KeyringDialogViewModel, account_needs};
    use crate::need::NeedAction;
    use crate::reducer::reduce;
    use crate::testing::{
        agents, claude, connected, env, profiles_loaded_from, save as saved,
    };
    use crate::types::AgentReaders;

    fn report_shown() -> SavedProfiles {
        SavedProfiles::default().with_found_report_shown()
    }

    /// The keyring allowed for the plugin `example` of the Keeper part.
    fn allowed() -> SavedProfiles {
        report_shown().with_keyring_allowed_for("example")
    }

    /// A made-up agent part `part` of the plugin `plugin` that declares
    /// the keyring entry of the service `service`.
    fn keyring_part(
        plugin: &str,
        part: &str,
        name: &str,
        service: &str,
    ) -> AgentEntry {
        let plugin_part = PluginPart::new(plugin, "Example", "0.1.0", "", part);

        AgentEntry::new(AgentId::new(part), name, part, "Example", plugin_part)
            .with_keyring_services(vec![String::from(service)])
    }

    /// The registry of the tests with `parts` added to its agents.
    fn registry_with(parts: Vec<AgentEntry>) -> Arc<Registry> {
        let test = crate::testing::registry();
        let mut agents = test.agents().to_vec();
        agents.extend(parts);

        Arc::new(Registry::new(agents, test.providers().to_vec()))
    }

    /// The registry of the tests with a made-up agent part of the plugin
    /// `example` that declares the keyring entry of the service
    /// `example-keyring`.
    fn registry_with_keyring_part() -> Arc<Registry> {
        registry_with(vec![keeper()])
    }

    /// Keeper of the plugin `example`, which reads `example-keyring`.
    fn keeper() -> AgentEntry {
        keyring_part("example", "keeper", "Keeper", "example-keyring")
    }

    /// Vault of the plugin `other`, which reads `vault-keyring`.
    fn vault() -> AgentEntry {
        keyring_part("other", "vault", "Vault", "vault-keyring")
    }

    /// Agents mode on screen with `registry` and `saved` read.
    fn on_screen(registry: Arc<Registry>, saved: SavedProfiles) -> AgentsState {
        let mut state = AgentsState::new(agents(), registry, env());
        let _ = reduce(&mut state, AgentsIntent::Enter);
        let _ = reduce(
            &mut state,
            profiles_loaded_from(&[(claude(), connected())], saved),
        );
        state
    }

    /// The plugins each keyring outcome of `outcomes` lets read the
    /// keyring, in order.
    fn keyring_given(outcomes: &[AgentsOutcome]) -> Vec<Vec<String>> {
        outcomes
            .iter()
            .filter_map(|outcome| match outcome {
                AgentsOutcome::AllowPluginKeyring(plugins) => {
                    Some(plugins.clone())
                },
                _ => None,
            })
            .collect()
    }

    fn plugins(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| id.to_string()).collect()
    }

    fn keyring_need_actions(state: &AgentsState) -> Vec<Option<NeedAction>> {
        account_needs(state)
            .into_iter()
            .map(|need| need.fix.and_then(|fix| fix.action))
            .filter(|action| matches!(action, Some(NeedAction::AllowKeyring)))
            .collect()
    }

    /// Issue 17: with only parts that declare no keyring entry, as the
    /// official plugins, the user is never asked about the keyring and the
    /// plugins are never let read it.
    #[test]
    fn with_no_part_that_declares_an_entry_the_keyring_is_never_asked_about() {
        let mut state =
            AgentsState::new(agents(), crate::testing::registry(), env());

        let entered = reduce(&mut state, AgentsIntent::Enter);
        let loaded = reduce(
            &mut state,
            profiles_loaded_from(&[(claude(), connected())], allowed()),
        );

        assert!(keyring_need_actions(&state).is_empty());
        assert!(keyring_given(&entered).is_empty(), "{entered:?}");
        assert!(keyring_given(&loaded).is_empty(), "{loaded:?}");
    }

    #[test]
    fn nothing_is_given_to_the_plugins_before_the_user_allows_it() {
        let mut state =
            AgentsState::new(agents(), registry_with_keyring_part(), env());

        let entered = reduce(&mut state, AgentsIntent::Enter);
        let loaded = reduce(
            &mut state,
            profiles_loaded_from(&[(claude(), connected())], report_shown()),
        );

        assert!(keyring_given(&entered).is_empty(), "{entered:?}");
        assert!(keyring_given(&loaded).is_empty(), "{loaded:?}");
        assert_eq!(
            keyring_need_actions(&state),
            [Some(NeedAction::AllowKeyring)]
        );
    }

    /// The need's button opens the dialog, and Allow saves the allowance
    /// of the plugin, lets it read the keyring, reads the profiles again
    /// and the need is gone.
    #[test]
    fn allow_saves_the_allowance_gives_the_keyring_and_the_need_goes() {
        let mut state = on_screen(registry_with_keyring_part(), report_shown());

        let opened =
            reduce(&mut state, AgentsIntent::FixNeed(NeedAction::AllowKeyring));
        let is_open = state.is_keyring_dialog_open();
        let allowed_now = reduce(&mut state, AgentsIntent::AllowKeyring);

        assert!(opened.is_empty(), "{opened:?}");
        assert!(is_open, "the button opens the dialog");
        assert_eq!(
            allowed_now,
            vec![
                saved(allowed()),
                AgentsOutcome::AllowPluginKeyring(plugins(&["example"])),
                AgentsOutcome::LoadProfiles
            ]
        );
        assert!(!state.is_keyring_dialog_open());
        assert!(keyring_need_actions(&state).is_empty());
    }

    #[test]
    fn not_now_closes_the_dialog_and_the_need_stays() {
        let mut state = on_screen(registry_with_keyring_part(), report_shown());
        let _ =
            reduce(&mut state, AgentsIntent::FixNeed(NeedAction::AllowKeyring));

        let outcomes = reduce(&mut state, AgentsIntent::KeyringNotNow);

        assert!(outcomes.is_empty(), "{outcomes:?}");
        assert!(!state.is_keyring_dialog_open());
        assert_eq!(
            keyring_need_actions(&state),
            [Some(NeedAction::AllowKeyring)]
        );
    }

    /// The system may ask to unlock the keyring, so the plugins are let
    /// read it only once the mode is on screen, and once in a run. A
    /// plugin allowed before is not asked again.
    #[test]
    fn an_allowed_keyring_is_given_on_screen_once_in_a_run() {
        let mut state =
            AgentsState::new(agents(), registry_with_keyring_part(), env());
        let loaded =
            || profiles_loaded_from(&[(claude(), connected())], allowed());

        let away = reduce(&mut state, loaded());
        let entered = reduce(&mut state, AgentsIntent::Enter);
        let loaded_again = reduce(&mut state, loaded());
        let _ = reduce(&mut state, AgentsIntent::Refresh);
        let refreshed = reduce(&mut state, loaded());

        assert!(keyring_given(&away).is_empty(), "{away:?}");
        assert_eq!(keyring_given(&entered), [plugins(&["example"])]);
        assert!(keyring_given(&loaded_again).is_empty(), "{loaded_again:?}");
        assert!(keyring_given(&refreshed).is_empty(), "{refreshed:?}");
        assert!(keyring_need_actions(&state).is_empty());
    }

    /// Issue 07 of spec 2026-11-25-agents-review: the allowance is per
    /// plugin, so the allowance of one plugin lets only it read the
    /// keyring, and the need and the dialog name only the parts of the
    /// plugin not allowed yet.
    #[test]
    fn the_allowance_of_one_plugin_lets_no_other_read_the_keyring() {
        let mut state = AgentsState::new(
            agents(),
            registry_with(vec![keeper(), vault()]),
            env(),
        );

        let entered = reduce(&mut state, AgentsIntent::Enter);
        let loaded = reduce(
            &mut state,
            profiles_loaded_from(&[(claude(), connected())], allowed()),
        );
        let _ =
            reduce(&mut state, AgentsIntent::FixNeed(NeedAction::AllowKeyring));
        let dialog = KeyringDialogViewModel::from_state(&state);

        assert!(keyring_given(&entered).is_empty(), "{entered:?}");
        assert_eq!(keyring_given(&loaded), [plugins(&["example"])]);
        assert_eq!(
            keyring_need_actions(&state),
            [Some(NeedAction::AllowKeyring)]
        );
        let dialog = dialog.expect("the dialog is open");
        assert!(dialog.text.contains("Vault"), "{}", dialog.text);
        assert!(!dialog.text.contains("Keeper"), "{}", dialog.text);
        assert!(dialog.services.contains("vault-keyring"));
        assert!(!dialog.services.contains("example-keyring"));
    }

    /// Issue 07 of spec 2026-11-25-agents-review: a plugin installed later
    /// that declares a keyring entry brings back the need and the dialog;
    /// Allow allows it next to the plugin allowed before.
    #[test]
    fn a_new_plugin_with_a_keyring_entry_brings_back_the_dialog() {
        let mut state = on_screen(registry_with_keyring_part(), allowed());
        let is_asked_before = !keyring_need_actions(&state).is_empty();

        let _ = reduce(
            &mut state,
            AgentsIntent::ReadersChanged(AgentReaders {
                agents: agents(),
                registry: registry_with(vec![keeper(), vault()]),
                env: env(),
            }),
        );
        let loaded = reduce(
            &mut state,
            profiles_loaded_from(&[(claude(), connected())], allowed()),
        );
        let is_asked_after = keyring_need_actions(&state);
        let _ =
            reduce(&mut state, AgentsIntent::FixNeed(NeedAction::AllowKeyring));
        let allowed_now = reduce(&mut state, AgentsIntent::AllowKeyring);

        assert!(!is_asked_before);
        assert!(keyring_given(&loaded).is_empty(), "{loaded:?}");
        assert_eq!(is_asked_after, [Some(NeedAction::AllowKeyring)]);
        assert_eq!(
            allowed_now,
            vec![
                saved(allowed().with_keyring_allowed_for("other")),
                AgentsOutcome::AllowPluginKeyring(plugins(&[
                    "example", "other"
                ])),
                AgentsOutcome::LoadProfiles
            ]
        );
        assert!(keyring_need_actions(&state).is_empty());
    }

    /// Issue 07 of spec 2026-11-25-agents-review: removing a plugin takes
    /// the keyring back from it at once, also with Agents mode away, as
    /// it is while the user removes it in Plugins mode. Its allowance
    /// leaves `agents.json`, so a plugin installed later under its id is
    /// asked again and reads nothing before.
    #[test]
    fn a_removed_plugin_loses_the_keyring_and_its_id_is_asked_again() {
        let mut state = on_screen(registry_with_keyring_part(), allowed());
        let _ = reduce(&mut state, AgentsIntent::Leave);

        let removed = reduce(
            &mut state,
            AgentsIntent::PluginRemoved(String::from("example")),
        );
        let _ = reduce(&mut state, AgentsIntent::Enter);
        let reinstalled = reduce(
            &mut state,
            profiles_loaded_from(&[(claude(), connected())], report_shown()),
        );

        assert_eq!(
            removed,
            vec![
                AgentsOutcome::AllowPluginKeyring(Vec::new()),
                saved(report_shown())
            ]
        );
        assert!(keyring_given(&reinstalled).is_empty(), "{reinstalled:?}");
        assert_eq!(
            keyring_need_actions(&state),
            [Some(NeedAction::AllowKeyring)]
        );
    }

    /// `agents.json` could not be read, so the allowance could not be
    /// saved: the user is not asked.
    #[test]
    fn with_an_unread_agents_json_the_keyring_is_not_asked_about() {
        let mut state =
            AgentsState::new(agents(), registry_with_keyring_part(), env());
        let _ = reduce(&mut state, AgentsIntent::Enter);
        let AgentsIntent::ProfilesLoaded(loaded) =
            profiles_loaded_from(&[(claude(), connected())], report_shown())
        else {
            unreachable!("a profiles read is made");
        };
        let _ = reduce(
            &mut state,
            AgentsIntent::ProfilesLoaded(crate::types::LoadedProfiles {
                saved: None,
                ..loaded
            }),
        );

        assert!(keyring_need_actions(&state).is_empty());
    }

    #[test]
    fn the_parts_and_services_of_the_plugins_not_allowed_are_named() {
        let registry = registry_with(vec![keeper(), vault()]);

        let all = SavedProfiles::default();
        let example_allowed = allowed();

        assert_eq!(parts_to_allow(&registry, &all), ["Keeper", "Vault"]);
        assert_eq!(
            services_to_allow(&registry, &all),
            ["example-keyring", "vault-keyring"]
        );
        assert_eq!(parts_to_allow(&registry, &example_allowed), ["Vault"]);
        assert_eq!(
            services_to_allow(&registry, &example_allowed),
            ["vault-keyring"]
        );
        assert!(parts_to_allow(&crate::testing::registry(), &all).is_empty());
    }
}
