//! The main area of Plugins mode (issue 30): the page of the selected
//! plugin, with what it is (its name, version, authors and source), a tag
//! of who reviewed it (issue 36), its parts as cards with a switch each,
//! their kind, description, health and last failed call (issues 35, 36),
//! a newer version that needs a newer OTTY, its actions, why it is broken with Reload or Reinstall (issue 17 of spec
//! 2026-11-23-accounts-apart-from-profiles), and why the catalog of the
//! registry yanked or blocked its version (issue 10 of spec
//! 2026-11-27-plugins-on-trust);
//! or a short line that says what to do when nothing is selected or
//! nothing is installed. What Reload and Check for updates did is a
//! notification, not a line of the page (issue 35).

use std::time::SystemTime;

use iced::widget::svg;
use otty_app_i18n::{self as i18n, Key};
use otty_plugin_manifest::PartRef;
use otty_plugin_types::{
    LastFailure, PluginFailureKind, Source, Trust, VersionMark,
};
use otty_ui_kit::components::status_badge::StatusTone;

use super::broken_reason;
use super::first_action::{FirstAction, is_installer_working};
use super::progress::{ProgressViewModel, page_progress};
use crate::state::{PluginNews, PluginsState};
use crate::types::{ListedPlugin, part_description};
use crate::words::{error_text, kind_text, trust_note, trust_text};

/// What fills the main area.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MainViewModel {
    /// Nothing to show: a title and a short line that says what to do.
    Hint {
        /// "No plugins are installed" or "No plugin selected".
        title: &'static str,
        /// What to do.
        line: &'static str,
    },
    /// The page of the selected plugin.
    Plugin(Box<PluginPageViewModel>),
}

impl MainViewModel {
    /// What fills the main area of `state`, with the ages of the last
    /// failures counted at `now`.
    pub(crate) fn from_state(state: &PluginsState, now: SystemTime) -> Self {
        if state.plugins().is_empty() {
            return Self::Hint {
                title: i18n::t(Key::PluginsEmpty),
                line: i18n::t(Key::PluginsEmptyHint),
            };
        }

        match state.selected().and_then(|id| state.plugin(id)) {
            Some(plugin) => Self::Plugin(Box::new(page(state, plugin, now))),
            None => Self::Hint {
                title: i18n::t(Key::PluginsNoneSelected),
                line: i18n::t(Key::PluginsPickHint),
            },
        }
    }
}

/// The page of one plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PluginPageViewModel {
    /// The plugin id.
    pub(crate) id: String,
    /// Its name.
    pub(crate) name: String,
    /// Its installed version.
    pub(crate) version: String,
    /// What it says it does, from its manifest.
    pub(crate) description: Option<String>,
    /// The tag of who reviewed it, after the version.
    pub(crate) trust: TrustTagViewModel,
    /// Its icon, made once with the list, or `None` for a letter icon.
    pub(crate) icon: Option<svg::Handle>,
    /// Its authors, from its manifest.
    pub(crate) authors: Option<String>,
    /// Where it came from.
    pub(crate) source: SourceViewModel,
    /// Its parts, each with its switch.
    pub(crate) parts: Vec<PartRowViewModel>,
    /// "0.6.0 needs a newer OTTY".
    pub(crate) too_new: Option<String>,
    /// Why it is broken, in the error colour with Reload or Reinstall,
    /// such as "The manifest of version 0.1.9 can not be read: unknown
    /// field `api`", or because the catalog blocks its version; its header
    /// shows the broken plugin icon then.
    pub(crate) broken: Option<String>,
    /// Why the catalog yanked its version, in the warning colour, with
    /// Update as its first action, or Remove when nothing newer runs here.
    pub(crate) yanked: Option<String>,
    /// Reload, Reinstall or Check for updates, first in its row of
    /// buttons.
    pub(crate) first_action: FirstAction,
    /// Whether the installer works: the first action and Remove do
    /// nothing.
    pub(crate) is_installer_working: bool,
    /// Why the latest switch failed.
    pub(crate) error: Option<String>,
    /// Whether a change runs: the switches do nothing.
    pub(crate) is_busy: bool,
    /// The step of its Reload, Reinstall or Check for updates while it
    /// runs, under its buttons, which are off.
    pub(crate) progress: Option<ProgressViewModel>,
}

