use std::time::SystemTime;

use otty_agents::{Account, Profile, ProfileId};
use otty_app_domain::mode::Mode;
use otty_app_domain::plugins::PluginsPlace;

use crate::accounts::account_reads::AccountRead;
use crate::accounts::naming::account_name;
use crate::accounts::{
    add_account_dialog, key_dialog, login_tabs, own_login_actions,
};
use crate::event::{AgentsIntent, AgentsOutcome};
use crate::menus::AgentsMenu;
use crate::model::account_card;
use crate::profiles::{profile_actions, profile_dialog, program_version};
use crate::sessions::{new_session_dialog, session_actions, stats_dialog};
use crate::state::AgentsState;
use crate::types::{FolderAsker, LoadedFolder};
use crate::{
    found_report, keyring, menu_actions, need, reads, real_failures,
    remove_dialog, removed_plugin, rename_dialog,
};

/// Reduce an Agents intent into state changes and the outcomes the binary
/// reads. The reducer reads no file and starts no program: it asks for the
/// reads and for the terminal tab with outcomes, which reads and when is
/// decided in `reads.rs`, and each answer is checked for a real failure to
/// tell (`real_failures.rs`). `now` is the time the intent is handled at:
/// it tells what is fresh. `new_profile_id` is the id a profile added
/// with the dialog this intent opens gets.
pub(super) fn reduce(
    state: &mut AgentsState,
    intent: AgentsIntent,
    now: SystemTime,
    new_profile_id: ProfileId,
) -> Vec<AgentsOutcome> {
    match intent {
        AgentsIntent::ModeChanged(Mode::Agents) => {
            reduce(state, AgentsIntent::Enter, now, new_profile_id)
        },
        AgentsIntent::ModeChanged(_) => {
            reduce(state, AgentsIntent::Leave, now, new_profile_id)
        },
        AgentsIntent::Launched { ask, launched } => {
            crate::sessions::launch::launched(ask, launched)
        },
        AgentsIntent::LoadInBackground => reads::start_in_background(state),
        AgentsIntent::Enter => {
            state.set_active(true);
            let mut outcomes = reads::on_open(state, now);
            outcomes.extend(program_version::ask(state));
            outcomes.extend(keyring::give_allowed(state));
            outcomes
        },
        AgentsIntent::Leave => {
            state.set_active(false);
            Vec::new()
        },
        AgentsIntent::Refresh => {
            state.press_refresh();
            reads::load_profiles(state)
        },
        AgentsIntent::PluginsLoading => {
            state.plugins_loading();
            Vec::new()
        },
        AgentsIntent::ReadersChanged(readers) => {
            state.replace_readers(readers);
            // A read on its way used the agents before: another one follows.
            if !state.start_profiles_reload() {
                return Vec::new();
            }
            vec![AgentsOutcome::LoadProfiles]
        },
        AgentsIntent::PluginNotesChanged(notes) => {
            state.set_plugin_notes(notes);
            Vec::new()
        },
        AgentsIntent::OpenPlugin(plugin) => {
            vec![AgentsOutcome::OpenPlugins(PluginsPlace::Plugin(plugin))]
        },
        AgentsIntent::OpenPluginsPage => {
            vec![AgentsOutcome::OpenPlugins(PluginsPlace::List)]
        },
        AgentsIntent::ProfilesLoaded(loaded) => {
            if state.saving().is_read_stale() {
                return crate::saving::drop_stale_read(state);
            }

            let check = real_failures::profiles(loaded.problem.as_ref());
            let mut outcomes = state.told_mut().tell(check);

            let to_read = state.apply_profiles(loaded);
            // A read must follow when the agents setup changed during this
            // one, which may have read it before: a profile just saved and
            // selected may be missing from it, so the selection waits.
            let is_reload_wanted = state.profiles_mut().take_reload_wanted();
            if !is_reload_wanted {
                state.forget_selection_that_left();
            }
            state.select_first_profile_if_none();
            found_report::open_on_first_start(state);

            outcomes
                .extend(to_read.into_iter().map(AgentsOutcome::LoadSessions));
            outcomes.extend(reads::after_profiles(state, now));
            outcomes.extend(program_version::ask(state));
            outcomes.extend(keyring::give_allowed(state));
            if is_reload_wanted {
                outcomes.extend(reads::load_profiles(state));
            }
            outcomes
        },
        AgentsIntent::ProfilesReadStopped => {
            let check = real_failures::profiles_read_stopped();
            let mut outcomes = state.told_mut().tell(check);

            state.profiles_mut().end_stopped_read();
            if state.profiles_mut().take_reload_wanted() {
                outcomes.extend(reads::load_profiles(state));
            }
            outcomes
        },
        AgentsIntent::SessionsLoaded(loaded) => {
            if !is_still_shown(state, &loaded.profile, "sessions") {
                return Vec::new();
            }

            let check = real_failures::sessions(&loaded);
            state.profiles_mut().apply_sessions(loaded);
            state.forget_selection_that_left();
            state.select_first_profile_if_none();

            state.told_mut().tell(check)
        },
        AgentsIntent::SpendLoaded(loaded) => {
            if !is_still_shown(state, &loaded.profile, "tokens") {
                return Vec::new();
            }

            state.profiles_mut().apply_spend(loaded);
            reads::count_at_new_prices(state)
        },
        AgentsIntent::BillLoaded(loaded) => {
            if state.given_keys_of(&loaded.organization)
                != loaded.given.as_slice()
            {
                let name = loaded.organization.name();
                log::debug!(
                    "a bill read with keys no longer given dropped: {name}"
                );
                return Vec::new();
            }

            state.accounts_mut().apply_bill(loaded);
            tell_numbers_not_found_of_shown(state, now)
        },
        AgentsIntent::PricesLoaded(loaded) => {
            let check = real_failures::prices(&loaded);
            state.apply_prices(loaded);

            let mut outcomes = state.told_mut().tell(check);
            outcomes.extend(tell_numbers_not_found_of_shown(state, now));
            outcomes.extend(reads::count_at_new_prices(state));
            outcomes
        },
        AgentsIntent::AccountUsageLoaded(loaded) => {
            let account = loaded.account.clone();
            let name = account_name(state.registry(), state.saved(), &account);
            let check = real_failures::account_usage(&loaded, &name);
            state.accounts_mut().apply_usage(loaded);

            let mut outcomes = state.told_mut().tell(check);
            outcomes
                .extend(tell_numbers_not_found(state, &account, &name, now));
            outcomes.extend(reads::after_account_usage(state));
            outcomes
        },
        AgentsIntent::LimitsTick => reads::on_tick(state),
        AgentsIntent::SelectProject(folder) => {
            state.select_project(folder);
            Vec::new()
        },
        AgentsIntent::SessionSearch(action) => {
            session_actions::search(state, action);
            Vec::new()
        },
        AgentsIntent::SortSessions(column) => {
            state.table_mut().press_sort(column);
            Vec::new()
        },
        AgentsIntent::SelectSession(index) => {
            let _ = session_actions::select(state, index);
            Vec::new()
        },
        AgentsIntent::OpenSession(index) => session_actions::open(state, index),
        AgentsIntent::ContinueSelected => {
            session_actions::continue_selected(state)
        },
        AgentsIntent::OpenSessionMenu(index) => {
            session_actions::open_menu(state, index)
        },
        AgentsIntent::SessionMenu(action) => {
            session_actions::act(state, action)
        },
        AgentsIntent::OpenSessionProfile(index) => {
            session_actions::open_profile(state, index);
            Vec::new()
        },
        AgentsIntent::OpenProjectFolder => {
            session_actions::open_project_folder(state)
        },
        AgentsIntent::ShowProjectStats => stats_dialog::show_project(state),
        AgentsIntent::SessionStatsLoaded(loaded) => {
            stats_dialog::apply_session(state, loaded);
            Vec::new()
        },
        AgentsIntent::ProjectStatsLoaded(loaded) => {
            stats_dialog::apply_project(state, loaded);
            Vec::new()
        },
        AgentsIntent::CloseStats => {
            let _ = state.dialogs_mut().close_stats();
            Vec::new()
        },
        AgentsIntent::NewSession => session_actions::new_session(state),
        AgentsIntent::NewSessionWith(profile) => {
            let _ = state.close_menu();
            session_actions::new_session_with(state, &profile)
        },
        AgentsIntent::OpenNewSessionDialog(folder) => {
            new_session_dialog::open(state, folder)
        },
        AgentsIntent::NewSessionDialog(intent) => {
            new_session_dialog::reduce(state, intent)
        },
        // The answer goes to the dialog that asked; the other one never
        // sees it.
        AgentsIntent::FolderLookedUp(loaded) => {
            apply_folder_lookup(state, loaded);
            Vec::new()
        },
        AgentsIntent::SelectProfile(profile) => {
            state.select_profile(&profile);
            Vec::new()
        },
        AgentsIntent::SelectAllAccounts => {
            state.select_all_accounts();
            Vec::new()
        },
        AgentsIntent::SelectAllProfiles => {
            state.select_all_profiles();
            Vec::new()
        },
        AgentsIntent::SelectAccount(account) => {
            state.select_account(account);
            Vec::new()
        },
        AgentsIntent::OpenPlace(place) => {
            state.open_place(&place);
            Vec::new()
        },
        AgentsIntent::LogIn(profile) => {
            let _ = state.close_menu();
            profile_actions::log_in(state, &profile)
        },
        AgentsIntent::OpenProfileMenu(profile) => {
            menu_actions::open(state, AgentsMenu::Profile(profile))
        },
        AgentsIntent::ProfileMenu(action) => {
            menu_actions::act_on_profile(state, action)
        },
        AgentsIntent::OpenAccountMenu(account) => {
            menu_actions::open(state, AgentsMenu::Account(account))
        },
        AgentsIntent::AccountMenu(action) => {
            menu_actions::act_on_account(state, action)
        },
        AgentsIntent::OpenAllAccountsMenu => {
            menu_actions::open(state, AgentsMenu::AllAccounts)
        },
        AgentsIntent::OpenAllProfilesMenu => {
            menu_actions::open(state, AgentsMenu::AllProfiles)
        },
        AgentsIntent::ShowHiddenAccounts(is_showing) => {
            menu_actions::show_hidden_accounts(state, is_showing);
            Vec::new()
        },
        AgentsIntent::ShowHiddenProfiles(is_showing) => {
            menu_actions::show_hidden_profiles(state, is_showing);
            Vec::new()
        },
        AgentsIntent::ShowFoundReport => {
            menu_actions::show_found_report(state);
            Vec::new()
        },
        AgentsIntent::Rename(intent) => rename_dialog::reduce(state, intent),
        AgentsIntent::PageOpened(result) => menu_actions::page_opened(result),
        AgentsIntent::RemoveProfile(profile) => {
            let _ = state.close_menu();
            remove_dialog::open_for_profile(state, profile);
            Vec::new()
        },
        AgentsIntent::RemoveDialog(intent) => {
            remove_dialog::reduce(state, intent)
        },
        AgentsIntent::OpenAddProfile => {
            profile_dialog::open_add(state, new_profile_id)
        },
        AgentsIntent::KeyDialog(intent) => key_dialog::reduce(state, intent),
        AgentsIntent::EditProfile(profile) => {
            let _ = state.close_menu();
            profile_dialog::open_edit(state, &profile)
        },
        AgentsIntent::ProfileDialog(intent) => {
            profile_dialog::reduce(state, intent)
        },
        AgentsIntent::ProfilesSaved(result) => {
            crate::saving::save_answered(state, result)
        },
        AgentsIntent::VersionLoaded(loaded) => {
            state.profiles_mut().apply_program_version(loaded);
            Vec::new()
        },
        AgentsIntent::KeyringDialog(intent) => keyring::reduce(state, intent),
        AgentsIntent::FoundReport(intent) => {
            found_report::reduce(state, intent)
        },
        AgentsIntent::FixNeed(action) => need::act(state, action),
        AgentsIntent::FixTabOpened(tab_id) => {
            state.watch_fix_tab(tab_id);
            Vec::new()
        },
        AgentsIntent::TabClosed(tab_id) => {
            if let Some(outcomes) = login_tabs::tab_closed(state, tab_id) {
                return outcomes;
            }
            match state.forget_fix_tab(tab_id) {
                true => reads::load_profiles(state),
                false => Vec::new(),
            }
        },
        AgentsIntent::OpenAddAccount => add_account_dialog::open(state),
        AgentsIntent::AddAccount(intent) => {
            add_account_dialog::reduce(state, intent)
        },
        AgentsIntent::OwnLoginPrepared(answer) => {
            add_account_dialog::prepared(state, answer)
        },
        AgentsIntent::OwnLoginFolderMade { login, made } => {
            add_account_dialog::folder_made(state, login, made)
        },
        AgentsIntent::LoginTabOpened { tab_id, login } => {
            state.watch_login_tab(tab_id, login);
            Vec::new()
        },
        AgentsIntent::OwnLoginChecked(checked) => {
            login_tabs::checked(state, checked)
        },
        AgentsIntent::OwnLoginFolderRemoved(result) => {
            login_tabs::folder_removed(result)
        },
        AgentsIntent::LogInAgain(account) => {
            own_login_actions::log_in_again(state, &account)
        },
        AgentsIntent::LogInAgainPrepared(answer) => {
            own_login_actions::log_in_again_prepared(state, answer)
        },
        AgentsIntent::PluginRemoved(plugin) => {
            removed_plugin::forget(state, &plugin)
        },
        AgentsIntent::ToggleAccountsSection => {
            state.toggle_accounts_section();
            Vec::new()
        },
        AgentsIntent::ToggleProfilesSection => {
            state.toggle_profiles_section();
            Vec::new()
        },
        AgentsIntent::ToggleProjectsSection => {
            state.toggle_projects_section();
            Vec::new()
        },
        AgentsIntent::OpenPeriodMenu => open_period_menu(state),
        AgentsIntent::PickPeriod(period) => {
            let _ = state.close_menu();
            state.shown_usage_mut().pick_period(period);
            Vec::new()
        },
        AgentsIntent::ShowUsageTab(tab) => {
            state.shown_usage_mut().show_tab(tab);
            Vec::new()
        },
        AgentsIntent::PickUsageRow(name) => {
            state.shown_usage_mut().pick_row(name);
            Vec::new()
        },
        AgentsIntent::HoverUsageRow(name) => {
            state.shown_usage_mut().hover_row(name);
            Vec::new()
        },
        AgentsIntent::ToggleProjectSearch => {
            if !state.search_mut().toggle() {
                return Vec::new();
            }
            vec![AgentsOutcome::FocusProjectSearch]
        },
        AgentsIntent::ProjectSearchChanged(query) => {
            state.search_mut().set_query(query);
            Vec::new()
        },
        AgentsIntent::ProjectSearchCleared => {
            state.search_mut().clear_or_close();
            Vec::new()
        },
        AgentsIntent::ProjectSearchSubmitted(first) => {
            if let Some(folder) = first {
                state.select_project(folder);
            }
            Vec::new()
        },
        AgentsIntent::OpenFilterMenu => {
            state.open_menu(AgentsMenu::ProjectFilter);
            vec![AgentsOutcome::MenuOpened]
        },
        AgentsIntent::ProjectFilter(change) => {
            state.search_mut().change_filter(change);
            let _ = state.close_menu();
            Vec::new()
        },
        AgentsIntent::OpenNewSessionMenu => {
            session_actions::open_new_session_menu(state)
        },
        AgentsIntent::CloseMenu => {
            let _ = state.close_menu();
            Vec::new()
        },
    }
}

