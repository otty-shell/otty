//! What Plugins mode does with each intent: which plugin it selects and
//! which dialog it shows, what it asks `otty-app-plugins-io` to do, what it
//! tells the binary when the installed plugins change, and the
//! notifications of what Reload, Check for updates and an update did
//! (issue 35). While a work the user asked for runs, it keeps the step the
//! work reached, until the answer comes (issue 27 of spec
//! 2026-11-23-accounts-apart-from-profiles).

use otty_app_domain::folder_path::typed_path;
use otty_app_domain::place::AppPlace;
use otty_app_domain::plugin_load::{LoadFailure, PluginLoadFailure};
use otty_app_domain::plugins::PluginsPlace;
use otty_app_domain::web_page::{PageOpenError, WebPage};
use otty_app_i18n::{self as i18n, Key};
use otty_plugin_manifest::PartRef;
use otty_plugin_types::{InstallError, UpdateOutcome, UpdateReport};
use otty_ui_kit::components::context_menu::MenuPlace;

use crate::ctx::PluginsCtx;
use crate::event::{ChangeAnswer, PluginsIntent, PluginsOutcome};
use crate::model::{failed, files_changed_text};
use crate::notes::notes;
use crate::state::{Dialog, PluginMenu, PluginNews, PluginsState};
use crate::types::ListedPlugin;
use crate::view::{FOLDER_FIELD, URL_FIELD};
use crate::words::error_text;

/// What asked for an update check or a reload: its notifications differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Request {
    /// The daily update check: nothing to say when nothing is newer.
    DailyCheck,
    /// Check for updates: "Plugin Example is up to date" too.
    Check,
    /// Reload of a local plugin: "Plugin Example reloaded" when its
    /// version stays.
    Reload,
    /// Reinstall of a broken plugin: "Plugin Example reinstalled" when
    /// its version stays.
    Reinstall,
}

/// Reduce `intent` into state changes and outcomes; the menu of a plugin
/// opens at the pointer of `ctx`.
pub(crate) fn reduce(
    state: &mut PluginsState,
    intent: PluginsIntent,
    ctx: &PluginsCtx,
) -> Vec<PluginsOutcome> {
    // The items of the menu of a plugin send the intents of its page: the
    // menu closes and they do what the page does.
    if is_menu_item(&intent) {
        state.close_menu();
    }

    // An OTTY that only reads the saved data would change the files of a
    // plugin with no record kept: what the user asked for is refused with
    // why, and the daily check, which installs updates, does not run.
    if ctx.is_state_read_only && is_change(&intent) {
        if !matches!(intent, PluginsIntent::UpdateTick) {
            let refused = i18n::t(Key::PluginsStateReadOnly).to_string();
            state.set_error(Some(refused));
        }
        return Vec::new();
    }

    match intent {
        PluginsIntent::Open(place) => open(state, place),
        PluginsIntent::Select(plugin) => {
            state.select(Some(plugin));
            Vec::new()
        },
        PluginsIntent::OpenMenu(plugin) => {
            if state.plugin(&plugin).is_some() {
                let place = MenuPlace::new(ctx.cursor, ctx.screen_size);
                state.open_menu(PluginMenu::new(plugin, place));
            }
            Vec::new()
        },
        PluginsIntent::CloseMenu => {
            state.close_menu();
            Vec::new()
        },
        PluginsIntent::SearchChanged(text) => {
            state.set_search(text);
            Vec::new()
        },
        PluginsIntent::Back => {
            state.close_dialog();
            Vec::new()
        },
        PluginsIntent::AddPlugin => {
            state.show(Dialog::AddUrl { url: String::new() });
            vec![PluginsOutcome::FocusField(URL_FIELD)]
        },
        PluginsIntent::AddFromFolder => {
            state.show(Dialog::AddFolder {
                folder: String::new(),
            });
            vec![PluginsOutcome::FocusField(FOLDER_FIELD)]
        },
        PluginsIntent::UrlChanged(text) => {
            if let Some(Dialog::AddUrl { url }) = state.dialog_mut() {
                *url = text;
            }
            Vec::new()
        },
        PluginsIntent::FolderChanged(text) => {
            if let Some(Dialog::AddFolder { folder }) = state.dialog_mut() {
                *folder = text;
            }
            Vec::new()
        },
        PluginsIntent::Find => find(state),
        PluginsIntent::InstallRecommended(repository) => {
            install_recommended(state, repository)
        },
        PluginsIntent::Found(found) => {
            state.set_busy(false);
            match found {
                Ok(plan) => state.show(Dialog::Install { plan }),
                Err(error) => state.set_error(Some(error_text(&error))),
            }
            Vec::new()
        },
        PluginsIntent::Install => install(state),
        PluginsIntent::SetPartOn { plugin, part, on } => {
            set_part_on(state, plugin, part, on)
        },
        PluginsIntent::TryAgain { plugin, part } => {
            try_again(state, plugin, part)
        },
        PluginsIntent::CopyReport(report) => {
            vec![PluginsOutcome::CopyText(report)]
        },
        PluginsIntent::CheckForUpdates(plugin) => {
            work_on(state, plugin, PluginsOutcome::CheckUpdate)
        },
        PluginsIntent::Reload(plugin) => {
            work_on(state, plugin, PluginsOutcome::Reload)
        },
        PluginsIntent::Reinstall(plugin) => {
            work_on(state, plugin, PluginsOutcome::Reinstall)
        },
        PluginsIntent::ShowLog(plugin) => {
            let text = log_text(state, &plugin);
            state.show(Dialog::Log(plugin));
            state.fill_log(text);
            Vec::new()
        },
        PluginsIntent::LogAction(action) => {
            state.perform_log_action(action);
            Vec::new()
        },
        PluginsIntent::OpenRepository(plugin) => repository_of(state, &plugin)
            .map(|repository| open_repository(&repository))
            .unwrap_or_default(),
        PluginsIntent::PageOpened(result) => page_opened(result),
        PluginsIntent::AskRemove(plugin) => {
            if state.is_busy() {
                return Vec::new();
            }

            let own_logins = ctx.own_logins.get(&plugin).copied().unwrap_or(0);
            state.show(Dialog::Remove { plugin, own_logins });
            Vec::new()
        },
        PluginsIntent::Remove => remove(state),
        PluginsIntent::Progressed(step) => {
            state.set_step(step);
            Vec::new()
        },
        PluginsIntent::Changed(answer) => changed(state, answer),
        PluginsIntent::Installed { plugin, answer } => {
            installed(state, plugin, answer)
        },
        PluginsIntent::Removed { plugin, answer } => {
            removed(state, plugin, answer)
        },
        PluginsIntent::Checked {
            reports,
            plugins,
            asked,
        } => {
            let request = if asked {
                state.end_work_on();
                Request::Check
            } else {
                Request::DailyCheck
            };
            let told: Vec<PluginsOutcome> = reports
                .iter()
                .filter_map(|report| note_report(state, report, request))
                .collect();

            let mut outcomes = take_plugins(state, plugins);
            outcomes.extend(told);
            outcomes
        },
        PluginsIntent::Reloaded {
            plugin,
            outcome,
            plugins,
        } => {
            state.end_work_on();
            let told = note_outcome(state, &plugin, outcome, Request::Reload);

            let mut outcomes = take_plugins(state, plugins);
            outcomes.extend(told);
            outcomes
        },
        PluginsIntent::Reinstalled {
            plugin,
            outcome,
            plugins,
        } => {
            state.end_work_on();
            let told =
                note_outcome(state, &plugin, outcome, Request::Reinstall);

            let mut outcomes = take_plugins(state, plugins);
            outcomes.extend(told);
            outcomes
        },
        PluginsIntent::UpdateTick => vec![PluginsOutcome::CheckUpdatesIfDue],
        PluginsIntent::Snapshot(snapshot) => {
            state.set_snapshot(snapshot);
            if let Some(Dialog::Log(plugin)) = state.dialog() {
                let text = log_text(state, &plugin.clone());
                state.update_log(text);
            }
            Vec::new()
        },
        // The plugins that failed to load while the process was stopped
        // load again in the new one.
        PluginsIntent::RestartPlugins => {
            let parts = state
                .plugins()
                .iter()
                .map(ListedPlugin::parts_to_load)
                .collect();
            vec![
                PluginsOutcome::RestartPlugins,
                PluginsOutcome::LoadParts(parts),
            ]
        },
        // A plugin that failed to load is broken: Agents mode draws the
        // broken plugin icon for its parts. One whose files changed outside
        // OTTY is told once, with its page.
        PluginsIntent::Loaded { failed } => {
            let mut outcomes = files_changed_notices(state, &failed);
            state.set_load_failures(failed);

            outcomes.push(PluginsOutcome::Notes(notes(state)));
            outcomes
        },
    }
}

/// Whether `intent` is one the items of the menu of a plugin send.
fn is_menu_item(intent: &PluginsIntent) -> bool {
    matches!(
        intent,
        PluginsIntent::Reload(_)
            | PluginsIntent::Reinstall(_)
            | PluginsIntent::CheckForUpdates(_)
            | PluginsIntent::ShowLog(_)
            | PluginsIntent::AskRemove(_)
    )
}

/// Whether `intent` installs, removes, updates or switches a part of a
/// plugin, which changes its files and its saved record.
fn is_change(intent: &PluginsIntent) -> bool {
    matches!(
        intent,
        PluginsIntent::Install
            | PluginsIntent::Remove
            | PluginsIntent::SetPartOn { .. }
            | PluginsIntent::CheckForUpdates(_)
            | PluginsIntent::Reload(_)
            | PluginsIntent::Reinstall(_)
            | PluginsIntent::UpdateTick
    )
}

/// What the plugin `plugin` wrote to its log, as the latest snapshot
/// tells, or that it wrote nothing.
fn log_text(state: &PluginsState, plugin: &str) -> String {
    state
        .running_plugin(plugin)
        .map(|running| running.log.clone())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| i18n::t(Key::PluginsLogEmpty).to_string())
}

