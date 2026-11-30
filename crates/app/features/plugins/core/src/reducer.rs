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
mod tests;