/// Open the period drop-down of the usage block on screen: in a
/// statistics popup its list under it, since no menu shows over a dialog,
/// else the period menu at the pointer.
fn open_period_menu(state: &mut AgentsState) -> Vec<AgentsOutcome> {
    if let Some(dialog) = state.dialogs_mut().stats_mut() {
        dialog.usage_mut().toggle_period_list();
        return Vec::new();
    }

    state.open_menu(AgentsMenu::UsagePeriod);
    vec![AgentsOutcome::MenuOpened]
}

/// Take the answer about a typed folder into the field of the dialog that
/// asked, while it is open and the text is still the one asked about. In
/// the profile dialog a folder that is not there is no error: a new
/// profile may name a new folder.
fn apply_folder_lookup(state: &mut AgentsState, loaded: LoadedFolder) {
    let home = state.env().home().to_path_buf();
    let field = match loaded.query.asker {
        FolderAsker::NewSessionDialog => state
            .dialogs_mut()
            .new_session_mut()
            .map(|dialog| dialog.folder_mut()),
        FolderAsker::ProfileDialog => state
            .dialogs_mut()
            .profile_mut()
            .map(|dialog| dialog.typed_folder_mut()),
    };
    let Some(field) = field else {
        return;
    };

    if !field.apply(loaded, &home) {
        log::debug!("the answer about a folder typed before was dropped");
    }
}