/// Shows `place` in the mode: nothing selected for the list, the plugin
/// of "Read by" selected, or Add plugin….
fn open(state: &mut PluginsState, place: PluginsPlace) -> Vec<PluginsOutcome> {
    state.close_dialog();

    match place {
        PluginsPlace::AddPlugin => {
            state.show(Dialog::AddUrl { url: String::new() });
            vec![PluginsOutcome::FocusField(URL_FIELD)]
        },
        PluginsPlace::Plugin(plugin) => {
            state.select(Some(plugin));
            Vec::new()
        },
        _ => {
            state.select(None);
            Vec::new()
        },
    }
}

/// Reload, Reinstall or Check for updates of the plugin `plugin`: `ask`
/// the I/O for it, unless such a work runs already.
fn work_on(
    state: &mut PluginsState,
    plugin: String,
    ask: fn(String) -> PluginsOutcome,
) -> Vec<PluginsOutcome> {
    if state.working_on().is_some() {
        return Vec::new();
    }

    state.start_work_on(plugin.clone());

    vec![ask(plugin)]
}

/// Next under the link or the folder: find the plugin there.
fn find(state: &mut PluginsState) -> Vec<PluginsOutcome> {
    if state.is_busy() {
        return Vec::new();
    }

    let outcome = match state.dialog() {
        Some(Dialog::AddUrl { url }) if !url.trim().is_empty() => {
            PluginsOutcome::FindRelease(url.trim().to_string())
        },
        Some(Dialog::AddFolder { folder }) if !folder.trim().is_empty() => {
            PluginsOutcome::FindLocal(typed_path(folder.trim(), state.home()))
        },
        _ => return Vec::new(),
    };
    state.set_error(None);
    state.set_busy(true);

    vec![outcome]
}

/// Install of a recommended plugin in Add plugin…: its repository goes in
/// the field and is looked for, as if the user pasted it and pressed Next
/// (issue 28 of spec 2026-11-23-accounts-apart-from-profiles).
fn install_recommended(
    state: &mut PluginsState,
    repository: String,
) -> Vec<PluginsOutcome> {
    if state.is_busy() {
        return Vec::new();
    }
    let Some(Dialog::AddUrl { url }) = state.dialog_mut() else {
        return Vec::new();
    };

    *url = repository;

    find(state)
}

fn install(state: &mut PluginsState) -> Vec<PluginsOutcome> {
    if state.is_busy() {
        return Vec::new();
    }
    let Some(Dialog::Install { plan }) = state.dialog() else {
        return Vec::new();
    };

    let outcome = PluginsOutcome::Install { plan: plan.clone() };
    state.set_error(None);
    state.set_busy(true);

    vec![outcome]
}

fn set_part_on(
    state: &mut PluginsState,
    plugin: String,
    part: PartRef,
    on: bool,
) -> Vec<PluginsOutcome> {
    if state.is_busy() {
        return Vec::new();
    }

    state.set_error(None);
    state.set_busy(true);

    vec![PluginsOutcome::SetPartOn { plugin, part, on }]
}

/// Try again of a paused part: the io crate starts it again, its count of
/// failures from zero, and Agents mode reads again. The mode keeps what it
/// shows until the next snapshot; a part that does not run is not asked.
fn try_again(
    state: &PluginsState,
    plugin: String,
    part: PartRef,
) -> Vec<PluginsOutcome> {
    let is_running = state.running_plugin(&plugin).is_some_and(|running| {
        running.parts.iter().any(|loaded| loaded.part == part)
    });
    if !is_running {
        return Vec::new();
    }

    vec![PluginsOutcome::TryAgain { plugin, part }]
}

fn remove(state: &mut PluginsState) -> Vec<PluginsOutcome> {
    if state.is_busy() {
        return Vec::new();
    }
    let Some(Dialog::Remove { plugin, .. }) = state.dialog() else {
        return Vec::new();
    };

    let outcome = PluginsOutcome::Remove(plugin.clone());
    state.set_error(None);
    state.set_busy(true);

    vec![outcome]
}

/// A switch of a part finished: the plugins as they are now, or the
/// reason it failed on the page.
fn changed(
    state: &mut PluginsState,
    answer: ChangeAnswer,
) -> Vec<PluginsOutcome> {
    state.set_busy(false);

    match answer {
        Ok(plugins) => take_plugins(state, Some(plugins)),
        Err(error) => {
            state.set_error(Some(error_text(&error)));
            Vec::new()
        },
    }
}

/// An install of `plugin` finished: the install dialog closes if it is
/// still open, and the new plugin is selected; or the reason it failed,
/// in the open dialog or on the page.
fn installed(
    state: &mut PluginsState,
    plugin: String,
    answer: ChangeAnswer,
) -> Vec<PluginsOutcome> {
    state.set_busy(false);
    let plugins = match answer {
        Ok(plugins) => plugins,
        Err(error) => {
            state.set_error(Some(error_text(&error)));
            return Vec::new();
        },
    };

    if matches!(state.dialog(), Some(Dialog::Install { .. })) {
        state.close_dialog();
    }

    let outcomes = take_plugins(state, Some(plugins));
    state.select(Some(plugin));

    outcomes
}

/// A removal of `plugin` finished: the Remove dialog closes if it is
/// still open, and the binary is told the plugin went, also when the user
/// left the dialog before it ended; or the reason it failed, in the open
/// dialog or on the page.
fn removed(
    state: &mut PluginsState,
    plugin: String,
    answer: ChangeAnswer,
) -> Vec<PluginsOutcome> {
    state.set_busy(false);
    let plugins = match answer {
        Ok(plugins) => plugins,
        Err(error) => {
            state.set_error(Some(error_text(&error)));
            return Vec::new();
        },
    };

    state.forget_news(&plugin);
    if matches!(state.dialog(), Some(Dialog::Remove { .. })) {
        state.close_dialog();
    }

    let mut outcomes = take_plugins(state, Some(plugins));
    outcomes.push(PluginsOutcome::Removed(plugin));

    outcomes
}

/// Keeps `plugins`: the parts to load when they changed, then the notes
/// Agents mode shows of the plugins now. With no `plugins`, from work that
/// stopped before it answered, the list and the loaded parts stay as they
/// are (issue 02 of spec 2026-11-27-agents-review-followups).
fn take_plugins(
    state: &mut PluginsState,
    plugins: Option<Vec<ListedPlugin>>,
) -> Vec<PluginsOutcome> {
    let mut outcomes = Vec::new();

    if let Some(plugins) = plugins
        && state.plugins() != plugins.as_slice()
    {
        let parts = plugins.iter().map(ListedPlugin::parts_to_load).collect();
        state.set_plugins(plugins);
        outcomes.push(PluginsOutcome::LoadParts(parts));
    }
    outcomes.push(PluginsOutcome::Notes(notes(state)));

    outcomes
}

/// The error notifications of the plugins of `failed` whose files changed
/// outside OTTY, each opening the plugin's page; a plugin the latest load
/// found so already is not told again.
fn files_changed_notices(
    state: &PluginsState,
    failed: &[PluginLoadFailure],
) -> Vec<PluginsOutcome> {
    let changed = Some(&LoadFailure::FilesChanged);

    failed
        .iter()
        .filter(|failure| failure.reason == LoadFailure::FilesChanged)
        .filter(|failure| state.load_failure_of(&failure.plugin) != changed)
        .filter_map(|failure| state.plugin(&failure.plugin))
        .map(|plugin| PluginsOutcome::FailedWithPlace {
            text: files_changed_text(plugin),
            place: AppPlace::Plugin {
                plugin: plugin.id().to_string(),
            },
        })
        .collect()
}

/// What `report` says of its plugin: on its page a newer version that
/// needs a newer OTTY, and the notification of the check, if any.
fn note_report(
    state: &mut PluginsState,
    report: &UpdateReport,
    request: Request,
) -> Option<PluginsOutcome> {
    let plugin = report.plugin_id();
    let too_new = report
        .too_new()
        .map(|skipped| skipped.tag().trim_start_matches('v').to_string());

    state.set_too_new(plugin, too_new);
    note_outcome(state, plugin, report.outcome().clone(), request)
}

/// What `outcome` of `request` says of the plugin `plugin`: a failure signs
/// its row failed; the rest is
/// the notification returned. A reload that kept the version says
/// "reloaded", a reinstall that kept it "reinstalled", a new version
/// "updated to", and Check for updates with nothing newer "up to date".
fn note_outcome(
    state: &mut PluginsState,
    plugin: &str,
    outcome: Result<UpdateOutcome, InstallError>,
    request: Request,
) -> Option<PluginsOutcome> {
    let name = plugin_name(state, plugin);

    match outcome {
        Ok(UpdateOutcome::Updated { from, to })
            if from != to
                || !matches!(request, Request::Reload | Request::Reinstall) =>
        {
            state.forget_news(plugin);
            Some(updated(state, plugin, &to.to_string()))
        },
        Err(error) => {
            let reason = error_text(&error);
            let key = match request {
                Request::Reload => Key::TplPluginsReloadFailed,
                Request::Reinstall => Key::TplPluginsReinstallFailed,
                _ => Key::TplPluginsCheckFailed,
            };
            state.set_news(plugin, failed(&error));
            Some(PluginsOutcome::Failed(i18n::filled(
                key,
                &[("name", &name), ("reason", &reason)],
            )))
        },
        Ok(_) => {
            if matches!(state.news_of(plugin), Some(PluginNews::Failed(_))) {
                state.forget_news(plugin);
            }
            let key = match request {
                Request::Reload => Key::TplPluginsReloaded,
                Request::Reinstall => Key::TplPluginsReinstalled,
                Request::Check => Key::TplPluginsUpToDate,
                Request::DailyCheck => return None,
            };
            Some(PluginsOutcome::Done(i18n::filled(key, &[("name", &name)])))
        },
    }
}