/// The tag of who reviewed a plugin, such as "Official", with its note in
/// the tooltip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TrustTagViewModel {
    /// "Official", "Community" or "Local".
    pub(crate) label: &'static str,
    /// "Official plugin: reviewed by the OTTY team".
    pub(crate) note: &'static str,
    /// Whether the tag has the warn tone: a community plugin is reviewed
    /// by its author only.
    pub(crate) is_warn: bool,
}

/// Where a plugin came from, the Source fact of its page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SourceViewModel {
    /// The folder on this computer it was installed from.
    Folder(String),
    /// The link of the repository it was installed from; a press opens it.
    Repository(String),
}

/// One part of a plugin as a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PartRowViewModel {
    /// The part.
    pub(crate) part: PartRef,
    /// Its name, such as "Coder".
    pub(crate) name: String,
    /// Its kind for its tag: "Agent" or "Provider".
    pub(crate) kind: &'static str,
    /// What it does, one sentence from the manifest.
    pub(crate) description: Option<String>,
    /// Whether it is on.
    pub(crate) is_on: bool,
    /// Its health badge: "Working", "Paused", "Failed" or "Off", with
    /// its tone.
    pub(crate) health: PartHealthView,
    /// Whether it is paused after three failures in a row: Try again.
    pub(crate) is_paused: bool,
    /// The last call of the part that failed or that the host refused,
    /// for plugin authors (issue 19).
    pub(crate) last_failure: Option<LastFailureViewModel>,
}

/// The health badge of a part: its word and its tone, from the first that
/// holds of off, failed with its broken plugin, paused after three
/// failures, and working.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PartHealthView {
    /// "Off", "Failed", "Paused" or "Working".
    pub(crate) text: &'static str,
    /// Neutral, error, warn or ok, in the same order.
    pub(crate) tone: StatusTone,
}

impl PartHealthView {
    /// The health of a part that `is_on`, `is_paused`, of a plugin that
    /// `is_broken`.
    pub(crate) fn of(is_on: bool, is_paused: bool, is_broken: bool) -> Self {
        let (key, tone) = if !is_on {
            (Key::PluginsHealthOff, StatusTone::Neutral)
        } else if is_broken {
            (Key::PluginsHealthFailed, StatusTone::Error)
        } else if is_paused {
            (Key::PluginsHealthPaused, StatusTone::Warn)
        } else {
            (Key::PluginsHealthWorking, StatusTone::Ok)
        };

        Self {
            text: i18n::t(key),
            tone,
        }
    }
}

/// The last failed call of a part: when, which call and the kind of
/// error, never a value, a key or session text, and its report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LastFailureViewModel {
    /// "Last failure 5 min ago: read-usage, the plugin did not finish in
    /// time".
    pub(crate) text: String,
    /// The report Copy report puts on the clipboard.
    pub(crate) report: String,
}

/// The reason of `error` for the page of a plugin.
pub(crate) fn failed(error: &otty_plugin_types::InstallError) -> PluginNews {
    PluginNews::Failed(error_text(error))
}