/// Whether `profile` is still shown. The answer of a read of `what` of a
/// profile no longer shown is dropped, and the log says so.
fn is_still_shown(state: &AgentsState, profile: &Profile, what: &str) -> bool {
    if state.profiles().is_shown(profile) {
        return true;
    }

    let name = profile.name();
    log::debug!("agent {what} of a profile no longer shown dropped: {name}");
    false
}

/// Check again, at `now`, every shown account whose latest read could
/// start the agent's program: an answer of the bill or of the list prices
/// may leave numbers that can not show, such as spend at API prices with
/// no prices, so the cards and the notifications end the same whichever
/// answer ends last (review of PR #140).
fn tell_numbers_not_found_of_shown(
    state: &mut AgentsState,
    now: SystemTime,
) -> Vec<AgentsOutcome> {
    let shown: Vec<Account> = state
        .accounts()
        .shown(state.saved())
        .into_iter()
        .cloned()
        .collect();

    let mut outcomes = Vec::new();
    for account in shown {
        let name = account_name(state.registry(), state.saved(), &account);
        outcomes.extend(tell_numbers_not_found(state, &account, &name, now));
    }
    outcomes
}

/// Tell once that the read of `account`, named `name`, found no numbers at
/// `now`, when its latest read could start the agent's program (owner,
/// 2026-12-02). A read while Agents mode was away tells nothing: the
/// read on screen may still find them. A partial reading, a reading of
/// only missing parts, a stale row or a deferred read tell nothing either:
/// only a card that says "Numbers not found" does.
fn tell_numbers_not_found(
    state: &mut AgentsState,
    account: &Account,
    name: &str,
    now: SystemTime,
) -> Vec<AgentsOutcome> {
    let read = state.accounts().reads().of(account);
    if !read.is_some_and(AccountRead::may_start_programs) {
        return Vec::new();
    }

    let card = account_card(state, account, now);
    let Some(check) = real_failures::numbers_not_found(account, name, &card)
    else {
        return Vec::new();
    };

    state.told_mut().tell(check)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use iced::{Point, Size};
    use jiff::tz::TimeZone;
    use otty_agents::{AgentCommand, KeyRef, ProfileStatus};
    use otty_app_i18n::Key;
    use otty_ui_kit::components::context_menu::MenuPlace;

    use super::*;
    use crate::agents_setup::AgentsSetup;
    use crate::sessions::project_filter::ProjectFilterChange;
    use crate::testing::{
        agents, at, bill_loaded, bill_of, chatgpt_login, claude, claude_login,
        claude_work, codex, codex_work, connected, env, five_hour_limits,
        folders, io_failed_text, limits_usage, load_bill, no_files, now,
        open_menu, open_tab, organization, profiles_loaded,
        profiles_with_accounts_loaded, read, reduce, select_project, session,
        sessions_loaded, spend_loaded, spend_of, two_agents_with_sessions,
        usage_loaded, with_accounts, with_agents_setup, with_billed_claude,
        with_profiles,
    };
    use crate::types::{LoadedProfile, LoadedProfiles, LoadedSessions};

    // Reading the profiles and the sessions.

    #[test]
    fn entering_the_mode_reads_the_profiles_once_at_a_time() {
        let mut state =
            AgentsState::new(agents(), crate::testing::registry(), env());

        let entered =
            reduce(&mut state, AgentsIntent::ModeChanged(Mode::Agents));
        let again = reduce(&mut state, AgentsIntent::Refresh);

        assert!(state.is_active());
        assert!(state.profiles().is_loading());
        assert!(!state.profiles().is_loaded());
        assert_eq!(entered, vec![AgentsOutcome::LoadProfiles]);
        assert!(again.is_empty(), "a read is on its way");
    }

    /// Review 8: the agents changed while a read of the profiles was on its
    /// way, which read them with the agents before, so another read
    /// follows it, as at start, when the first read has no agents yet.
    #[test]
    fn readers_changed_during_a_read_reads_the_profiles_again() {
        let mut state =
            AgentsState::new(agents(), crate::testing::registry(), env());
        let _ = reduce(&mut state, AgentsIntent::Enter);

        let changed = reduce(
            &mut state,
            AgentsIntent::ReadersChanged(crate::types::AgentReaders {
                agents: agents(),
                registry: crate::testing::registry(),
                env: env(),
            }),
        );
        let loaded =
            reduce(&mut state, profiles_loaded(&[(claude(), connected())]));

        assert!(changed.is_empty(), "a read is on its way");
        assert!(loaded.contains(&AgentsOutcome::LoadProfiles), "{loaded:?}");
    }

    #[test]
    fn another_mode_leaves_agents_mode() {
        let mut state = with_profiles(&[(claude(), connected())]);

        let left =
            reduce(&mut state, AgentsIntent::ModeChanged(Mode::Terminal));

        assert!(!state.is_active());
        assert!(left.is_empty());
    }

    #[test]
    fn each_shown_profile_has_its_sessions_read_and_its_tokens_after_the_prices()
     {
        let mut state =
            AgentsState::new(agents(), crate::testing::registry(), env());
        let _ = reduce(&mut state, AgentsIntent::Enter);

        let outcomes = reduce(
            &mut state,
            profiles_loaded(&[
                (claude(), connected()),
                (codex(), crate::testing::not_logged_in(&codex())),
                (claude_work(), ProfileStatus::ConfigDirNotFound),
            ]),
        );
        let prices = reduce(
            &mut state,
            crate::testing::prices_loaded(
                crate::testing::prices_answer(
                    &[],
                    Some(crate::testing::fetched_prices(at(1))),
                ),
                at(1),
            ),
        );

        assert_eq!(
            outcomes,
            vec![
                AgentsOutcome::LoadSessions(claude()),
                AgentsOutcome::LoadSessions(codex()),
                AgentsOutcome::LoadPrices { fetch_again: false },
            ],
            "the prices are read for the money of every profile, and the \
             tokens wait for them"
        );
        assert_eq!(
            prices,
            vec![
                AgentsOutcome::LoadSpend(claude()),
                AgentsOutcome::LoadSpend(codex()),
            ],
            "every profile with a config folder has its tokens counted"
        );
        assert!(state.profiles().is_loaded());
        assert!(!state.profiles().is_loading());
        let shown: Vec<_> = state
            .profiles()
            .shown()
            .iter()
            .map(|shown| shown.profile().name())
            .collect();
        assert_eq!(shown, ["Claude Code", "Codex", "Claude Code (Work)"]);
        assert!(state.profiles().shown()[0].is_reading_sessions());
        assert!(!state.profiles().shown()[2].is_reading_sessions());
    }

    #[test]
    fn a_problem_with_the_agents_setup_is_told() {
        let mut state =
            AgentsState::new(agents(), crate::testing::registry(), env());
        let _ = reduce(&mut state, AgentsIntent::Enter);

        let outcomes = reduce(
            &mut state,
            AgentsIntent::ProfilesLoaded(LoadedProfiles {
                accounts: otty_agents::FoundAccounts::default(),
                profiles: Vec::new(),
                hidden_profiles: Vec::new(),
                saved: None,
                problem: Some(crate::AgentsSetupError::new(String::from(
                    "Permission denied",
                ))),
                time_zone: None,
                read_at: at(0),
            }),
        );

        assert_eq!(
            outcomes,
            vec![AgentsOutcome::Failed(io_failed_text(
                Key::TplAgentsProfilesReadFailed,
                "Permission denied"
            ))]
        );
    }

    /// The first read happens at the start of OTTY with the mode away; the
    /// mode then opens on the first profile of the list.
    #[test]
    fn the_first_read_selects_the_first_profile() {
        let mut state =
            AgentsState::new(agents(), crate::testing::registry(), env());
        let _ = reduce(&mut state, AgentsIntent::LoadInBackground);

        let _ = reduce(
            &mut state,
            profiles_loaded(&[(codex(), connected()), (claude(), connected())]),
        );

        assert_eq!(
            state.selected_profile().map(|shown| shown.profile()),
            Some(&codex())
        );
    }

    #[test]
    fn with_no_profile_nothing_is_selected_until_one_is_found() {
        let mut state = with_profiles(&[]);
        let nothing = state.selected_profile().is_none();

        let _ = reduce(&mut state, AgentsIntent::Refresh);
        let _ = reduce(&mut state, profiles_loaded(&[(claude(), connected())]));

        assert!(nothing);
        assert_eq!(
            state.selected_profile().map(|shown| shown.profile()),
            Some(&claude())
        );
    }

    #[test]
    fn a_selected_profile_shows_until_a_project_is_selected() {
        let mut state = with_agents_setup(
            &[(claude(), connected()), (codex(), connected())],
            AgentsSetup::default(),
        );

        let _ = reduce(&mut state, AgentsIntent::SelectProfile(codex()));
        let selected = state
            .selected_profile()
            .map(|shown| shown.profile().clone());
        let _ = reduce(
            &mut state,
            AgentsIntent::SelectProject(PathBuf::from("/work/otty")),
        );

        assert_eq!(selected, Some(codex()));
        assert!(state.selected_profile().is_none());
        assert_eq!(state.selected_folder(), Some(Path::new("/work/otty")));
    }

    #[test]
    fn a_refresh_keeps_the_profile_the_user_selected() {
        let shown = [(claude(), connected()), (codex(), connected())];
        let mut state = with_profiles(&shown);
        let _ = reduce(&mut state, AgentsIntent::SelectProfile(codex()));

        let _ = reduce(&mut state, AgentsIntent::Refresh);
        let _ = reduce(&mut state, profiles_loaded(&shown));

        assert_eq!(
            state.selected_profile().map(|shown| shown.profile()),
            Some(&codex())
        );
    }

    #[test]
    fn a_refresh_keeps_the_project_the_user_selected() {
        let shown = [(claude(), connected()), (codex(), connected())];
        let mut state = two_agents_with_sessions();
        select_project(&mut state, "/work/otty");

        let _ = reduce(&mut state, AgentsIntent::Refresh);
        let _ = reduce(&mut state, profiles_loaded(&shown));

        assert!(state.selected_profile().is_none());
        assert_eq!(state.selected_folder(), Some(Path::new("/work/otty")));
    }

    #[test]
    fn a_selected_profile_that_left_the_list_gives_way_to_the_first_one() {
        let mut state = with_profiles(&[
            (claude(), connected()),
            (claude_work(), connected()),
        ]);
        let _ = reduce(&mut state, AgentsIntent::SelectProfile(claude_work()));

        let _ = reduce(&mut state, AgentsIntent::Refresh);
        let _ = reduce(&mut state, profiles_loaded(&[(claude(), connected())]));

        assert_eq!(
            state.selected_profile().map(|shown| shown.profile()),
            Some(&claude())
        );
    }

    /// `/work/site` has only a session of Claude Code, which a later read
    /// no longer finds.
    #[test]
    fn a_selected_project_that_left_the_list_gives_way_to_the_first_profile() {
        let mut state = two_agents_with_sessions();
        select_project(&mut state, "/work/site");

        read(
            &mut state,
            &claude(),
            vec![session("c1", "/work/otty", 100)],
        );

        assert_eq!(state.selected_folder(), None);
        assert_eq!(
            state.selected_profile().map(|shown| shown.profile()),
            Some(&claude())
        );
    }

    /// A save selected its new profile while an older read was on its way:
    /// that read may not have it yet, so the selection waits for the read
    /// that follows.
    #[test]
    fn a_profile_selected_before_it_is_read_stays_until_the_read_after_it() {
        let mut state = with_profiles(&[(claude(), connected())]);
        let _ = reduce(&mut state, AgentsIntent::Refresh);
        state.select_profile_id(claude_work().id().clone());
        let _ = state.profiles_mut().start_reload();

        let older =
            reduce(&mut state, profiles_loaded(&[(claude(), connected())]));
        let kept = state.selected_profile().is_none();
        let _ = reduce(
            &mut state,
            profiles_loaded(&[
                (claude(), connected()),
                (claude_work(), connected()),
            ]),
        );

        assert!(older.contains(&AgentsOutcome::LoadProfiles));
        assert!(kept, "the new profile is not shown yet");
        assert_eq!(
            state.selected_profile().map(|shown| shown.profile()),
            Some(&claude_work())
        );
    }

    #[test]
    fn loaded_sessions_become_the_projects_list() {
        let state = two_agents_with_sessions();

        assert_eq!(
            folders(&state),
            [Path::new("/work/site"), Path::new("/work/otty")]
        );
        let otty = &state.profiles().projects()[1];
        let ids: Vec<_> = otty
            .sessions()
            .iter()
            .map(|entry| entry.session().id().as_str())
            .collect();
        assert_eq!(ids, ["x1", "c1"]);
        assert_eq!(otty.sessions()[0].profile(), &codex());
        assert!(!state.profiles().shown()[0].is_reading_sessions());
    }

    #[test]
    fn a_failure_of_one_profile_keeps_the_other_profiles_sessions() {
        let mut state =
            with_profiles(&[(claude(), connected()), (codex(), connected())]);
        read(
            &mut state,
            &claude(),
            vec![session("c1", "/work/otty", 100)],
        );

        let _ = reduce(
            &mut state,
            AgentsIntent::SessionsLoaded(LoadedSessions {
                profile: codex(),
                sessions: crate::types::SessionsRead::Failed(vec![no_files()]),
                missing_folders: Vec::new(),
            }),
        );

        assert_eq!(folders(&state), [Path::new("/work/otty")]);
        assert_eq!(state.profiles().shown()[0].failures(), None);
        assert_eq!(
            state.profiles().shown()[1].failures(),
            Some(&[no_files()][..])
        );
        assert!(!state.profiles().shown()[1].is_reading_sessions());
    }

    #[test]
    fn a_failed_read_keeps_the_sessions_read_before() {
        let mut state = with_profiles(&[(claude(), connected())]);
        read(
            &mut state,
            &claude(),
            vec![session("c1", "/work/otty", 100)],
        );

        let _ = reduce(&mut state, AgentsIntent::Refresh);
        let _ = reduce(&mut state, profiles_loaded(&[(claude(), connected())]));
        assert_eq!(folders(&state), [Path::new("/work/otty")]);
        let _ = reduce(
            &mut state,
            AgentsIntent::SessionsLoaded(LoadedSessions {
                profile: claude(),
                sessions: crate::types::SessionsRead::Failed(vec![no_files()]),
                missing_folders: Vec::new(),
            }),
        );

        assert_eq!(folders(&state), [Path::new("/work/otty")]);
        assert!(state.profiles().shown()[0].failures().is_some());
    }

    #[test]
    fn an_agent_that_can_not_list_sessions_has_none_and_no_failure() {
        let mut state = with_profiles(&[(claude(), connected())]);

        let _ = reduce(
            &mut state,
            AgentsIntent::SessionsLoaded(LoadedSessions {
                profile: claude(),
                sessions: crate::types::SessionsRead::NoWay,
                missing_folders: Vec::new(),
            }),
        );

        assert!(state.profiles().projects().is_empty());
        assert_eq!(state.profiles().shown()[0].failures(), None);
        assert!(!state.profiles().shown()[0].is_reading_sessions());
    }

    #[test]
    fn sessions_of_a_profile_no_longer_shown_are_dropped() {
        let mut state = with_profiles(&[(claude(), connected())]);

        let _ = reduce(
            &mut state,
            sessions_loaded(&codex(), vec![session("x1", "/work/otty", 1)]),
        );

        assert!(state.profiles().projects().is_empty());
    }

    // Reading the usage of the accounts.

    /// Claude Code with the Claude login, Codex with the ChatGPT login and
    /// a second Codex nobody is logged in with.
    fn with_two_logins() -> AgentsState {
        with_accounts(
            &[
                (claude(), connected(), vec![claude_login()]),
                (codex(), connected(), vec![chatgpt_login()]),
                (
                    codex_work(),
                    crate::testing::not_logged_in(&codex_work()),
                    Vec::new(),
                ),
            ],
            AgentsSetup::default(),
        )
    }

    #[test]
    fn the_tick_reads_the_accounts_again_unless_a_read_is_on_its_way() {
        let mut state = with_two_logins();

        let while_reading = reduce(&mut state, AgentsIntent::LimitsTick);
        let _ = reduce(
            &mut state,
            usage_loaded(
                &claude_login(),
                Ok(limits_usage(five_hour_limits(42.0))),
                at(10),
            ),
        );
        let after_one_answer = reduce(&mut state, AgentsIntent::LimitsTick);

        assert!(while_reading.is_empty(), "both reads are on their way");
        assert_eq!(
            after_one_answer,
            vec![AgentsOutcome::LoadAccountUsage {
                account: claude_login(),
                given: Vec::new(),
                may_start_programs: true,
            }]
        );
    }

    #[test]
    fn the_usage_are_kept_by_their_account_and_survive_a_refresh() {
        let mut state = with_two_logins();
        let _ = reduce(
            &mut state,
            usage_loaded(
                &chatgpt_login(),
                Ok(limits_usage(five_hour_limits(42.0))),
                at(10),
            ),
        );

        let _ = reduce(&mut state, AgentsIntent::Refresh);
        let refreshed = reduce(
            &mut state,
            profiles_with_accounts_loaded(
                &[
                    (claude(), connected(), vec![claude_login()]),
                    (codex(), connected(), vec![chatgpt_login()]),
                ],
                AgentsSetup::default(),
            ),
        );

        let read_at = |account: &otty_agents::Account| {
            state
                .accounts()
                .usage_of(account, state.registry())
                .and_then(|read| read.readings().read_at())
        };
        assert_eq!(read_at(&claude_login()), None);
        assert_eq!(read_at(&chatgpt_login()), Some(at(10)));
        assert!(
            crate::testing::asks_usage_of(&refreshed, &chatgpt_login()),
            "Refresh reads the account again"
        );
        assert!(
            !crate::testing::asks_usage_of(&refreshed, &claude_login()),
            "a read is still on its way"
        );
    }

    // Counting the tokens.

    #[test]
    fn the_tokens_are_kept_by_their_profile_and_counted_again_on_refresh() {
        let mut state =
            with_profiles(&[(claude(), connected()), (codex(), connected())]);
        let _ = reduce(
            &mut state,
            crate::testing::prices_loaded(
                crate::testing::prices_answer(
                    &[],
                    Some(crate::testing::fetched_prices(at(1))),
                ),
                at(1),
            ),
        );

        let _ = reduce(
            &mut state,
            spend_loaded(
                &codex(),
                crate::types::SpendCount::Counted(spend_of(10, 300)),
                at(10),
            ),
        );
        let _ = reduce(&mut state, AgentsIntent::Refresh);
        let refreshed = reduce(
            &mut state,
            profiles_loaded(&[(claude(), connected()), (codex(), connected())]),
        );

        assert_eq!(state.profiles().shown()[0].spend().last_good(), None);
        assert_eq!(
            state.profiles().shown()[1].spend().last_good(),
            Some((&spend_of(10, 300), at(10)))
        );
        assert!(
            refreshed.contains(&AgentsOutcome::LoadSpend(codex())),
            "Refresh counts the tokens again"
        );
        assert!(
            !refreshed.contains(&AgentsOutcome::LoadSpend(claude())),
            "a count is still on its way"
        );
    }

    /// A read of the profiles that stopped before it answered keeps the
    /// profiles shown, tells why, and lets the next read start.
    #[test]
    fn a_profiles_read_that_stopped_keeps_the_profiles_and_tells_why() {
        let mut state = with_profiles(&[(claude(), connected())]);
        let started = reduce(&mut state, AgentsIntent::Refresh);

        let stopped = reduce(&mut state, AgentsIntent::ProfilesReadStopped);
        let again = reduce(&mut state, AgentsIntent::Refresh);

        let told = otty_app_i18n::with_error(
            otty_app_i18n::Key::TplAgentsProfilesReadFailed,
            otty_app_i18n::t(otty_app_i18n::Key::AgentsReadStopped),
        );
        assert!(started.contains(&AgentsOutcome::LoadProfiles));
        assert_eq!(stopped, vec![AgentsOutcome::Failed(told)]);
        assert_eq!(state.profiles().shown().len(), 1);
        assert_eq!(state.profiles().shown()[0].profile(), &claude());
        assert!(again.contains(&AgentsOutcome::LoadProfiles));
    }

    /// The first read at the start of OTTY stopped before any answer: the
    /// profiles stay unread, so the mode shows that they load and not that
    /// there is no agent, and opening the mode reads them again.
    #[test]
    fn a_first_profiles_read_that_stopped_leaves_them_unread() {
        let mut state =
            AgentsState::new(agents(), crate::testing::registry(), env());
        let _ = reduce(&mut state, AgentsIntent::LoadInBackground);

        let _ = reduce(&mut state, AgentsIntent::ProfilesReadStopped);
        let is_loaded = state.profiles().is_loaded();
        let entered = reduce(&mut state, AgentsIntent::Enter);

        assert!(!is_loaded);
        assert!(!state.profiles().are_fresh(crate::testing::real_now()));
        assert_eq!(entered, vec![AgentsOutcome::LoadProfiles]);
    }

    /// Only the name of a profile changed: it is the same profile, so its
    /// projects and tokens stay on screen through the reload.
    #[test]
    fn a_renamed_profile_keeps_what_was_read_of_it() {
        let renamed = Profile::default_for(
            claude().agent().clone(),
            "Claude Code (Home)",
            claude().config_dir().to_path_buf(),
        );
        let mut state = with_profiles(&[(claude(), connected())]);
        read(
            &mut state,
            &claude(),
            vec![session("c1", "/work/otty", 100)],
        );
        let _ = reduce(
            &mut state,
            spend_loaded(
                &claude(),
                crate::types::SpendCount::Counted(spend_of(1, 2)),
                at(10),
            ),
        );

        let _ = reduce(&mut state, AgentsIntent::Refresh);
        let _ = reduce(
            &mut state,
            profiles_loaded(&[(renamed.clone(), connected())]),
        );

        let shown = &state.profiles().shown()[0];
        assert_eq!(shown.profile(), &renamed);
        assert_eq!(folders(&state), [Path::new("/work/otty")]);
        assert_eq!(shown.spend().last_good(), Some((&spend_of(1, 2), at(10))));
    }

    /// A read asked for before the profile was renamed still lands on it,
    /// and no second read of the same kind is asked for.
    #[test]
    fn a_read_on_its_way_lands_after_the_profile_was_renamed() {
        let renamed = Profile::default_for(
            claude().agent().clone(),
            "Claude Code (Home)",
            claude().config_dir().to_path_buf(),
        );
        let mut state = with_profiles(&[(claude(), connected())]);

        let _ = reduce(&mut state, AgentsIntent::Refresh);
        let reloaded = reduce(
            &mut state,
            profiles_loaded(&[(renamed.clone(), connected())]),
        );
        read(
            &mut state,
            &claude(),
            vec![session("c1", "/work/otty", 100)],
        );

        assert!(
            !reloaded.contains(&AgentsOutcome::LoadSessions(renamed)),
            "a read is on its way"
        );
        assert_eq!(folders(&state), [Path::new("/work/otty")]);
        assert!(!state.profiles().shown()[0].is_reading_sessions());
    }

    /// A new admin key reads another organization's bill: the bill of the
    /// old key is forgotten, even when its answer comes late.
    #[test]
    fn a_new_given_key_forgets_the_bill_of_the_old_one() {
        let other_key = KeyRef::EnvVar(String::from("OTHER_ORG_KEY"));
        let mut state = with_billed_claude();
        let _ = reduce(&mut state, bill_loaded(Ok(bill_of(12, 3))));
        let _ = reduce(&mut state, AgentsIntent::LimitsTick);

        let _ = reduce(&mut state, AgentsIntent::Refresh);
        let reloaded = reduce(
            &mut state,
            profiles_with_accounts_loaded(
                &[(claude(), connected(), vec![organization()])],
                AgentsSetup::default().with_given_key_of(
                    &organization(),
                    "admin",
                    Some(other_key.clone()),
                ),
            ),
        );
        let late = reduce(&mut state, bill_loaded(Ok(bill_of(1, 2))));

        assert!(reloaded.contains(&AgentsOutcome::LoadBill {
            organization: organization(),
            given: vec![otty_agents::GivenKey::new("admin", other_key)],
        }));
        assert!(late.is_empty(), "the bill of the old key is dropped");
        assert_eq!(bill_answer(&state), None);
    }

    #[test]
    fn the_time_zone_read_with_the_profiles_is_kept_until_known_again() {
        let mut state =
            AgentsState::new(agents(), crate::testing::registry(), env());
        let _ = reduce(&mut state, AgentsIntent::Enter);
        let moscow = crate::testing::moscow();
        let read = |time_zone: Option<TimeZone>| {
            AgentsIntent::ProfilesLoaded(LoadedProfiles {
                accounts: otty_agents::FoundAccounts::default(),
                profiles: Vec::new(),
                hidden_profiles: Vec::new(),
                saved: None,
                problem: None,
                time_zone,
                read_at: at(0),
            })
        };
        let before = state.time_zone().cloned();

        let _ = reduce(&mut state, read(Some(moscow.clone())));
        let _ = reduce(&mut state, read(None));

        assert_eq!(before, None, "not known before the first read");
        assert_eq!(state.time_zone(), Some(&moscow));
    }

    #[test]
    fn the_tick_of_the_limits_does_not_count_the_tokens() {
        let mut state = with_profiles(&[(claude(), connected())]);
        let _ = reduce(
            &mut state,
            spend_loaded(
                &claude(),
                crate::types::SpendCount::Counted(spend_of(1, 2)),
                at(10),
            ),
        );

        let ticked = reduce(&mut state, AgentsIntent::LimitsTick);

        assert!(!ticked.contains(&AgentsOutcome::LoadSpend(claude())));
    }

    // Reading the bill.

    /// The bill of the [`organization`] as it was read.
    fn bill_answer(state: &AgentsState) -> Option<otty_agents::Bill> {
        state
            .accounts()
            .reads()
            .of(&organization())
            .and_then(|read| read.bill().answer().cloned())
    }

    #[test]
    fn an_organization_found_in_two_profiles_has_its_bill_read_once() {
        let mut state =
            AgentsState::new(agents(), crate::testing::registry(), env());
        let _ = reduce(&mut state, AgentsIntent::Enter);

        let outcomes = reduce(
            &mut state,
            profiles_with_accounts_loaded(
                &[
                    (claude(), connected(), vec![organization()]),
                    (claude_work(), connected(), Vec::new()),
                    (codex(), connected(), vec![organization()]),
                ],
                crate::testing::saved_with_given_key(),
            ),
        );

        let bills: Vec<_> = outcomes
            .iter()
            .filter_map(crate::testing::bill_read_of)
            .collect();
        assert_eq!(
            bills,
            [organization().key().clone()],
            "one organization, one read, whatever profiles it was found in"
        );
    }

    #[test]
    fn the_bill_is_kept_by_its_organization_and_read_again_on_the_tick() {
        let mut state = with_billed_claude();
        let while_reading = reduce(&mut state, AgentsIntent::LimitsTick);

        let applied = reduce(&mut state, bill_loaded(Ok(bill_of(12, 3))));
        let ticked = reduce(&mut state, AgentsIntent::LimitsTick);

        assert!(while_reading.is_empty(), "a read is on its way");
        assert!(applied.is_empty());
        assert_eq!(bill_answer(&state), Some(bill_of(12, 3)));
        assert_eq!(ticked, vec![load_bill()]);
    }

    #[test]
    fn a_bill_of_an_organization_no_longer_listed_is_dropped() {
        let mut state = with_accounts(
            &[(claude(), connected(), Vec::new())],
            crate::testing::saved_with_given_key(),
        );

        let outcomes = reduce(&mut state, bill_loaded(Ok(bill_of(1, 2))));

        assert!(outcomes.is_empty());
        assert_eq!(bill_answer(&state), None);
    }

    #[test]
    fn tokens_of_a_profile_no_longer_shown_are_dropped() {
        let mut state = with_profiles(&[(claude(), connected())]);

        let outcomes = reduce(
            &mut state,
            spend_loaded(
                &codex(),
                crate::types::SpendCount::Counted(spend_of(1, 2)),
                at(10),
            ),
        );

        assert!(outcomes.is_empty());
        assert_eq!(state.profiles().shown()[0].spend().last_good(), None);
    }

    #[test]
    fn usage_of_an_account_no_longer_listed_are_dropped() {
        let mut state = with_profiles(&[(claude(), connected())]);

        let outcomes = reduce(
            &mut state,
            usage_loaded(
                &chatgpt_login(),
                Ok(limits_usage(five_hour_limits(42.0))),
                at(10),
            ),
        );

        assert!(outcomes.is_empty());
        assert!(state.accounts().reads().of(&chatgpt_login()).is_none());
    }

    #[test]
    fn profiles_read_again_replace_the_old_ones() {
        let mut state = two_agents_with_sessions();

        let _ = reduce(&mut state, AgentsIntent::Refresh);
        let outcomes = reduce(
            &mut state,
            AgentsIntent::ProfilesLoaded(LoadedProfiles {
                accounts: otty_agents::FoundAccounts::default(),
                profiles: vec![LoadedProfile {
                    profile: codex(),
                    status: connected(),
                    version: Some(String::from(
                        crate::testing::SESSION_VERSION,
                    )),
                }],
                hidden_profiles: Vec::new(),
                saved: Some(crate::AgentsSetup::default()),
                problem: None,
                time_zone: None,
                read_at: at(0),
            }),
        );

        assert_eq!(outcomes, vec![AgentsOutcome::LoadSessions(codex())]);
        assert_eq!(folders(&state), [Path::new("/work/otty")]);
        assert!(state.profiles().shown()[0].is_reading_sessions());
    }

    // The sections, the search field and the menus of the left panel.

    fn place() -> MenuPlace {
        MenuPlace::new(Point::new(120.0, 300.0), Size::new(1200.0, 800.0))
    }

    #[test]
    fn the_more_button_opens_the_profile_menu_and_its_items_close_it() {
        let mut state = with_profiles(&[(
            claude_work(),
            crate::testing::not_logged_in(&claude_work()),
        )]);
        state.set_pointer(place());
        let open = |state: &mut AgentsState| {
            reduce(state, AgentsIntent::OpenProfileMenu(claude_work()))
        };

        let opened = open(&mut state);
        let menu = open_menu(&state);
        let _ = reduce(&mut state, AgentsIntent::EditProfile(claude_work()));
        let after_edit = open_menu(&state);
        let is_editing = state.dialogs().profile().is_some();
        let _ = reduce(
            &mut state,
            AgentsIntent::ProfileDialog(
                crate::profiles::profile_dialog::ProfileDialogIntent::Cancelled,
            ),
        );
        let _ = open(&mut state);
        let logged_in = reduce(&mut state, AgentsIntent::LogIn(claude_work()));
        let after_log_in = open_menu(&state);
        let _ = open(&mut state);
        let _ = reduce(&mut state, AgentsIntent::RemoveProfile(claude_work()));

        assert_eq!(opened, vec![AgentsOutcome::MenuOpened]);
        assert_eq!(menu, Some(AgentsMenu::Profile(claude_work())));
        assert_eq!(after_edit, None);
        assert!(is_editing);
        assert!(matches!(
            logged_in.as_slice(),
            [AgentsOutcome::OpenFixTab { .. }]
        ));
        assert_eq!(after_log_in, None);
        assert_eq!(open_menu(&state), None);
        assert_eq!(
            state.dialogs().removal(),
            Some(&crate::remove_dialog::Removal::Profile(claude_work()))
        );
    }

    #[test]
    fn each_section_opens_and_closes_on_its_own() {
        let mut state = two_agents_with_sessions();
        assert!(state.is_profiles_open());
        assert!(state.is_projects_open());

        let _ = reduce(&mut state, AgentsIntent::ToggleProfilesSection);
        assert!(!state.is_profiles_open());
        assert!(state.is_projects_open());

        let _ = reduce(&mut state, AgentsIntent::ToggleProjectsSection);
        let _ = reduce(&mut state, AgentsIntent::ToggleProfilesSection);
        assert!(state.is_profiles_open());
        assert!(!state.is_projects_open());
    }

    #[test]
    fn the_accounts_section_opens_and_closes_on_its_own() {
        let mut state = two_agents_with_sessions();
        assert!(state.is_accounts_open());

        let _ = reduce(&mut state, AgentsIntent::ToggleAccountsSection);
        assert!(!state.is_accounts_open());
        assert!(state.is_profiles_open());
        assert!(state.is_projects_open());

        let _ = reduce(&mut state, AgentsIntent::ToggleAccountsSection);
        assert!(state.is_accounts_open());
    }

    /// One thing is selected at a time: All accounts, All profiles, an
    /// account, a profile or a project.
    #[test]
    fn each_selection_takes_the_place_of_the_one_before() {
        let mut state = with_accounts(
            &[(claude(), connected(), vec![organization()])],
            AgentsSetup::default(),
        );

        let _ = reduce(&mut state, AgentsIntent::SelectAllAccounts);
        let all_accounts = (
            state.is_all_accounts_selected(),
            state.selected_profile().is_some(),
        );
        let _ = reduce(&mut state, AgentsIntent::SelectAllProfiles);
        let all_profiles = (
            state.is_all_accounts_selected(),
            state.is_all_profiles_selected(),
        );
        let _ = reduce(&mut state, AgentsIntent::SelectAccount(organization()));

        assert_eq!(all_accounts, (true, false));
        assert_eq!(all_profiles, (false, true));
        assert!(!state.is_all_profiles_selected());
        assert_eq!(
            state
                .selected_account()
                .map(|account| account.provider().clone()),
            Some(otty_agents::ProviderId::new("anthropic"))
        );
    }

    /// An account that is no longer found leaves the selection empty, so
    /// the first profile takes its place.
    #[test]
    fn an_account_no_longer_found_gives_its_place_to_the_first_profile() {
        let mut state = with_accounts(
            &[(claude(), connected(), vec![organization()])],
            AgentsSetup::default(),
        );
        let _ = reduce(&mut state, AgentsIntent::SelectAccount(organization()));

        let _ = reduce(&mut state, profiles_loaded(&[(claude(), connected())]));

        assert_eq!(state.selected_account(), None);
        assert_eq!(
            state.selected_profile().map(|shown| shown.profile()),
            Some(&claude())
        );
    }

    #[test]
    fn the_search_button_opens_the_field_with_the_focus_and_closes_it() {
        let mut state = two_agents_with_sessions();

        let opened = reduce(&mut state, AgentsIntent::ToggleProjectSearch);
        assert_eq!(opened, vec![AgentsOutcome::FocusProjectSearch]);
        assert!(state.search().is_open());

        let closed = reduce(&mut state, AgentsIntent::ToggleProjectSearch);
        assert!(closed.is_empty());
        assert!(!state.search().is_open());
    }

    #[test]
    fn typing_filters_the_projects_at_once() {
        let mut state = two_agents_with_sessions();
        let _ = reduce(&mut state, AgentsIntent::ToggleProjectSearch);

        let _ = reduce(
            &mut state,
            AgentsIntent::ProjectSearchChanged(String::from("SIT")),
        );

        assert_eq!(state.search().query(), "SIT");
        let shown: Vec<&Path> = state
            .search()
            .shown(
                state.profiles().projects(),
                state.env().home(),
                |_| false,
                now(),
            )
            .iter()
            .map(|project| project.folder())
            .collect();
        assert_eq!(shown, [Path::new("/work/site")]);
    }

    #[test]
    fn enter_in_the_search_selects_the_first_project_shown_or_nothing() {
        let mut state = two_agents_with_sessions();
        let _ = reduce(&mut state, AgentsIntent::ToggleProjectSearch);

        let none =
            reduce(&mut state, AgentsIntent::ProjectSearchSubmitted(None));
        let nothing_selected = state.selected_folder().is_none();
        let first = reduce(
            &mut state,
            AgentsIntent::ProjectSearchSubmitted(Some(PathBuf::from(
                "/work/otty",
            ))),
        );

        assert!(none.is_empty());
        assert!(nothing_selected);
        assert!(first.is_empty());
        assert_eq!(state.selected_folder(), Some(Path::new("/work/otty")));
        assert!(state.search().is_open(), "the search stays");
    }

    #[test]
    fn esc_clears_the_text_and_esc_on_an_empty_field_closes_it() {
        let mut state = two_agents_with_sessions();
        let _ = reduce(&mut state, AgentsIntent::ToggleProjectSearch);
        let _ = reduce(
            &mut state,
            AgentsIntent::ProjectSearchChanged(String::from("otty")),
        );

        let _ = reduce(&mut state, AgentsIntent::ProjectSearchCleared);
        assert_eq!(state.search().query(), "");
        assert!(state.search().is_open(), "the first Esc only clears");

        let _ = reduce(&mut state, AgentsIntent::ProjectSearchCleared);
        assert!(!state.search().is_open(), "the second Esc closes");
    }

    #[test]
    fn a_closed_field_keeps_its_text_and_choices_and_hides_no_project() {
        let mut state = two_agents_with_sessions();
        let _ = reduce(&mut state, AgentsIntent::ToggleProjectSearch);
        let _ = reduce(
            &mut state,
            AgentsIntent::ProjectSearchChanged(String::from("site")),
        );
        let _ = reduce(
            &mut state,
            AgentsIntent::ProjectFilter(ProjectFilterChange::SortByName(true)),
        );

        let _ = reduce(&mut state, AgentsIntent::ToggleProjectSearch);
        let shown = state.search().shown(
            state.profiles().projects(),
            state.env().home(),
            |_| false,
            now(),
        );
        assert_eq!(shown.len(), 2);

        let _ = reduce(&mut state, AgentsIntent::ToggleProjectSearch);
        assert_eq!(state.search().query(), "site");
        assert!(state.search().filter().is_sorted_by_name());
    }

    /// Owner, 2026-11-23: with the funnel menu open, a press on the
    /// period drop-down opens its menu in place of it, and a press on the
    /// drop-down of the open menu closes it.
    #[test]
    fn the_period_drop_down_opens_its_menu_and_a_second_press_closes_it() {
        let mut state = two_agents_with_sessions();
        let _ = reduce(&mut state, AgentsIntent::OpenFilterMenu);

        let _ = reduce(&mut state, AgentsIntent::OpenPeriodMenu);
        let switched = open_menu(&state);
        let _ = reduce(&mut state, AgentsIntent::OpenPeriodMenu);

        assert_eq!(switched, Some(AgentsMenu::UsagePeriod));
        assert_eq!(open_menu(&state), None);
    }

    #[test]
    fn the_funnel_menu_opens_at_the_pointer_and_a_choice_closes_it() {
        let mut state = two_agents_with_sessions();
        let _ = reduce(&mut state, AgentsIntent::ToggleProjectSearch);
        state.set_pointer(place());

        let opened = reduce(&mut state, AgentsIntent::OpenFilterMenu);
        assert_eq!(opened, vec![AgentsOutcome::MenuOpened]);
        assert_eq!(open_menu(&state), Some(AgentsMenu::ProjectFilter));
        assert_eq!(state.menu().map(|open| open.place()), Some(place()));

        let _ = reduce(
            &mut state,
            AgentsIntent::ProjectFilter(ProjectFilterChange::Agent(Some(
                crate::testing::codex_id(),
            ))),
        );

        assert_eq!(open_menu(&state), None);
        assert_eq!(
            state.search().filter().agent(),
            Some(&crate::testing::codex_id())
        );
    }

    #[test]
    fn the_cross_of_a_chip_turns_its_choice_off() {
        let mut state = two_agents_with_sessions();
        let _ = reduce(&mut state, AgentsIntent::ToggleProjectSearch);
        for change in [
            ProjectFilterChange::RecentOnly(true),
            ProjectFilterChange::MissingOnly(true),
        ] {
            let _ = reduce(&mut state, AgentsIntent::ProjectFilter(change));
        }

        let _ = reduce(
            &mut state,
            AgentsIntent::ProjectFilter(ProjectFilterChange::RecentOnly(false)),
        );
        assert!(!state.search().filter().is_recent_only());
        assert!(state.search().filter().is_missing_only());

        let _ = reduce(
            &mut state,
            AgentsIntent::ProjectFilter(ProjectFilterChange::ClearAll),
        );
        assert!(!state.search().filter().is_any_on());
    }

    #[test]
    fn a_menu_closes_on_close_menu_and_when_the_mode_is_left() {
        let mut state = two_agents_with_sessions();

        let _ = reduce(&mut state, AgentsIntent::OpenFilterMenu);
        let _ = reduce(&mut state, AgentsIntent::CloseMenu);
        assert_eq!(open_menu(&state), None);

        let _ = reduce(&mut state, AgentsIntent::OpenFilterMenu);
        let _ = reduce(&mut state, AgentsIntent::Leave);
        assert_eq!(open_menu(&state), None);
    }

    #[test]
    fn the_new_session_menu_needs_a_project_that_can_start_a_session() {
        let mut state = two_agents_with_sessions();

        let without_project =
            reduce(&mut state, AgentsIntent::OpenNewSessionMenu);
        assert!(without_project.is_empty());
        assert_eq!(open_menu(&state), None);

        select_project(&mut state, "/work/site");
        let opened = reduce(&mut state, AgentsIntent::OpenNewSessionMenu);
        assert_eq!(opened, vec![AgentsOutcome::MenuOpened]);
        assert_eq!(open_menu(&state), Some(AgentsMenu::NewSession));

        let started = crate::testing::reduce_launched(
            &mut state,
            AgentsIntent::NewSessionWith(codex()),
        );
        assert_eq!(
            started,
            vec![open_tab("Codex", "/work/site", AgentCommand::new("codex"))]
        );
        assert_eq!(open_menu(&state), None);
    }

    #[test]
    fn selecting_a_row_of_the_filtered_list_keeps_the_search() {
        let mut state = two_agents_with_sessions();
        let _ = reduce(&mut state, AgentsIntent::ToggleProjectSearch);
        let _ = reduce(
            &mut state,
            AgentsIntent::ProjectSearchChanged(String::from("otty")),
        );

        select_project(&mut state, "/work/otty");
        let _ = reduce(&mut state, AgentsIntent::SelectProfile(claude()));
        select_project(&mut state, "/work/otty");

        assert_eq!(
            state.selected_project().map(|project| project.folder()),
            Some(Path::new("/work/otty"))
        );
        assert!(state.search().is_open());
        assert_eq!(state.search().query(), "otty");
    }

    /// Issue 28: Manage plugins… of the card with no agent part opens
    /// Plugins mode with nothing selected.
    #[test]
    fn manage_plugins_opens_the_plugins_page() {
        let mut state =
            AgentsState::new(agents(), crate::testing::registry(), env());

        let outcomes = reduce(&mut state, AgentsIntent::OpenPluginsPage);

        assert_eq!(
            outcomes,
            vec![AgentsOutcome::OpenPlugins(PluginsPlace::List)]
        );
    }

    /// Issue 01 of spec 2026-11-25-agents-review: a press on a
    /// notification with a place opens the page of that profile or
    /// account; a place no longer listed changes nothing.
    #[test]
    fn a_place_of_a_notification_opens_its_profile_or_account() {
        use otty_app_domain::place::AppPlace;

        let mut state = with_accounts(
            &[
                (codex(), connected(), vec![chatgpt_login()]),
                (codex_work(), connected(), Vec::new()),
            ],
            AgentsSetup::default(),
        );
        let work = AppPlace::AgentsProfile {
            profile: codex_work().id().as_str().to_string(),
        };
        let login = AppPlace::AgentsAccount {
            plugin: chatgpt_login().plugin().to_string(),
            account: chatgpt_login().key().id().to_string(),
        };
        let gone = AppPlace::AgentsProfile {
            profile: String::from("default:cursor"),
        };

        let _ = reduce(&mut state, AgentsIntent::OpenPlace(work));
        let profile = state
            .selected_profile()
            .map(|shown| shown.profile().clone());
        let _ = reduce(&mut state, AgentsIntent::OpenPlace(login));
        let account = state.selected_account().cloned();
        let _ = reduce(&mut state, AgentsIntent::OpenPlace(gone));

        assert_eq!(profile, Some(codex_work()));
        assert_eq!(account, Some(chatgpt_login()));
        assert_eq!(state.selected_account(), Some(&chatgpt_login()));
    }
}