/// "Plugin Example updated to 0.5.0".
fn updated(
    state: &PluginsState,
    plugin: &str,
    version: &str,
) -> PluginsOutcome {
    let name = plugin_name(state, plugin);

    PluginsOutcome::Done(i18n::filled(
        Key::TplPluginsUpdated,
        &[("name", &name), ("version", version)],
    ))
}

/// The name of the installed plugin `plugin`, or its id.
fn plugin_name(state: &PluginsState, plugin: &str) -> String {
    state
        .plugin(plugin)
        .map(|listed| listed.installed().name().to_string())
        .unwrap_or_else(|| plugin.to_string())
}

/// The repository of the plugin `plugin`.
fn repository_of(state: &PluginsState, plugin: &str) -> Option<String> {
    state.plugin(plugin)?.repository().map(String::from)
}

/// Open `repository`, the repository of a plugin, in the browser. A
/// repository that is no `https` page with a host is not opened and is
/// told as a page that could not open (issue 06 of spec
/// 2026-11-25-agents-review).
fn open_repository(repository: &str) -> Vec<PluginsOutcome> {
    match WebPage::parse_plugin_page(repository) {
        Ok(page) => vec![PluginsOutcome::OpenPage(page)],
        Err(error) => {
            vec![PluginsOutcome::Failed(i18n::link_open_failed(error))]
        },
    }
}