/// The page of `plugin`, with the ages of the last failures counted at
/// `now`.
fn page(
    state: &PluginsState,
    plugin: &ListedPlugin,
    now: SystemTime,
) -> PluginPageViewModel {
    let installed = &plugin.installed();
    let id = plugin.id();
    let manifest = plugin.manifest();
    let broken = broken_reason(state, plugin);

    let parts = installed
        .parts()
        .iter()
        .map(|part| {
            let reference = part.part();
            let is_paused = is_paused(state, id, reference);
            let name = plugin.part_name(reference);
            PartRowViewModel {
                kind: kind_text(reference),
                description: part_description(manifest, reference),
                is_on: part.is_on(),
                health: PartHealthView::of(
                    part.is_on(),
                    is_paused,
                    broken.is_some(),
                ),
                is_paused,
                name,
                last_failure: last_failure(state, id, reference)
                    .map(|last| last_failure_line(last, now)),
                part: reference.clone(),
            }
        })
        .collect();
    let yanked = yanked_text(plugin);
    let too_new = state.too_new_of(id).map(|version| {
        i18n::filled(Key::TplPluginsTooNew, &[("version", version)])
    });
    let authors = manifest
        .map(|manifest| i18n::list(manifest.plugin().authors()))
        .filter(|authors| !authors.is_empty());
    let description = manifest
        .and_then(|manifest| manifest.plugin().description())
        .map(String::from);
    // An error while a dialog is open belongs to the dialog.
    let error = state
        .error()
        .filter(|_| state.dialog().is_none())
        .map(String::from);

    PluginPageViewModel {
        id: id.to_string(),
        name: installed.name().to_string(),
        version: installed.version().to_string(),
        description,
        trust: TrustTagViewModel {
            label: trust_text(installed.trust()),
            note: trust_note(installed.trust()),
            is_warn: installed.trust() == Trust::Community,
        },
        icon: state.icon(id).cloned(),
        authors,
        source: source_of(installed.source()),
        parts,
        too_new,
        broken,
        yanked,
        first_action: FirstAction::of(state, plugin),
        is_installer_working: is_installer_working(state),
        error,
        is_busy: state.is_busy(),
        progress: page_progress(state, id),
    }
}

/// Why the catalog yanked the installed version of `plugin`: update it,
/// or remove it when nothing newer runs here.
fn yanked_text(plugin: &ListedPlugin) -> Option<String> {
    let Some(VersionMark::Yanked { reason, can_update }) = plugin.mark() else {
        return None;
    };

    let key = if *can_update {
        Key::TplPluginsYanked
    } else {
        Key::TplPluginsYankedNoUpdate
    };
    Some(i18n::filled(
        key,
        &[
            ("version", &plugin.installed().version().to_string()),
            ("reason", reason),
        ],
    ))
}

/// Where a plugin came from: the folder, or the link of the repository.
fn source_of(source: &Source) -> SourceViewModel {
    match source {
        Source::Registry { repository } => {
            SourceViewModel::Repository(repository.clone())
        },
        Source::Local { folder } => {
            SourceViewModel::Folder(folder.display().to_string())
        },
    }
}

/// Whether the part `part` of the plugin `id` is paused.
fn is_paused(state: &PluginsState, id: &str, part: &PartRef) -> bool {
    state.running_plugin(id).is_some_and(|running| {
        running
            .parts
            .iter()
            .any(|loaded| &loaded.part == part && loaded.is_paused)
    })
}

/// The last failed call of the part `part` of the plugin `id`, while it
/// runs.
fn last_failure<'a>(
    state: &'a PluginsState,
    id: &str,
    part: &PartRef,
) -> Option<&'a LastFailure> {
    let running = state.running_plugin(id)?;

    running
        .parts
        .iter()
        .find(|loaded| &loaded.part == part)
        .and_then(|loaded| loaded.last_failure.as_ref())
}