/// Tell why the browser could not be started, when it could not.
fn page_opened(result: Result<(), PageOpenError>) -> Vec<PluginsOutcome> {
    let Err(error) = result else {
        return Vec::new();
    };

    vec![PluginsOutcome::Failed(i18n::link_open_failed(error))]
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use iced::{Point, Size};
    use otty_app_domain::place::AppPlace;
    use otty_app_domain::web_page::{PageOpenError, WebPage, WebPageError};
    use otty_app_i18n::{self as i18n, Key};
    use otty_plugin_manifest::{Contract, ContractVersion, PluginVersion};
    use otty_plugin_types::fixtures::{
        example_manifest, install_plan, report, with_part_on,
    };
    use otty_plugin_types::{
        DiskWork, InstallPlan, InstallStep, ProcessStop, Source,
    };
    use otty_ui_kit::components::context_menu::MenuPlace;

    use super::*;
    use crate::model::{
        DialogViewModel, MainViewModel, PluginPageViewModel, ProgressViewModel,
        SidePanelViewModel,
    };
    use crate::testing::{
        agent, example_from, fork, official_example, provider,
        released_example, running_example, with_id,
    };
    use crate::types::PluginsSnapshot;

    /// Where the pointer is in the tests of the menu of a plugin.
    const POINTER: Point = Point::new(40.0, 120.0);
    /// The size of the main area in the tests of the menu of a plugin.
    const SCREEN: Size = Size::new(1024.0, 768.0);

    /// The reducer with the pointer at [`POINTER`] in a main area of
    /// [`SCREEN`].
    fn reduce(
        state: &mut PluginsState,
        intent: PluginsIntent,
    ) -> Vec<PluginsOutcome> {
        reduce_with_own_logins(state, intent, &[])
    }

    /// The reducer as [`reduce`], with OTTY's own logins `own_logins` in
    /// the agents setup, each as its plugin and how many it made.
    fn reduce_with_own_logins(
        state: &mut PluginsState,
        intent: PluginsIntent,
        own_logins: &[(&str, usize)],
    ) -> Vec<PluginsOutcome> {
        let ctx = PluginsCtx {
            cursor: POINTER,
            screen_size: SCREEN,
            own_logins: own_logins
                .iter()
                .map(|(plugin, count)| (plugin.to_string(), *count))
                .collect(),
            is_state_read_only: false,
        };

        super::reduce(state, intent, &ctx)
    }

    /// The reducer as [`reduce`], in an OTTY that only reads the saved data.
    fn reduce_read_only(
        state: &mut PluginsState,
        intent: PluginsIntent,
    ) -> Vec<PluginsOutcome> {
        let ctx = PluginsCtx {
            cursor: POINTER,
            screen_size: SCREEN,
            is_state_read_only: true,
            ..PluginsCtx::default()
        };

        super::reduce(state, intent, &ctx)
    }

    /// The line of the Remove dialog about OTTY's own logins, if any.
    fn own_logins_line(state: &PluginsState) -> Option<String> {
        match DialogViewModel::from_state(state) {
            Some(DialogViewModel::Remove { own_logins, .. }) => own_logins,
            other => panic!("the Remove dialog: {other:?}"),
        }
    }

    /// Plugins mode with `plugins` installed and the plugin `example`
    /// selected.
    fn open_state(plugins: Vec<ListedPlugin>) -> PluginsState {
        let mut state =
            PluginsState::new(plugins).with_home(PathBuf::from("/home/user"));
        let _ =
            reduce(&mut state, PluginsIntent::Select(String::from("example")));

        state
    }

    /// The page of the selected plugin.
    fn page(state: &PluginsState) -> PluginPageViewModel {
        match MainViewModel::from_state(state, crate::testing::now()) {
            MainViewModel::Plugin(page) => *page,
            other => panic!("the page of a plugin: {other:?}"),
        }
    }

    fn fork_plan() -> InstallPlan {
        let fork = fork();
        install_plan(
            &example_manifest("0.1.0")
                .replace("id = \"example\"", "id = \"example-fork\"")
                .replace("name = \"Example\"", "name = \"Example Fork\""),
            fork.installed().source().clone(),
        )
    }

    fn version(text: &str) -> PluginVersion {
        PluginVersion::parse(text).expect("version")
    }

    /// Why a plugin that exports version 0.2 of the agent contract is
    /// refused.
    fn needs_agent_0_2() -> InstallError {
        InstallError::NeedsNewerOtty {
            contract: Contract::Agent,
            version: ContractVersion::new(0, 2),
        }
    }

    fn done(key: Key, values: &[(&str, &str)]) -> PluginsOutcome {
        PluginsOutcome::Done(i18n::filled(key, values))
    }

    /// What the reload of the local example said, with the plugins after it.
    fn reloaded(
        state: &mut PluginsState,
        outcome: Result<UpdateOutcome, InstallError>,
    ) -> Vec<PluginsOutcome> {
        reduce(
            state,
            PluginsIntent::Reloaded {
                plugin: String::from("example"),
                outcome,
                plugins: Some(vec![crate::testing::local_example()]),
            },
        )
    }

    /// Issue 30: Manage plugins… of Agents mode opens the mode with nothing
    /// selected and no dialog, whatever was selected before.
    #[test]
    fn open_at_the_list_selects_nothing() {
        let mut state = open_state(vec![official_example()]);
        let _ = reduce(&mut state, PluginsIntent::AddPlugin);

        let outcomes =
            reduce(&mut state, PluginsIntent::Open(PluginsPlace::List));

        assert!(outcomes.is_empty());
        assert_eq!(state.selected(), None);
        assert_eq!(state.dialog(), None);
    }

    /// Issue 30: "Read by" of Agents mode opens the mode with its plugin
    /// selected; a plugin that is not installed selects nothing.
    #[test]
    fn open_from_agents_selects_the_plugin() {
        let mut state = PluginsState::new(vec![official_example(), fork()]);

        let _ = reduce(
            &mut state,
            PluginsIntent::Open(PluginsPlace::Plugin(String::from(
                "example-fork",
            ))),
        );
        let fork_selected = state.selected().map(String::from);
        let _ = reduce(
            &mut state,
            PluginsIntent::Open(PluginsPlace::Plugin(String::from("gone"))),
        );

        assert_eq!(fork_selected.as_deref(), Some("example-fork"));
        assert_eq!(state.selected(), None);
    }

    /// Spec "What the UI shows": Add plugin of the need opens the URL field,
    /// empty, with the keyboard in it.
    #[test]
    fn add_plugin_of_a_need_opens_the_empty_url_field() {
        let mut state = PluginsState::new(Vec::new());

        let outcomes =
            reduce(&mut state, PluginsIntent::Open(PluginsPlace::AddPlugin));

        assert_eq!(outcomes, [PluginsOutcome::FocusField(URL_FIELD)]);
        assert_eq!(
            state.dialog(),
            Some(&Dialog::AddUrl { url: String::new() })
        );
    }

    /// Esc or Cancel closes a dialog and keeps the selection.
    #[test]
    fn back_closes_the_dialog_and_keeps_the_selection() {
        let mut state = open_state(vec![official_example()]);
        let _ = reduce(&mut state, PluginsIntent::AddFromFolder);

        let outcomes = reduce(&mut state, PluginsIntent::Back);

        assert!(outcomes.is_empty());
        assert_eq!(state.dialog(), None);
        assert_eq!(state.selected(), Some("example"));
    }

    /// A press on a plugin of the left panel selects it; an id that is not
    /// installed selects nothing.
    #[test]
    fn a_press_selects_the_plugin() {
        let mut state = PluginsState::new(vec![official_example(), fork()]);

        let _ =
            reduce(&mut state, PluginsIntent::Select(String::from("example")));
        let example = state.selected().map(String::from);
        let _ = reduce(&mut state, PluginsIntent::Select(String::from("gone")));

        assert_eq!(example.as_deref(), Some("example"));
        assert_eq!(state.selected(), None);
    }

    #[test]
    fn the_search_keeps_what_was_typed() {
        let mut state = PluginsState::new(vec![official_example()]);

        let _ = reduce(
            &mut state,
            PluginsIntent::SearchChanged(String::from("Ex")),
        );

        assert_eq!(state.search(), "Ex");
    }

    /// Issue 30: when the selected plugin is removed, nothing is selected
    /// and the main area says what to do.
    #[test]
    fn removing_the_selected_plugin_selects_nothing() {
        let mut state = open_state(vec![released_example(), fork()]);
        let _ = reduce(
            &mut state,
            PluginsIntent::AskRemove(String::from("example")),
        );
        let _ = reduce(&mut state, PluginsIntent::Remove);

        let _ = reduce(
            &mut state,
            PluginsIntent::Removed {
                plugin: String::from("example"),
                answer: Ok(vec![fork()]),
            },
        );

        assert_eq!(state.selected(), None);
        assert!(matches!(
            MainViewModel::from_state(&state, crate::testing::now()),
            MainViewModel::Hint { .. }
        ));
    }

    /// A plugin removed elsewhere, as by another change, drops the selection
    /// too; another plugin that stays keeps it.
    #[test]
    fn a_change_keeps_the_selection_of_a_plugin_that_stays() {
        let mut state = open_state(vec![official_example(), fork()]);

        let _ = reduce(
            &mut state,
            PluginsIntent::Changed(Ok(vec![official_example()])),
        );

        assert_eq!(state.selected(), Some("example"));
    }

    /// A finished install selects the plugin it installed.
    #[test]
    fn a_finished_install_selects_the_new_plugin() {
        let mut state = open_state(vec![official_example()]);
        let _ =
            reduce(&mut state, PluginsIntent::Found(Ok(Box::new(fork_plan()))));
        let _ = reduce(&mut state, PluginsIntent::Install);

        let _ = reduce(
            &mut state,
            PluginsIntent::Installed {
                plugin: String::from("example-fork"),
                answer: Ok(vec![official_example(), fork()]),
            },
        );

        assert_eq!(state.selected(), Some("example-fork"));
        assert_eq!(state.dialog(), None);
    }

    #[test]
    fn next_under_a_link_looks_for_its_release() {
        let mut state = open_state(Vec::new());
        let _ = reduce(&mut state, PluginsIntent::AddPlugin);
        let _ = reduce(
            &mut state,
            PluginsIntent::UrlChanged(String::from(
                " https://github.com/someone/otty-plugin-example ",
            )),
        );

        let outcomes = reduce(&mut state, PluginsIntent::Find);
        let again = reduce(&mut state, PluginsIntent::Find);

        assert_eq!(
            outcomes,
            [PluginsOutcome::FindRelease(String::from(
                "https://github.com/someone/otty-plugin-example"
            ))]
        );
        assert!(again.is_empty(), "the first look is on its way");
        assert!(state.is_busy());
    }

    #[test]
    fn a_folder_with_a_tilde_is_in_the_home_folder() {
        for typed in ["~/work/plugin/target", "~//work/plugin/target"] {
            let mut state = open_state(Vec::new());
            let _ = reduce(&mut state, PluginsIntent::AddFromFolder);
            let _ = reduce(
                &mut state,
                PluginsIntent::FolderChanged(String::from(typed)),
            );

            let outcomes = reduce(&mut state, PluginsIntent::Find);

            assert_eq!(
                outcomes,
                [PluginsOutcome::FindLocal(PathBuf::from(
                    "/home/user/work/plugin/target"
                ))],
                "{typed}"
            );
        }
    }

    /// Errors in plain words: a repository whose releases all need a newer
    /// OTTY says so, and the link stays to fix.
    #[test]
    fn a_release_that_needs_a_newer_otty_says_so() {
        let mut state = open_state(Vec::new());
        let _ = reduce(&mut state, PluginsIntent::AddPlugin);
        let _ =
            reduce(&mut state, PluginsIntent::UrlChanged(String::from("x")));
        let _ = reduce(&mut state, PluginsIntent::Find);

        let _ =
            reduce(&mut state, PluginsIntent::Found(Err(needs_agent_0_2())));

        assert!(!state.is_busy());
        assert_eq!(
            state.error(),
            Some(error_text(&needs_agent_0_2()).as_str())
        );
        assert!(matches!(state.dialog(), Some(Dialog::AddUrl { .. })));
    }

    /// Issue 29: a plugin that serves what another plugin serves installs as
    /// it is: nothing is asked, and Install installs the plan.
    #[test]
    fn install_installs_the_plan_with_nothing_asked() {
        let mut state = open_state(vec![official_example()]);
        let _ = reduce(&mut state, PluginsIntent::AddPlugin);
        let _ =
            reduce(&mut state, PluginsIntent::Found(Ok(Box::new(fork_plan()))));

        let outcomes = reduce(&mut state, PluginsIntent::Install);

        assert_eq!(
            outcomes,
            [PluginsOutcome::Install {
                plan: Box::new(fork_plan()),
            }]
        );
    }

    /// A finished install goes back to the list and the binary loads the
    /// parts that are on and tells Agents mode the notes.
    #[test]
    fn a_finished_install_loads_the_parts_that_are_on() {
        let mut state = open_state(vec![official_example()]);
        let _ =
            reduce(&mut state, PluginsIntent::Found(Ok(Box::new(fork_plan()))));
        let _ = reduce(&mut state, PluginsIntent::Install);
        let example = official_example();
        let installed =
            with_part_on(example.installed().clone(), &provider(), false);
        let example = example.with_installed(installed);
        let installed_fork = fork();
        let installed =
            with_part_on(installed_fork.installed().clone(), &agent(), false);
        let installed_fork = installed_fork.with_installed(installed);
        let now = vec![example.clone(), installed_fork.clone()];

        let outcomes = reduce(
            &mut state,
            PluginsIntent::Installed {
                plugin: String::from("example-fork"),
                answer: Ok(now),
            },
        );

        assert_eq!(state.dialog(), None);
        assert!(!state.is_busy());
        let [
            PluginsOutcome::LoadParts(parts),
            PluginsOutcome::Notes(notes),
        ] = outcomes.as_slice()
        else {
            panic!("the parts and the notes: {outcomes:?}");
        };
        assert_eq!(parts[0].on, [agent()]);
        assert_eq!(parts[1].on, [provider()]);
        assert_eq!(notes.off_parts.len(), 2);
    }

    /// Issue 09: turning one part off asks for that part only, and the
    /// list after it has the other part on.
    #[test]
    fn turning_one_part_off_leaves_the_others_on() {
        let mut state = open_state(vec![official_example()]);

        let outcomes = reduce(
            &mut state,
            PluginsIntent::SetPartOn {
                plugin: String::from("example"),
                part: agent(),
                on: false,
            },
        );
        let example = official_example();
        let installed =
            with_part_on(example.installed().clone(), &agent(), false);
        let example = example.with_installed(installed);
        let _ = reduce(&mut state, PluginsIntent::Changed(Ok(vec![example])));

        assert_eq!(
            outcomes,
            [PluginsOutcome::SetPartOn {
                plugin: String::from("example"),
                part: agent(),
                on: false,
            }]
        );
        let page = page(&state);
        assert!(!page.parts[0].is_on);
        assert!(page.parts[1].is_on);
    }

    /// A change that leaves the plugins as they were loads nothing again.
    #[test]
    fn an_unchanged_list_loads_no_parts() {
        let mut state = open_state(vec![official_example()]);

        let outcomes = reduce(
            &mut state,
            PluginsIntent::Changed(Ok(vec![official_example()])),
        );

        assert!(matches!(outcomes.as_slice(), [PluginsOutcome::Notes(_)]));
    }

    #[test]
    fn a_failed_switch_says_why_on_the_page() {
        let mut state = open_state(vec![official_example()]);
        let _ = reduce(
            &mut state,
            PluginsIntent::SetPartOn {
                plugin: String::from("example"),
                part: agent(),
                on: false,
            },
        );

        let outcomes = reduce(
            &mut state,
            PluginsIntent::Changed(Err(InstallError::Disk {
                doing: DiskWork::SaveInstalledPlugins,
                reason: String::from("disk full"),
            })),
        );

        assert!(outcomes.is_empty());
        assert_eq!(
            state.error(),
            Some("OTTY could not save the installed plugins: disk full")
        );
    }

    /// Issue 05 of spec 2026-11-27-agents-review-followups: Try again on a
    /// paused part asks the io crate to start it again and changes nothing in
    /// the mode: the part shows paused until the next snapshot says it runs.
    #[test]
    fn try_again_asks_to_start_a_paused_part_again() {
        let mut state = open_state(vec![official_example()]);
        let _ = reduce(
            &mut state,
            PluginsIntent::Snapshot(running_example("", true, None)),
        );

        let outcomes = reduce(
            &mut state,
            PluginsIntent::TryAgain {
                plugin: String::from("example"),
                part: agent(),
            },
        );

        assert_eq!(
            outcomes,
            [PluginsOutcome::TryAgain {
                plugin: String::from("example"),
                part: agent(),
            }]
        );
        assert!(page(&state).parts[0].is_paused);
    }

    /// Try again of a part that does not run asks for nothing.
    #[test]
    fn try_again_of_a_part_that_does_not_run_asks_nothing() {
        let mut state = open_state(vec![official_example()]);

        let outcomes = reduce(
            &mut state,
            PluginsIntent::TryAgain {
                plugin: String::from("example"),
                part: provider(),
            },
        );

        assert!(outcomes.is_empty(), "{outcomes:?}");
    }

    /// Issue 05 of spec 2026-11-27-agents-review-followups: the page shows
    /// the latest snapshot: a new one brings the new log lines, a part that
    /// runs again and a plugin process that stopped.
    #[test]
    fn a_new_snapshot_changes_what_the_page_shows() {
        let mut state = open_state(vec![official_example()]);
        let _ = reduce(
            &mut state,
            PluginsIntent::Snapshot(running_example("started\n", true, None)),
        );
        let _ =
            reduce(&mut state, PluginsIntent::ShowLog(String::from("example")));
        let before = (
            page(&state).parts[0].is_paused,
            log_text(&state),
            SidePanelViewModel::from_state(&state).process,
        );

        let outcomes = reduce(
            &mut state,
            PluginsIntent::Snapshot(running_example(
                "started\nread usage\n",
                false,
                Some(ProcessStop::TooOften),
            )),
        );

        assert!(outcomes.is_empty(), "{outcomes:?}");
        assert_eq!(before, (true, String::from("started"), None));
        assert!(!page(&state).parts[0].is_paused);
        assert_eq!(log_text(&state), "started\nread usage");
        assert_eq!(
            SidePanelViewModel::from_state(&state)
                .process
                .map(|note| note.can_restart),
            Some(true)
        );
    }

    /// A snapshot with no running plugin leaves the page with no paused part
    /// and an empty log.
    #[test]
    fn an_empty_snapshot_shows_nothing_running() {
        let mut state = open_state(vec![official_example()]);
        let _ = reduce(
            &mut state,
            PluginsIntent::Snapshot(running_example("started\n", true, None)),
        );

        let _ = reduce(
            &mut state,
            PluginsIntent::Snapshot(PluginsSnapshot::default()),
        );
        let _ =
            reduce(&mut state, PluginsIntent::ShowLog(String::from("example")));

        assert!(!page(&state).parts[0].is_paused);
        assert_eq!(log_text(&state), i18n::t(Key::PluginsLogEmpty));
    }

    /// The text of the open Log dialog.
    fn log_text(state: &PluginsState) -> String {
        match DialogViewModel::from_state(state) {
            Some(DialogViewModel::Log { log, .. }) => log.text(),
            other => panic!("the Log dialog: {other:?}"),
        }
    }

    /// Issue 09 of spec 2026-11-27-agents-review-followups: the log takes the
    /// actions of its view, such as a scroll, and a snapshot with the same
    /// log keeps where the user is in it; a longer log shows from the top
    /// again.
    #[test]
    fn the_log_keeps_its_place_until_the_plugin_writes_more() {
        let mut state = open_state(vec![official_example()]);
        let snapshot = |log| running_example(log, false, None);
        let _ =
            reduce(&mut state, PluginsIntent::Snapshot(snapshot("started\n")));
        let _ =
            reduce(&mut state, PluginsIntent::ShowLog(String::from("example")));

        let _ = reduce(
            &mut state,
            PluginsIntent::LogAction(
                iced::widget::text_editor::Action::Scroll { lines: -1 },
            ),
        );
        let scrolled = state.log().is_following();
        let _ =
            reduce(&mut state, PluginsIntent::Snapshot(snapshot("started\n")));
        let same = state.log().is_following();
        let _ = reduce(
            &mut state,
            PluginsIntent::Snapshot(snapshot("started\nread usage\n")),
        );

        assert!(!scrolled, "a scroll up reaches the log");
        assert!(!same, "the same log is not shown again");
        assert!(state.log().is_following(), "a longer log is shown again");
        assert_eq!(log_text(&state), "started\nread usage");
    }

    /// Issue 01 of spec 2026-11-27-plugins-on-trust: Restart plugins starts
    /// the plugin process again and loads the parts that are on again, so a
    /// plugin that failed to load while the process was stopped comes back.
    #[test]
    fn restart_plugins_starts_the_process_and_loads_the_parts_again() {
        let plugin = official_example();
        let parts = vec![plugin.parts_to_load()];
        let mut state = open_state(vec![plugin]);

        let outcomes = reduce(&mut state, PluginsIntent::RestartPlugins);

        assert_eq!(
            outcomes,
            [
                PluginsOutcome::RestartPlugins,
                PluginsOutcome::LoadParts(parts)
            ]
        );
    }

    /// Issue 09, 35: an automatic update says so in a notification and a
    /// release for a newer OTTY stays on the page; an update never waits for
    /// the user (issue 02 of spec 2026-11-27-plugins-on-trust).
    #[test]
    fn the_checks_tell_updates() {
        let plugin = released_example();
        let mut state = open_state(vec![plugin.clone(), official_example()]);
        let updated = report(
            "example",
            Ok(UpdateOutcome::Updated {
                from: version("0.1.0"),
                to: version("0.2.0"),
            }),
            Some("v0.3.0"),
        );

        let told = reduce(
            &mut state,
            PluginsIntent::Checked {
                reports: vec![updated],
                plugins: Some(vec![plugin.clone()]),
                asked: false,
            },
        );
        let row = page(&state);

        assert_eq!(
            told.last(),
            Some(&done(
                Key::TplPluginsUpdated,
                &[("name", "Example"), ("version", "0.2.0")]
            ))
        );
        assert_eq!(
            row.too_new,
            Some(i18n::filled(Key::TplPluginsTooNew, &[("version", "0.3.0")]))
        );
        assert_eq!(
            told.iter()
                .filter(|outcome| matches!(outcome, PluginsOutcome::Notes(_)))
                .count(),
            1
        );
        assert_eq!(state.news_of("example"), None);
    }

    /// Issue 35: Check for updates of a plugin that has nothing newer says
    /// "Plugin Example is up to date" in a notification; the daily check says
    /// nothing.
    #[test]
    fn only_a_check_the_user_asked_for_says_up_to_date() {
        let mut state = open_state(vec![released_example()]);
        let up_to_date =
            || report("example", Ok(UpdateOutcome::UpToDate), None);

        let daily = reduce(
            &mut state,
            PluginsIntent::Checked {
                reports: vec![up_to_date()],
                plugins: Some(vec![released_example()]),
                asked: false,
            },
        );
        let asked = reduce(
            &mut state,
            PluginsIntent::Checked {
                reports: vec![up_to_date()],
                plugins: Some(vec![released_example()]),
                asked: true,
            },
        );

        assert!(
            daily
                .iter()
                .all(|outcome| matches!(outcome, PluginsOutcome::Notes(_)))
        );
        assert_eq!(
            asked.last(),
            Some(&done(Key::TplPluginsUpToDate, &[("name", "Example")]))
        );
        assert_eq!(state.news_of("example"), None);
    }

    /// Issue 35: a failed check is an error notification, and the row of the
    /// plugin is signed failed; the page does not show it.
    #[test]
    fn a_failed_check_is_an_error_notification() {
        let mut state = open_state(vec![released_example()]);

        let outcomes = reduce(
            &mut state,
            PluginsIntent::Checked {
                reports: vec![report(
                    "example",
                    Err(InstallError::RateLimited),
                    None,
                )],
                plugins: Some(vec![released_example()]),
                asked: true,
            },
        );

        let reason = i18n::t(Key::PluginsErrorRateLimited);
        assert_eq!(
            outcomes.last(),
            Some(&PluginsOutcome::Failed(i18n::filled(
                Key::TplPluginsCheckFailed,
                &[("name", "Example"), ("reason", reason)]
            )))
        );
        assert!(matches!(
            state.news_of("example"),
            Some(PluginNews::Failed(_))
        ));
        let row = page(&state);
        assert_eq!(row.error, None);
    }

    /// Issue 35: Reload that keeps the version says "Plugin Example
    /// reloaded", not "updated to".
    #[test]
    fn reload_with_the_same_version_says_reloaded() {
        let mut state = open_state(vec![crate::testing::local_example()]);

        let outcomes = reloaded(
            &mut state,
            Ok(UpdateOutcome::Updated {
                from: version("0.1.0"),
                to: version("0.1.0"),
            }),
        );

        assert_eq!(
            outcomes.last(),
            Some(&done(Key::TplPluginsReloaded, &[("name", "Example")]))
        );
        assert_eq!(state.news_of("example"), None);
    }

    /// Issue 35: Reload that brings a new version says "Plugin Example
    /// updated to 0.1.4".
    #[test]
    fn reload_with_a_new_version_says_updated_to_it() {
        let mut state = open_state(vec![crate::testing::local_example()]);

        let outcomes = reloaded(
            &mut state,
            Ok(UpdateOutcome::Updated {
                from: version("0.1.0"),
                to: version("0.1.4"),
            }),
        );

        assert_eq!(
            outcomes.last(),
            Some(&done(
                Key::TplPluginsUpdated,
                &[("name", "Example"), ("version", "0.1.4")]
            ))
        );
    }

    /// Issue 35: a failed reload is an error notification that says why.
    #[test]
    fn a_failed_reload_is_an_error_notification() {
        let mut state = open_state(vec![crate::testing::local_example()]);

        let outcomes = reloaded(
            &mut state,
            Err(InstallError::MissingFile(String::from("example.wasm"))),
        );

        let reason = error_text(&InstallError::MissingFile(String::from(
            "example.wasm",
        )));
        assert_eq!(
            outcomes.last(),
            Some(&PluginsOutcome::Failed(i18n::filled(
                Key::TplPluginsReloadFailed,
                &[("name", "Example"), ("reason", &reason)]
            )))
        );
    }

    /// What Reinstall of `example` said, with the plugins after it.
    fn reinstalled(
        state: &mut PluginsState,
        outcome: Result<UpdateOutcome, InstallError>,
    ) -> Vec<PluginsOutcome> {
        reduce(
            state,
            PluginsIntent::Reinstalled {
                plugin: String::from("example"),
                outcome,
                plugins: Some(vec![released_example()]),
            },
        )
    }

    /// Issue 17 of spec 2026-11-23-accounts-apart-from-profiles: Reinstall
    /// of a broken plugin asks the I/O to install its source again, and says
    /// "reinstalled" when the version stays, "updated to" when it is newer.
    #[test]
    fn reinstall_asks_for_the_source_again_and_says_what_it_did() {
        let mut state = open_state(vec![released_example()]);

        let asked = reduce(
            &mut state,
            PluginsIntent::Reinstall(String::from("example")),
        );
        let same = reinstalled(
            &mut state,
            Ok(UpdateOutcome::Updated {
                from: version("0.1.0"),
                to: version("0.1.0"),
            }),
        );
        let newer = reinstalled(
            &mut state,
            Ok(UpdateOutcome::Updated {
                from: version("0.1.0"),
                to: version("0.2.0"),
            }),
        );

        assert_eq!(asked, [PluginsOutcome::Reinstall(String::from("example"))]);
        assert_eq!(
            same.last(),
            Some(&done(Key::TplPluginsReinstalled, &[("name", "Example")]))
        );
        assert_eq!(
            newer.last(),
            Some(&done(
                Key::TplPluginsUpdated,
                &[("name", "Example"), ("version", "0.2.0")]
            ))
        );
    }

    /// Issue 17: a failed Reinstall is an error notification that says why,
    /// and its row is signed failed.
    #[test]
    fn a_failed_reinstall_is_an_error_notification() {
        let mut state = open_state(vec![released_example()]);

        let outcomes = reinstalled(&mut state, Err(InstallError::NoRelease));

        let reason = error_text(&InstallError::NoRelease);
        assert_eq!(
            outcomes.last(),
            Some(&PluginsOutcome::Failed(i18n::filled(
                Key::TplPluginsReinstallFailed,
                &[("name", "Example"), ("reason", &reason)]
            )))
        );
        assert!(matches!(
            state.news_of("example"),
            Some(PluginNews::Failed(_))
        ));
    }

    /// Whether `outcomes` ask the binary to load other parts.
    fn loads_parts(outcomes: &[PluginsOutcome]) -> bool {
        outcomes
            .iter()
            .any(|outcome| matches!(outcome, PluginsOutcome::LoadParts(_)))
    }

    /// Issue 02 of spec 2026-11-27-agents-review-followups: a reload whose
    /// work stopped before it answered keeps the plugins and the parts that
    /// are loaded, and says that the work stopped.
    #[test]
    fn a_stopped_reload_keeps_the_list_and_the_loaded_parts() {
        let mut state = open_state(vec![crate::testing::local_example()]);
        let _ =
            reduce(&mut state, PluginsIntent::Reload(String::from("example")));

        let outcomes = reduce(
            &mut state,
            PluginsIntent::Reloaded {
                plugin: String::from("example"),
                outcome: Err(InstallError::Stopped),
                plugins: None,
            },
        );

        assert_eq!(state.plugins(), [crate::testing::local_example()]);
        assert!(!loads_parts(&outcomes), "{outcomes:?}");
        assert_eq!(
            outcomes.last(),
            Some(&PluginsOutcome::Failed(i18n::filled(
                Key::TplPluginsReloadFailed,
                &[
                    ("name", "Example"),
                    ("reason", i18n::t(Key::PluginsErrorStopped))
                ]
            )))
        );
        assert_eq!(state.working_on(), None);
    }

    /// Issue 02: a stopped Reinstall keeps the plugins and the loaded parts
    /// too.
    #[test]
    fn a_stopped_reinstall_keeps_the_list_and_the_loaded_parts() {
        let mut state = open_state(vec![released_example()]);

        let outcomes = reduce(
            &mut state,
            PluginsIntent::Reinstalled {
                plugin: String::from("example"),
                outcome: Err(InstallError::Stopped),
                plugins: None,
            },
        );

        assert_eq!(state.plugins(), [released_example()]);
        assert!(!loads_parts(&outcomes), "{outcomes:?}");
        assert!(matches!(outcomes.last(), Some(PluginsOutcome::Failed(_))));
    }

    /// Issue 02: the hourly update check whose work stopped keeps the
    /// plugins and the loaded parts and says nothing, as a check that was not
    /// due; a stopped Check for updates says it failed.
    #[test]
    fn a_stopped_update_check_keeps_the_list_and_the_loaded_parts() {
        let mut state = open_state(vec![released_example()]);

        let daily = reduce(
            &mut state,
            PluginsIntent::Checked {
                reports: Vec::new(),
                plugins: None,
                asked: false,
            },
        );
        let asked = reduce(
            &mut state,
            PluginsIntent::Checked {
                reports: vec![report(
                    "example",
                    Err(InstallError::Stopped),
                    None,
                )],
                plugins: None,
                asked: true,
            },
        );

        assert_eq!(state.plugins(), [released_example()]);
        assert!(!loads_parts(&daily), "{daily:?}");
        assert!(
            daily
                .iter()
                .all(|outcome| matches!(outcome, PluginsOutcome::Notes(_)))
        );
        assert!(!loads_parts(&asked), "{asked:?}");
        assert_eq!(
            asked.last(),
            Some(&PluginsOutcome::Failed(i18n::filled(
                Key::TplPluginsCheckFailed,
                &[
                    ("name", "Example"),
                    ("reason", i18n::t(Key::PluginsErrorStopped))
                ]
            )))
        );
    }

    /// Issue 17: the binary tells the mode which plugins it could not load;
    /// Agents mode is told their parts are broken.
    #[test]
    fn the_plugins_that_failed_to_load_are_kept() {
        let mut state = open_state(vec![released_example()]);

        let outcomes = reduce(
            &mut state,
            PluginsIntent::Loaded {
                failed: vec![crate::testing::load_failure(
                    "example", "no file",
                )],
            },
        );

        let [PluginsOutcome::Notes(notes)] = outcomes.as_slice() else {
            panic!("the notes: {outcomes:?}");
        };
        assert_eq!(notes.broken_parts.len(), 2);
        assert_eq!(
            page(&state).broken,
            Some(i18n::filled(
                Key::TplPluginsLoadFailed,
                &[("reason", "no file")]
            ))
        );
    }

    /// Issue 23 of spec 2026-11-25-agents-review: a plugin whose files
    /// changed outside OTTY is broken with that reason, and the user is told
    /// once with an error notification that opens the plugin's page; the
    /// next load that finds it the same tells nothing new.
    #[test]
    fn a_plugin_whose_files_changed_is_told_once_with_its_page() {
        let mut state = open_state(vec![released_example()]);
        let loaded = || PluginsIntent::Loaded {
            failed: vec![crate::testing::files_changed("example")],
        };

        let first = reduce(&mut state, loaded());
        let again = reduce(&mut state, loaded());

        let text =
            i18n::filled(Key::TplPluginsFilesChanged, &[("name", "Example")]);
        assert!(
            first.contains(&PluginsOutcome::FailedWithPlace {
                text: text.clone(),
                place: AppPlace::Plugin {
                    plugin: String::from("example"),
                },
            }),
            "{first:?}"
        );
        assert!(
            !again.iter().any(|outcome| matches!(
                outcome,
                PluginsOutcome::FailedWithPlace { .. }
            )),
            "{again:?}"
        );
        assert_eq!(page(&state).broken, Some(text));
    }

    /// Review 6: an OTTY that only reads the saved data, of a newer OTTY or
    /// open in another one, can not keep the record of a plugin it would
    /// install, remove or change, so it refuses with why and writes no file.
    /// The daily check, which installs updates, does not run.
    #[test]
    fn changes_of_the_plugins_are_refused_while_the_state_is_read_only() {
        let refused = i18n::t(Key::PluginsStateReadOnly).to_string();
        let mut state = open_state(vec![official_example()]);
        let _ =
            reduce(&mut state, PluginsIntent::Found(Ok(Box::new(fork_plan()))));

        let install = reduce_read_only(&mut state, PluginsIntent::Install);
        let install_error = state.error().map(String::from);
        let _ = reduce(&mut state, PluginsIntent::Back);
        let _ = reduce(
            &mut state,
            PluginsIntent::AskRemove(String::from("example")),
        );
        let remove = reduce_read_only(&mut state, PluginsIntent::Remove);
        let _ = reduce(&mut state, PluginsIntent::Back);
        let switch = reduce_read_only(
            &mut state,
            PluginsIntent::SetPartOn {
                plugin: String::from("example"),
                part: agent(),
                on: false,
            },
        );
        let update = reduce_read_only(
            &mut state,
            PluginsIntent::CheckForUpdates(String::from("example")),
        );
        let daily = reduce_read_only(&mut state, PluginsIntent::UpdateTick);

        assert_eq!(install, []);
        assert_eq!(install_error, Some(refused.clone()));
        assert_eq!(remove, []);
        assert_eq!(switch, []);
        assert_eq!(update, []);
        assert_eq!(daily, []);
        assert_eq!(state.error(), Some(refused.as_str()));
        assert!(!state.is_busy());
        assert_eq!(state.working_on(), None);
    }

    #[test]
    fn remove_asks_first_then_removes() {
        let mut state = open_state(vec![released_example()]);

        let asked = reduce(
            &mut state,
            PluginsIntent::AskRemove(String::from("example")),
        );
        let removed = reduce(&mut state, PluginsIntent::Remove);
        let after = reduce(
            &mut state,
            PluginsIntent::Removed {
                plugin: String::from("example"),
                answer: Ok(Vec::new()),
            },
        );

        assert!(asked.is_empty());
        assert_eq!(removed, [PluginsOutcome::Remove(String::from("example"))]);
        assert_eq!(after[0], PluginsOutcome::LoadParts(Vec::new()));
        assert_eq!(state.dialog(), None);
    }

    /// Issue 13 of spec 2026-11-23-accounts-apart-from-profiles: the Remove
    /// dialog says how many of OTTY's own logins go with the plugin.
    #[test]
    fn the_remove_dialog_says_how_many_own_logins_go_with_the_plugin() {
        let mut state = open_state(vec![released_example(), fork()]);

        let _ = reduce_with_own_logins(
            &mut state,
            PluginsIntent::AskRemove(String::from("example")),
            &[("example", 2), ("example-fork", 1)],
        );

        assert_eq!(
            own_logins_line(&state),
            Some(i18n::filled(
                Key::TplPluginsRemoveOwnLogins,
                &[("count", "2")]
            ))
        );
        assert_eq!(
            own_logins_line(&state).as_deref(),
            Some("OTTY's own logins of this plugin are removed too: 2")
        );
    }

    /// Issue 13: a plugin with no own login has no such line.
    #[test]
    fn the_remove_dialog_names_no_own_logins_when_there_are_none() {
        let mut state = open_state(vec![released_example(), fork()]);

        let _ = reduce_with_own_logins(
            &mut state,
            PluginsIntent::AskRemove(String::from("example")),
            &[("example-fork", 1)],
        );

        assert_eq!(own_logins_line(&state), None);
    }

    /// Issue 13: once the plugin is removed, the binary is told, so the own
    /// login entries of the plugin leave the agents setup. A failed removal
    /// tells nothing.
    #[test]
    fn a_removed_plugin_is_told_once_it_is_gone() {
        let mut state = open_state(vec![released_example()]);
        let _ = reduce(
            &mut state,
            PluginsIntent::AskRemove(String::from("example")),
        );
        let _ = reduce(&mut state, PluginsIntent::Remove);
        let failed = reduce(
            &mut state,
            PluginsIntent::Removed {
                plugin: String::from("example"),
                answer: Err(InstallError::NotInstalled(String::from(
                    "example",
                ))),
            },
        );
        let _ = reduce(&mut state, PluginsIntent::Remove);

        let removed = reduce(
            &mut state,
            PluginsIntent::Removed {
                plugin: String::from("example"),
                answer: Ok(Vec::new()),
            },
        );

        let told = |outcomes: &[PluginsOutcome]| {
            outcomes.iter().any(|outcome| {
                *outcome == PluginsOutcome::Removed(String::from("example"))
            })
        };
        assert!(!told(&failed), "{failed:?}");
        assert!(told(&removed), "{removed:?}");
    }

    /// The answer of a removal says which plugin went: the user may leave
    /// the dialog while it runs, and Agents mode is still told.
    #[test]
    fn a_removal_answer_reports_removed_after_the_dialog_closed() {
        let mut state = open_state(vec![released_example(), fork()]);
        let _ = reduce(
            &mut state,
            PluginsIntent::AskRemove(String::from("example")),
        );
        let _ = reduce(&mut state, PluginsIntent::Remove);
        let _ = reduce(&mut state, PluginsIntent::Back);

        let outcomes = reduce(
            &mut state,
            PluginsIntent::Removed {
                plugin: String::from("example"),
                answer: Ok(vec![fork()]),
            },
        );

        assert!(
            outcomes
                .contains(&PluginsOutcome::Removed(String::from("example"))),
            "{outcomes:?}"
        );
        assert!(!state.is_busy());
    }

    /// While a change runs, Remove asks nothing: one change at a time.
    #[test]
    fn ask_remove_while_busy_changes_nothing() {
        let mut state = open_state(vec![released_example(), fork()]);
        let _ = reduce(
            &mut state,
            PluginsIntent::AskRemove(String::from("example")),
        );
        let _ = reduce(&mut state, PluginsIntent::Remove);
        let _ = reduce(&mut state, PluginsIntent::Back);

        let outcomes = reduce(
            &mut state,
            PluginsIntent::AskRemove(String::from("example-fork")),
        );

        assert!(outcomes.is_empty());
        assert_eq!(state.dialog(), None);
    }

    /// The answer of an install says which plugin came: it is selected even
    /// when the user left the dialog while it ran.
    #[test]
    fn an_install_answer_selects_the_plugin_after_the_dialog_closed() {
        let mut state = open_state(vec![official_example()]);
        let _ =
            reduce(&mut state, PluginsIntent::Found(Ok(Box::new(fork_plan()))));
        let _ = reduce(&mut state, PluginsIntent::Install);
        let _ = reduce(&mut state, PluginsIntent::Back);

        let _ = reduce(
            &mut state,
            PluginsIntent::Installed {
                plugin: String::from("example-fork"),
                answer: Ok(vec![official_example(), fork()]),
            },
        );

        assert_eq!(state.selected(), Some("example-fork"));
        assert!(!state.is_busy());
    }

    #[test]
    fn open_repository_opens_the_repository_it_came_from() {
        let mut state = open_state(vec![official_example()]);

        let outcomes = reduce(
            &mut state,
            PluginsIntent::OpenRepository(String::from("example")),
        );

        assert_eq!(
            outcomes,
            [PluginsOutcome::OpenPage(
                WebPage::parse_plugin_page(
                    "https://github.com/otty-shell/otty-plugin-example"
                )
                .expect("an https page")
            )]
        );
    }

    /// Issue 06 of spec 2026-11-25-agents-review: a repository that is no
    /// `https` page with a host is not opened; it is told as a page that could
    /// not open.
    #[test]
    fn a_repository_that_is_no_https_page_is_told_and_not_opened() {
        let plain = example_from(
            Source::Release {
                url: String::from(
                    "http://github.com/someone/otty-plugin-example",
                ),
            },
            "0.1.0",
        );
        let mut state = open_state(vec![plain]);

        let outcomes = reduce(
            &mut state,
            PluginsIntent::OpenRepository(String::from("example")),
        );

        assert_eq!(
            outcomes,
            [PluginsOutcome::Failed(i18n::link_open_failed(
                WebPageError::NotHttps
            ))]
        );
    }

    #[test]
    fn a_page_that_could_not_open_is_told() {
        let mut state = open_state(vec![official_example()]);
        let error = PageOpenError::NotStarted {
            program: String::from("xdg-open"),
            reason: String::from("not found"),
        };

        let failed = reduce(&mut state, PluginsIntent::PageOpened(Err(error)));
        let opened = reduce(&mut state, PluginsIntent::PageOpened(Ok(())));

        assert_eq!(
            failed,
            [PluginsOutcome::Failed(i18n::link_open_failed(
                "cannot run xdg-open: not found"
            ))]
        );
        assert!(opened.is_empty());
    }

    #[test]
    fn the_daily_timer_asks_for_the_check_when_it_is_due() {
        let mut state = PluginsState::new(Vec::new());

        let outcomes = reduce(&mut state, PluginsIntent::UpdateTick);

        assert_eq!(outcomes, [PluginsOutcome::CheckUpdatesIfDue]);
    }

    /// Issue 19: Copy report of the last failed call of a part puts its
    /// report on the clipboard.
    #[test]
    fn copy_report_of_a_part_copies_its_report() {
        let mut state = open_state(vec![official_example()]);
        let report = String::from("The plugin Example 0.1.0 could not read.");

        let outcomes =
            reduce(&mut state, PluginsIntent::CopyReport(report.clone()));

        assert_eq!(outcomes, [PluginsOutcome::CopyText(report)]);
    }

    /// Issue 37: a right click on a plugin of the left panel opens its menu
    /// at the pointer, and what is selected stays.
    #[test]
    fn a_right_click_opens_the_menu_of_the_plugin_at_the_pointer() {
        let mut state = open_state(vec![official_example(), fork()]);

        let outcomes = reduce(
            &mut state,
            PluginsIntent::OpenMenu(String::from("example-fork")),
        );

        let menu = state.menu().expect("the menu should open");
        assert!(outcomes.is_empty());
        assert_eq!(menu.plugin(), "example-fork");
        assert_eq!(menu.place(), MenuPlace::new(POINTER, SCREEN));
        assert_eq!(state.selected(), Some("example"));
    }

    /// A plugin that is gone, as after a removal elsewhere, opens no menu.
    #[test]
    fn a_plugin_that_is_not_installed_opens_no_menu() {
        let mut state = open_state(vec![official_example()]);

        let _ =
            reduce(&mut state, PluginsIntent::OpenMenu(String::from("gone")));

        assert!(state.menu().is_none());
    }

    /// A press away from the menu, or Esc, closes it.
    #[test]
    fn close_menu_closes_the_menu() {
        let mut state = open_state(vec![official_example()]);
        let _ = reduce(
            &mut state,
            PluginsIntent::OpenMenu(String::from("example")),
        );

        let outcomes = reduce(&mut state, PluginsIntent::CloseMenu);

        assert!(outcomes.is_empty());
        assert!(state.menu().is_none());
    }

    /// Issue 37: each item of the menu sends the intent of the button of the
    /// page, which does what the button does, and the menu closes.
    #[test]
    fn an_item_of_the_menu_does_what_the_page_does_and_closes_the_menu() {
        let id = || String::from("example");
        let items = [
            (
                PluginsIntent::Reload(id()),
                vec![PluginsOutcome::Reload(id())],
            ),
            (
                PluginsIntent::CheckForUpdates(id()),
                vec![PluginsOutcome::CheckUpdate(id())],
            ),
            (PluginsIntent::ShowLog(id()), Vec::new()),
            (PluginsIntent::AskRemove(id()), Vec::new()),
        ];

        for (intent, expected) in items {
            let mut state = open_state(vec![official_example()]);
            let _ = reduce(&mut state, PluginsIntent::OpenMenu(id()));

            let outcomes = reduce(&mut state, intent);

            assert_eq!(outcomes, expected);
            assert!(state.menu().is_none());
        }
    }

    /// Issue 37: Remove… of the menu asks first, as Remove of the page.
    #[test]
    fn remove_of_the_menu_asks_first() {
        let mut state = open_state(vec![official_example(), fork()]);
        let _ = reduce(
            &mut state,
            PluginsIntent::OpenMenu(String::from("example-fork")),
        );

        let outcomes = reduce(
            &mut state,
            PluginsIntent::AskRemove(String::from("example-fork")),
        );

        assert!(outcomes.is_empty());
        assert_eq!(
            state.dialog(),
            Some(&Dialog::Remove {
                plugin: String::from("example-fork"),
                own_logins: 0,
            })
        );
        assert!(state.menu().is_none());
    }

    /// The menu of a plugin removed elsewhere closes with it.
    #[test]
    fn the_menu_of_a_removed_plugin_closes() {
        let mut state = open_state(vec![official_example(), fork()]);
        let _ = reduce(
            &mut state,
            PluginsIntent::OpenMenu(String::from("example-fork")),
        );

        let _ = reduce(
            &mut state,
            PluginsIntent::Changed(Ok(vec![official_example()])),
        );

        assert!(state.menu().is_none());
    }

    /// What the install dialog shows of the install that runs, if any.
    fn install_progress(state: &PluginsState) -> Option<ProgressViewModel> {
        match DialogViewModel::from_state(state) {
            Some(DialogViewModel::Install(dialog)) => dialog.progress,
            other => panic!("the install dialog: {other:?}"),
        }
    }

    /// What the Add plugin dialog shows of the look that runs, if any.
    fn find_progress(state: &PluginsState) -> Option<ProgressViewModel> {
        match DialogViewModel::from_state(state) {
            Some(DialogViewModel::AddUrl { progress, .. }) => progress,
            other => panic!("the Add plugin dialog: {other:?}"),
        }
    }

    /// The step of a download of `example.wasm`: 1.2 of 4.7 MB.
    fn downloading_wasm() -> InstallStep {
        InstallStep::Downloading {
            name: String::from("example.wasm"),
            received: 1_200_000,
            total: Some(4_700_000),
        }
    }

    /// Issue 27 of spec 2026-11-23-accounts-apart-from-profiles: while an
    /// install runs, the install dialog shows the step it reached, a download
    /// with its bytes for the bar; its answer ends the progress.
    #[test]
    fn an_install_shows_each_step_until_it_ends() {
        let mut state = open_state(vec![official_example()]);
        let _ =
            reduce(&mut state, PluginsIntent::Found(Ok(Box::new(fork_plan()))));
        let _ = reduce(&mut state, PluginsIntent::Install);

        let started = install_progress(&state);
        let _ =
            reduce(&mut state, PluginsIntent::Progressed(downloading_wasm()));
        let downloading = install_progress(&state);
        let _ = reduce(
            &mut state,
            PluginsIntent::Progressed(InstallStep::Compiling),
        );
        let compiling = install_progress(&state);
        let _ = reduce(
            &mut state,
            PluginsIntent::Installed {
                plugin: String::from("example-fork"),
                answer: Ok(vec![official_example(), fork()]),
            },
        );

        assert_eq!(
            started,
            Some(ProgressViewModel {
                line: i18n::t(Key::PluginsStepInstalling).to_string(),
                bytes: None,
            })
        );
        assert_eq!(
            downloading,
            Some(ProgressViewModel {
                line: i18n::filled(
                    Key::TplPluginsStepDownloadOf,
                    &[
                        ("name", "example.wasm"),
                        ("done", "1.2 MB"),
                        ("total", "4.7 MB")
                    ]
                ),
                bytes: Some((1_200_000, 4_700_000)),
            })
        );
        assert_eq!(
            compiling,
            Some(ProgressViewModel {
                line: i18n::t(Key::PluginsStepCompiling).to_string(),
                bytes: None,
            })
        );
        assert_eq!(state.step(), None);
        assert_eq!(state.dialog(), None);
    }

    /// Issue 27: a failed install ends its progress and shows why in the
    /// dialog, and Install can be pressed again.
    #[test]
    fn a_failed_install_ends_its_progress_and_says_why() {
        let mut state = open_state(vec![official_example()]);
        let _ =
            reduce(&mut state, PluginsIntent::Found(Ok(Box::new(fork_plan()))));
        let _ = reduce(&mut state, PluginsIntent::Install);
        let _ =
            reduce(&mut state, PluginsIntent::Progressed(downloading_wasm()));
        let failure = InstallError::Compile(String::from("it does not run"));

        let _ = reduce(
            &mut state,
            PluginsIntent::Installed {
                plugin: String::from("example-fork"),
                answer: Err(failure.clone()),
            },
        );
        let after = match DialogViewModel::from_state(&state) {
            Some(DialogViewModel::Install(dialog)) => dialog,
            other => panic!("the install dialog stays: {other:?}"),
        };
        let again = reduce(&mut state, PluginsIntent::Install);

        assert_eq!(after.progress, None);
        assert_eq!(after.error, Some(error_text(&failure)));
        assert_eq!(again.len(), 1);
    }

    /// Issue 27: Next under a link shows the steps of the look for the
    /// release in the Add plugin dialog, and the plugin found ends them.
    #[test]
    fn next_under_a_link_shows_its_steps() {
        let mut state = open_state(Vec::new());
        let _ = reduce(&mut state, PluginsIntent::AddPlugin);
        let _ =
            reduce(&mut state, PluginsIntent::UrlChanged(String::from("x")));
        let _ = reduce(&mut state, PluginsIntent::Find);

        let looking = find_progress(&state);
        let _ = reduce(
            &mut state,
            PluginsIntent::Progressed(InstallStep::ListingReleases),
        );
        let listing = find_progress(&state);
        let _ =
            reduce(&mut state, PluginsIntent::Found(Ok(Box::new(fork_plan()))));

        assert_eq!(
            looking.map(|progress| progress.line),
            Some(i18n::t(Key::PluginsLooking).to_string())
        );
        assert_eq!(
            listing.map(|progress| progress.line),
            Some(i18n::t(Key::PluginsStepListing).to_string())
        );
        assert_eq!(state.step(), None);
    }

    /// Issue 27: Reload shows its steps under the buttons of the page, which
    /// are off meanwhile, so a second Reload asks for nothing; its answer
    /// ends the progress.
    #[test]
    fn reload_shows_its_steps_on_the_page_until_it_ends() {
        let mut state = open_state(vec![crate::testing::local_example()]);

        let asked =
            reduce(&mut state, PluginsIntent::Reload(String::from("example")));
        let again =
            reduce(&mut state, PluginsIntent::Reload(String::from("example")));
        let _ = reduce(
            &mut state,
            PluginsIntent::Progressed(InstallStep::ReadingFolder),
        );
        let reading = page(&state).progress;
        let _ = reloaded(
            &mut state,
            Ok(UpdateOutcome::Updated {
                from: version("0.1.0"),
                to: version("0.1.0"),
            }),
        );

        assert_eq!(asked, [PluginsOutcome::Reload(String::from("example"))]);
        assert!(again.is_empty(), "the first reload runs");
        assert_eq!(
            reading.map(|progress| progress.line),
            Some(i18n::t(Key::PluginsStepReadingFolder).to_string())
        );
        assert_eq!(page(&state).progress, None);
        assert_eq!(state.step(), None);
    }

    /// Issue 27: Reinstall shows its steps on the page until it ends, also
    /// when it fails.
    #[test]
    fn reinstall_shows_its_steps_until_it_fails() {
        let mut state = open_state(vec![released_example()]);

        let _ = reduce(
            &mut state,
            PluginsIntent::Reinstall(String::from("example")),
        );
        let _ =
            reduce(&mut state, PluginsIntent::Progressed(downloading_wasm()));
        let downloading = page(&state).progress;
        let _ = reinstalled(&mut state, Err(InstallError::NoRelease));

        assert_eq!(
            downloading.and_then(|progress| progress.bytes),
            Some((1_200_000, 4_700_000))
        );
        assert_eq!(page(&state).progress, None);
    }

    /// Issue 27: a step that comes while nothing the user asked for runs,
    /// such as one of the daily update check, shows nowhere.
    #[test]
    fn a_step_while_nothing_runs_shows_nowhere() {
        let mut state = open_state(vec![official_example()]);

        let _ = reduce(
            &mut state,
            PluginsIntent::Progressed(InstallStep::ListingReleases),
        );

        assert_eq!(state.step(), None);
        assert_eq!(page(&state).progress, None);
    }

    /// The repository of the OpenAI plugin OTTY recommends.
    const OPENAI_REPOSITORY: &str =
        "https://github.com/otty-shell/openai-plugin";

    /// Issue 28 of spec 2026-11-23-accounts-apart-from-profiles: Install of a
    /// recommended plugin in Add plugin… looks for the release of its
    /// repository, as Next under its pasted link does, and the field shows the
    /// link.
    #[test]
    fn install_of_a_recommended_plugin_looks_for_its_release() {
        let mut state = open_state(Vec::new());
        let _ = reduce(&mut state, PluginsIntent::AddPlugin);

        let outcomes = reduce(
            &mut state,
            PluginsIntent::InstallRecommended(String::from(OPENAI_REPOSITORY)),
        );

        assert_eq!(
            outcomes,
            [PluginsOutcome::FindRelease(String::from(OPENAI_REPOSITORY))]
        );
        assert!(state.is_busy());
        assert_eq!(
            state.dialog(),
            Some(&Dialog::AddUrl {
                url: String::from(OPENAI_REPOSITORY)
            })
        );
    }

    /// Issue 28: while a look for a release runs, Install of a recommended
    /// plugin does nothing, and the link of the first look stays.
    #[test]
    fn install_of_a_recommended_plugin_waits_for_the_look_that_runs() {
        let mut state = open_state(Vec::new());
        let _ = reduce(&mut state, PluginsIntent::AddPlugin);
        let _ = reduce(
            &mut state,
            PluginsIntent::InstallRecommended(String::from(OPENAI_REPOSITORY)),
        );

        let again = reduce(
            &mut state,
            PluginsIntent::InstallRecommended(String::from(
                "https://github.com/otty-shell/opencode-plugin",
            )),
        );

        assert!(again.is_empty());
        assert_eq!(
            state.dialog(),
            Some(&Dialog::AddUrl {
                url: String::from(OPENAI_REPOSITORY)
            })
        );
    }

    /// Issue 28: the Add plugin dialog shows the plugins OTTY recommends, the
    /// installed one marked installed.
    #[test]
    fn the_add_plugin_dialog_shows_the_recommended_plugins() {
        let mut state = open_state(vec![with_id(
            "anthropic",
            "https://github.com/otty-shell/anthropic-plugin",
        )]);
        let _ = reduce(&mut state, PluginsIntent::AddPlugin);

        let recommended = match DialogViewModel::from_state(&state) {
            Some(DialogViewModel::AddUrl { recommended, .. }) => recommended,
            other => panic!("the Add plugin dialog: {other:?}"),
        };

        let installed: Vec<(&str, bool)> = recommended
            .iter()
            .map(|tile| (tile.name, tile.is_installed))
            .collect();
        assert_eq!(
            installed,
            [("Anthropic", true), ("OpenAI", false), ("OpenCode", false)]
        );
    }
}