/// The line of `last`, as old as it is at `now`, with its report.
fn last_failure_line(
    last: &LastFailure,
    now: SystemTime,
) -> LastFailureViewModel {
    let failure = last.failure();
    let kind = match failure.kind() {
        PluginFailureKind::CouldNotRead(reason) => i18n::filled(
            Key::TplPluginsFailureReason,
            &[
                ("kind", i18n::plugin_failure_text(failure.kind())),
                ("reason", reason),
            ],
        ),
        kind => i18n::plugin_failure_text(kind).to_string(),
    };

    LastFailureViewModel {
        text: i18n::filled(
            Key::TplPluginsLastFailure,
            &[
                ("time", &i18n::time_ago_since(now, last.at())),
                ("call", failure.call()),
                ("kind", &kind),
            ],
        ),
        report: failure.report(),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use otty_plugin_manifest::Manifest;
    use otty_plugin_types::fixtures::{example_manifest, with_part_on};
    use otty_plugin_types::{PluginFailure, PluginPart};

    use super::*;
    use crate::testing::{
        agent, local_example, official_example, released_example,
        running_example, running_example_failed,
    };

    /// `plugins` installed and `example` selected.
    fn selected(plugins: Vec<ListedPlugin>) -> PluginsState {
        let mut state = PluginsState::new(plugins);
        state.select(Some(String::from("example")));

        state
    }

    fn page_of(state: &PluginsState, now: SystemTime) -> PluginPageViewModel {
        match MainViewModel::from_state(state, now) {
            MainViewModel::Plugin(page) => *page,
            other => panic!("the page of a plugin: {other:?}"),
        }
    }

    /// Issue 30: with nothing installed, the main area says to add a
    /// plugin.

    #[test]
    fn the_health_of_a_part_says_its_state_in_its_tone() {
        let cases = [
            (
                (false, true, true),
                Key::PluginsHealthOff,
                StatusTone::Neutral,
            ),
            (
                (true, true, true),
                Key::PluginsHealthFailed,
                StatusTone::Error,
            ),
            (
                (true, true, false),
                Key::PluginsHealthPaused,
                StatusTone::Warn,
            ),
            (
                (true, false, false),
                Key::PluginsHealthWorking,
                StatusTone::Ok,
            ),
        ];

        for ((is_on, is_paused, is_broken), key, tone) in cases {
            let health = PartHealthView::of(is_on, is_paused, is_broken);

            assert_eq!(health.text, i18n::t(key), "{key:?}");
            assert_eq!(health.tone, tone, "{key:?}");
        }
    }

    /// The page takes its first action and the installer rule from
    /// [`FirstAction`]: Check for updates of another plugin turns them
    /// off here too.
    #[test]
    fn the_page_has_its_first_action_off_while_the_installer_works() {
        let mut state = selected(vec![released_example()]);
        let idle = page_of(&state, crate::testing::now());
        state.start_work_on(String::from("another"));

        let working = page_of(&state, crate::testing::now());

        assert_eq!(idle.first_action, FirstAction::CheckForUpdates);
        assert!(!idle.is_installer_working);
        assert!(working.is_installer_working);
        assert_eq!(working.progress, None, "the step is of the other plugin");
    }

    #[test]
    fn with_nothing_installed_the_line_says_to_add_a_plugin() {
        let state = PluginsState::new(Vec::new());

        let vm = MainViewModel::from_state(&state, crate::testing::now());

        assert_eq!(
            vm,
            MainViewModel::Hint {
                title: i18n::t(Key::PluginsEmpty),
                line: i18n::t(Key::PluginsEmptyHint),
            }
        );
    }

    /// Issue 30: with plugins installed and none selected, the main area
    /// says to pick one.
    #[test]
    fn with_nothing_selected_the_line_says_to_pick_a_plugin() {
        let state = PluginsState::new(vec![official_example()]);

        let vm = MainViewModel::from_state(&state, crate::testing::now());

        assert_eq!(
            vm,
            MainViewModel::Hint {
                title: i18n::t(Key::PluginsNoneSelected),
                line: i18n::t(Key::PluginsPickHint),
            }
        );
    }

    /// Issue 30, 35, 36: the page says what the plugin is: its name,
    /// version, authors and source, and a tag of who reviewed it with its
    /// note in the tooltip. The source of a plugin from a repository is
    /// the repository.
    #[test]
    fn the_page_says_what_the_plugin_is() {
        let state = selected(vec![official_example()]);

        let page = page_of(&state, crate::testing::now());

        assert_eq!(page.name, "Example");
        assert_eq!(page.version, "0.1.0");
        assert_eq!(page.authors.as_deref(), Some("OTTY team"));
        assert_eq!(
            page.source,
            SourceViewModel::Repository(String::from(
                "https://github.com/otty-shell/otty-plugin-example"
            ))
        );
        assert_eq!(
            page.trust,
            TrustTagViewModel {
                label: i18n::t(Key::PluginsOfficial),
                note: i18n::t(Key::PluginsOfficialNote),
                is_warn: false,
            }
        );
        assert!(page.description.is_some());
        assert_ne!(page.first_action, FirstAction::Reload);
    }

    /// Owner, 2026-11-22: a community plugin is reviewed by its author
    /// only, so its tag has the warn tone.
    #[test]
    fn a_community_plugin_has_a_warn_tag() {
        let state = selected(vec![released_example()]);

        let page = page_of(&state, crate::testing::now());

        assert_eq!(
            page.trust,
            TrustTagViewModel {
                label: i18n::t(Key::PluginsCommunity),
                note: i18n::t(Key::PluginsCommunityNote),
                is_warn: true,
            }
        );
    }

    /// Issue 09, 35, 36: the page lists the parts with their kind,
    /// description, switch and health.
    #[test]
    fn each_part_shows_its_kind_description_and_health() {
        let state = selected(vec![official_example()]);

        let page = page_of(&state, crate::testing::now());

        let names: Vec<(&str, &str)> = page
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
        assert!(page.parts.iter().all(|part| part.is_on));
        assert!(
            page.parts
                .iter()
                .all(|part| part.health.text
                    == i18n::t(Key::PluginsHealthWorking))
        );
        assert_eq!(
            page.parts[0].description.as_deref(),
            Some("Finds Example Agent sessions, tokens and their money.")
        );
        assert_eq!(
            page.parts[1].description.as_deref(),
            Some("Reads the limits of Example Cloud accounts.")
        );
    }

    /// Issue 36: a part whose manifest says nothing of what it does shows
    /// no description.
    #[test]
    fn a_part_without_a_description_shows_none() {
        let text = example_manifest("0.1.0").replace(
            "description = \"Finds Example Agent sessions, tokens and their money.\"\n",
            "",
        );
        let plugin = official_example()
            .with_manifest(Ok(Manifest::parse(&text).expect("valid")));
        let state = selected(vec![plugin]);

        let page = page_of(&state, crate::testing::now());

        assert_eq!(page.parts[0].description, None);
        assert!(page.parts[1].description.is_some());
    }

    /// Issue 09, 35, 36: a local plugin shows its folder as the source,
    /// no row of the repository its manifest names, and Reload in place
    /// of Check for updates.
    #[test]
    fn a_local_plugin_shows_its_folder_and_reloads() {
        let state = selected(vec![local_example()]);

        let page = page_of(&state, crate::testing::now());

        assert_eq!(page.trust.label, i18n::t(Key::PluginsLocal));
        assert_eq!(page.trust.note, i18n::t(Key::PluginsLocalNote));
        assert_eq!(
            page.source,
            SourceViewModel::Folder(String::from("/work/otty-plugin-example"))
        );
        assert_eq!(page.first_action, FirstAction::Reload);
    }

    #[test]
    fn a_part_that_is_off_shows_its_switch_off() {
        let mut plugin = official_example();
        let installed =
            with_part_on(plugin.installed().clone(), &agent(), false);
        plugin = plugin.with_installed(installed);
        let state = selected(vec![plugin]);

        let page = page_of(&state, crate::testing::now());

        assert!(!page.parts[0].is_on);
        assert_eq!(page.parts[0].health.text, i18n::t(Key::PluginsHealthOff));
        assert!(page.parts[1].is_on);
    }

    /// Decision 8: a part paused after three failures in a row shows Try
    /// again; the plugin's other part does not.
    #[test]
    fn a_paused_part_is_marked_paused() {
        let mut state = selected(vec![official_example()]);
        state.set_snapshot(running_example("", true, None));

        let page = page_of(&state, crate::testing::now());

        assert!(page.parts[0].is_paused);
        assert_eq!(
            page.parts[0].health.text,
            i18n::t(Key::PluginsHealthPaused)
        );
        assert!(!page.parts[1].is_paused);
    }

    /// Issue 19: the card of a part shows its last failed call, with its
    /// time and kind and no value, and Copy report; the plugin's other
    /// part, which did not fail, shows none.
    #[test]
    fn a_part_shows_its_last_failed_call_and_its_report() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let failed_at = now - Duration::from_secs(5 * 60);
        let part = PluginPart::new(
            "example",
            "Example",
            "0.1.0",
            "https://github.com/otty-shell/otty-plugin-example",
            "example-agent",
        );
        let failure = PluginFailure::new(
            part,
            "read-usage",
            PluginFailureKind::CouldNotRead("host error: not allowed"),
        );
        let mut state = selected(vec![official_example()]);
        state.set_snapshot(running_example_failed(LastFailure::new(
            failure.clone(),
            failed_at,
        )));

        let page = page_of(&state, now);

        let kind = format!(
            "{} (host error: not allowed)",
            i18n::t(Key::PluginFailureCouldNotRead)
        );
        assert_eq!(
            page.parts[0].last_failure,
            Some(LastFailureViewModel {
                text: i18n::filled(
                    Key::TplPluginsLastFailure,
                    &[
                        ("time", &i18n::time_ago(Duration::from_secs(300))),
                        ("call", "read-usage"),
                        ("kind", &kind),
                    ],
                ),
                report: failure.report(),
            })
        );
        assert_eq!(page.parts[1].last_failure, None);
    }

    /// Issue 35: a version for a newer OTTY stays on the page; a failed
    /// check does not, it is a notification.
    #[test]
    fn a_version_for_a_newer_otty_stays_on_the_page() {
        let mut state = selected(vec![official_example()]);
        state.set_news("example", PluginNews::Failed(String::from("offline")));
        state.set_too_new("example", Some(String::from("0.6.0")));

        let page = page_of(&state, crate::testing::now());

        assert_eq!(
            page.too_new,
            Some(i18n::filled(Key::TplPluginsTooNew, &[("version", "0.6.0")]))
        );
    }

    /// Issue 10 of spec 2026-11-27-plugins-on-trust: a yanked version
    /// shows why, with Update when a newer version runs here and the words
    /// of Remove when none does.
    #[test]
    fn a_yanked_version_shows_why_and_what_to_do() {
        let yanked = |can_update| {
            selected(vec![official_example().with_mark(VersionMark::Yanked {
                reason: String::from("counts wrong"),
                can_update,
            })])
        };

        let with_newer = page_of(&yanked(true), crate::testing::now());
        let alone = page_of(&yanked(false), crate::testing::now());

        let values = [("version", "0.1.0"), ("reason", "counts wrong")];
        assert_eq!(
            with_newer.yanked,
            Some(i18n::filled(Key::TplPluginsYanked, &values))
        );
        assert_eq!(with_newer.first_action, FirstAction::Update);
        assert_eq!(with_newer.broken, None);
        assert_eq!(
            alone.yanked,
            Some(i18n::filled(Key::TplPluginsYankedNoUpdate, &values))
        );
        assert_eq!(alone.first_action, FirstAction::CheckForUpdates);
    }

    /// Issue 10: a blocked version shows why in the error colour, as a
    /// broken plugin, and its parts are not "Working".
    #[test]
    fn a_blocked_version_is_shown_broken_with_why() {
        let state = selected(vec![official_example().with_mark(
            VersionMark::Blocked {
                reason: String::from("steals keys"),
            },
        )]);

        let page = page_of(&state, crate::testing::now());

        assert_eq!(
            page.broken,
            Some(i18n::filled(
                Key::TplPluginsBlocked,
                &[("version", "0.1.0"), ("reason", "steals keys")],
            ))
        );
        assert!(
            page.parts
                .iter()
                .all(|part| part.health.text
                    == i18n::t(Key::PluginsHealthFailed))
        );
    }

    /// Issue 17 of spec 2026-11-23-accounts-apart-from-profiles: a local
    /// plugin whose installed manifest still holds `[api]` is shown
    /// broken, with the reason and Reload, and its parts are not
    /// "Working".
    #[test]
    fn a_plugin_whose_manifest_can_not_be_read_is_shown_broken() {
        let state = selected(vec![crate::testing::broken_local_example()]);

        let page = page_of(&state, crate::testing::now());

        assert_eq!(
            page.broken,
            Some(i18n::filled(
                Key::TplPluginsManifestUnreadable,
                &[("version", "0.1.0"), ("reason", "unknown field `api`")],
            ))
        );
        assert_eq!(page.first_action, FirstAction::Reload);
        assert_eq!(page.description, None);
        assert!(page.parts.iter().all(|part| {
            part.health.text == i18n::t(Key::PluginsHealthFailed)
                && part.health.text != i18n::t(Key::PluginsHealthWorking)
        }));
    }

    /// Issue 23 of spec 2026-11-25-agents-review: a plugin whose
    /// installed files are not the ones OTTY installed is shown broken
    /// with "changed outside OTTY", whether the listing or the load found
    /// it.
    #[test]
    fn a_plugin_whose_files_changed_is_shown_broken() {
        let listed = released_example().with_manifest(Err(
            otty_plugin_types::InstalledFilesError::Changed {
                file: String::from("otty-plugin.toml"),
            },
        ));
        let mut loaded = selected(vec![released_example()]);
        loaded
            .set_load_failures(vec![crate::testing::files_changed("example")]);

        let from_listing =
            page_of(&selected(vec![listed]), crate::testing::now());
        let from_load = page_of(&loaded, crate::testing::now());

        let text =
            i18n::filled(Key::TplPluginsFilesChanged, &[("name", "Example")]);
        assert_eq!(from_listing.broken, Some(text.clone()));
        assert_eq!(from_load.broken, Some(text));
    }

    /// Issue 17: a plugin the binary could not load is shown broken with
    /// the host's reason; a part that is off stays "Off".
    #[test]
    fn a_plugin_that_failed_to_load_is_shown_broken() {
        let mut plugin = official_example();
        let installed =
            with_part_on(plugin.installed().clone(), &agent(), false);
        plugin = plugin.with_installed(installed);
        let mut state = selected(vec![plugin]);
        state.set_load_failures(vec![crate::testing::load_failure(
            "example",
            "The .wasm exports the `language` contract twice",
        )]);

        let page = page_of(&state, crate::testing::now());

        assert_eq!(
            page.broken,
            Some(i18n::filled(
                Key::TplPluginsLoadFailed,
                &[(
                    "reason",
                    "The .wasm exports the `language` contract twice"
                )],
            ))
        );
        assert_ne!(page.first_action, FirstAction::Reload);
        assert_eq!(page.parts[0].health.text, i18n::t(Key::PluginsHealthOff));
        assert_eq!(
            page.parts[1].health.text,
            i18n::t(Key::PluginsHealthFailed)
        );
    }

    /// Issue 17: a plugin that reads and loads fine is not broken and
    /// keeps its own icon; a failure of another plugin does not touch it.
    #[test]
    fn a_healthy_plugin_is_not_broken_and_keeps_its_icon() {
        let plugin = official_example()
            .with_icon(crate::testing::agent(), b"<svg/>".to_vec());
        let mut state = selected(vec![plugin]);
        state.set_load_failures(vec![crate::testing::load_failure(
            "other", "no file",
        )]);

        let page = page_of(&state, crate::testing::now());

        assert_eq!(page.broken, None);
        assert_eq!(
            page.icon,
            Some(svg::Handle::from_memory(b"<svg/>".as_slice()))
        );
        assert!(
            page.parts
                .iter()
                .all(|part| part.health.text
                    == i18n::t(Key::PluginsHealthWorking))
        );
    }

    /// The error of an open dialog shows in the dialog, not on the page.
    #[test]
    fn an_error_shows_on_the_page_only_without_a_dialog() {
        let mut state = selected(vec![official_example()]);
        state.set_error(Some(String::from("disk full")));
        let on_page = page_of(&state, crate::testing::now()).error;

        state.show(crate::state::Dialog::Log(String::from("example")));
        state.set_error(Some(String::from("disk full")));

        assert_eq!(on_page.as_deref(), Some("disk full"));
        assert_eq!(page_of(&state, crate::testing::now()).error, None);
    }
}
