//! The overlays of Agents mode, the dialogs and the menu that lie over the
//! window, and what the user's input does to each while it is on top:
//! whether it waits for an answer, what Esc sends and which intents answer
//! it. The binary routes the input with these rules (issue 08 of spec
//! 2026-11-27-agents-review-followups).

use otty_app_slots::OverlayKind;

use crate::accounts::add_account_dialog::AddAccountIntent;
use crate::accounts::key_dialog::KeyDialogIntent;
use crate::event::AgentsIntent;
use crate::found_report::FoundReportIntent;
use crate::keyring::KeyringDialogIntent;
use crate::profiles::profile_dialog::ProfileDialogIntent;
use crate::remove_dialog::RemoveDialogIntent;
use crate::rename_dialog::RenameIntent;
use crate::sessions::new_session_dialog::NewSessionDialogIntent;

/// An overlay of Agents mode: a dialog or a menu that lies over the window
/// and takes the user's input first.
///
/// # Examples
///
/// ```
/// use otty_app_agents::{AgentsIntent, AgentsOverlay, RemoveDialogIntent};
/// use otty_app_slots::OverlayKind;
///
/// let dialog = AgentsOverlay::RemoveDialog;
///
/// assert_eq!(dialog.kind(), OverlayKind::Dialog);
/// assert_eq!(
///     dialog.escape_intent(),
///     AgentsIntent::RemoveDialog(RemoveDialogIntent::Cancelled)
/// );
/// assert!(
///     dialog.answers(&AgentsIntent::RemoveDialog(
///         RemoveDialogIntent::Confirmed
///     ))
/// );
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentsOverlay {
    /// The dialog that adds or edits a profile.
    ProfileDialog,
    /// The dialog that adds an account by OTTY's own login.
    AddAccountDialog,
    /// The dialog of a key a plugin part asks for.
    KeyDialog,
    /// The dialog that names an account or a profile.
    RenameDialog,
    /// The dialog that asks before a profile is removed.
    RemoveDialog,
    /// The dialog that asks to allow the read of the system keyring.
    KeyringDialog,
    /// The statistics dialog of a session or a project.
    StatsDialog,
    /// The New session dialog.
    NewSessionDialog,
    /// The Found by OTTY report of the first start.
    FoundReport,
    /// A menu: the funnel menu of the projects, the profiles of New
    /// session, the menu of a session, of a profile or of an account, or
    /// the "⋯" of All accounts or All profiles.
    Menu,
}

impl AgentsOverlay {
    /// Whether the overlay is a menu or a dialog. A click outside a menu
    /// closes it; a dialog waits for one of its [`AgentsOverlay::answers`].
    pub fn kind(self) -> OverlayKind {
        match self {
            AgentsOverlay::Menu => OverlayKind::Menu,
            _ => OverlayKind::Dialog,
        }
    }

    /// What Esc sends while the overlay is on top: Cancel or Close of a
    /// dialog, or the close of the menu.
    pub fn escape_intent(self) -> AgentsIntent {
        match self {
            AgentsOverlay::ProfileDialog => {
                AgentsIntent::ProfileDialog(ProfileDialogIntent::Cancelled)
            },
            AgentsOverlay::AddAccountDialog => {
                AgentsIntent::AddAccount(AddAccountIntent::Cancelled)
            },
            AgentsOverlay::KeyDialog => {
                AgentsIntent::KeyDialog(KeyDialogIntent::Cancelled)
            },
            AgentsOverlay::RenameDialog => {
                AgentsIntent::Rename(RenameIntent::Cancelled)
            },
            AgentsOverlay::RemoveDialog => {
                AgentsIntent::RemoveDialog(RemoveDialogIntent::Cancelled)
            },
            AgentsOverlay::KeyringDialog => {
                AgentsIntent::KeyringDialog(KeyringDialogIntent::NotNow)
            },
            AgentsOverlay::StatsDialog => AgentsIntent::CloseStats,
            AgentsOverlay::NewSessionDialog => AgentsIntent::NewSessionDialog(
                NewSessionDialogIntent::Cancelled,
            ),
            AgentsOverlay::FoundReport => {
                AgentsIntent::FoundReport(FoundReportIntent::Closed)
            },
            AgentsOverlay::Menu => AgentsIntent::CloseMenu,
        }
    }

    /// Whether `intent` answers the dialog: typing in it, its buttons and
    /// choices, its close cross, Esc in its fields and a press on the
    /// dimmed area around it, which sends what the cross sends. The answer
    /// of a read the dialog asked for arrives on its own, so it is none.
    /// A menu takes no answers: what it sends comes marked as sent from it.
    pub fn answers(self, intent: &AgentsIntent) -> bool {
        match self {
            // Every field, choice and button of the profile dialog.
            AgentsOverlay::ProfileDialog => {
                matches!(intent, AgentsIntent::ProfileDialog(_))
            },
            // The select, Continue, Cancel and Manage plugins… of the Add
            // account dialog.
            AgentsOverlay::AddAccountDialog => {
                matches!(intent, AgentsIntent::AddAccount(_))
            },
            // Every field, choice and button of the key dialog.
            AgentsOverlay::KeyDialog => {
                matches!(intent, AgentsIntent::KeyDialog(_))
            },
            // The name field, Save, Cancel and Esc of the Rename dialog.
            AgentsOverlay::RenameDialog => {
                matches!(intent, AgentsIntent::Rename(_))
            },
            // Remove and Cancel.
            AgentsOverlay::RemoveDialog => {
                matches!(intent, AgentsIntent::RemoveDialog(_))
            },
            // Allow and Not now.
            AgentsOverlay::KeyringDialog => {
                matches!(intent, AgentsIntent::KeyringDialog(_))
            },
            // Close, the cross and everything of its usage block: the list
            // of its period drop-down, its tabs and its rows.
            AgentsOverlay::StatsDialog => matches!(
                intent,
                AgentsIntent::CloseStats
                    | AgentsIntent::OpenPeriodMenu
                    | AgentsIntent::PickPeriod(_)
                    | AgentsIntent::ShowUsageTab(_)
                    | AgentsIntent::PickUsageRow(_)
                    | AgentsIntent::HoverUsageRow(_)
            ),
            // Every field, suggestion and button of the New session dialog.
            AgentsOverlay::NewSessionDialog => {
                matches!(intent, AgentsIntent::NewSessionDialog(_))
            },
            // Done and the button of each need.
            AgentsOverlay::FoundReport => {
                matches!(intent, AgentsIntent::FoundReport(_))
            },
            AgentsOverlay::Menu => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use otty_agents::{AgentCommand, AgentId, Profile, ProfileId};

    use super::*;
    use crate::folder_field::FolderFieldIntent;
    use crate::need::NeedAction;
    use crate::profiles::profile_dialog::FolderChoice;
    use crate::usage::{UsagePeriod, UsageTab};

    /// Every overlay of the mode.
    const OVERLAYS: [AgentsOverlay; 10] = [
        AgentsOverlay::ProfileDialog,
        AgentsOverlay::AddAccountDialog,
        AgentsOverlay::KeyDialog,
        AgentsOverlay::RenameDialog,
        AgentsOverlay::RemoveDialog,
        AgentsOverlay::KeyringDialog,
        AgentsOverlay::StatsDialog,
        AgentsOverlay::NewSessionDialog,
        AgentsOverlay::FoundReport,
        AgentsOverlay::Menu,
    ];

    /// Each dialog with what the user answers it: typing, its choices, its
    /// buttons, the close cross and Esc in a field.
    fn dialogs_with_answers() -> [(AgentsOverlay, Vec<AgentsIntent>); 9] {
        let profile_folder = |intent| {
            AgentsIntent::ProfileDialog(ProfileDialogIntent::Folder(intent))
        };
        let new_session = AgentsIntent::NewSessionDialog;
        let new_session_folder =
            |intent| new_session(NewSessionDialogIntent::Folder(intent));
        let work = Profile::added(
            ProfileId::new("codex-work"),
            AgentId::new("codex"),
            "Codex (Work)",
            std::path::PathBuf::from("/home/user/.codex-work"),
        );

        [
            (
                AgentsOverlay::ProfileDialog,
                vec![
                    AgentsIntent::ProfileDialog(
                        ProfileDialogIntent::NameChanged(String::from(
                            "Semrush",
                        )),
                    ),
                    AgentsIntent::ProfileDialog(
                        ProfileDialogIntent::FolderChoicePicked(
                            FolderChoice::Typed,
                        ),
                    ),
                    profile_folder(FolderFieldIntent::Changed(String::from(
                        "~/.claude-semrush",
                    ))),
                    profile_folder(FolderFieldIntent::SuggestionPicked(0)),
                    profile_folder(FolderFieldIntent::SuggestionHighlighted(
                        Some(0),
                    )),
                    profile_folder(FolderFieldIntent::SuggestionsClosed),
                    AgentsIntent::ProfileDialog(ProfileDialogIntent::Submitted),
                    AgentsIntent::ProfileDialog(ProfileDialogIntent::Cancelled),
                ],
            ),
            (
                AgentsOverlay::AddAccountDialog,
                [
                    AddAccountIntent::ProviderListToggled,
                    AddAccountIntent::ProviderPicked(0),
                    AddAccountIntent::Continued,
                    AddAccountIntent::PluginsOpened,
                    AddAccountIntent::Cancelled,
                ]
                .map(AgentsIntent::AddAccount)
                .to_vec(),
            ),
            (
                AgentsOverlay::KeyDialog,
                [
                    KeyDialogIntent::KeyChoicePicked(
                        crate::KeyPlaceChoice::Variable,
                    ),
                    KeyDialogIntent::KeyChanged(String::from(
                        "EXAMPLE_ADMIN_KEY",
                    )),
                    KeyDialogIntent::PageOpened,
                    KeyDialogIntent::Submitted,
                    KeyDialogIntent::Cancelled,
                ]
                .map(AgentsIntent::KeyDialog)
                .to_vec(),
            ),
            (
                AgentsOverlay::RenameDialog,
                [
                    RenameIntent::NameChanged(String::from("Work")),
                    RenameIntent::Submitted,
                    RenameIntent::Cancelled,
                ]
                .map(AgentsIntent::Rename)
                .to_vec(),
            ),
            (
                AgentsOverlay::RemoveDialog,
                vec![
                    AgentsIntent::RemoveDialog(RemoveDialogIntent::Confirmed),
                    AgentsIntent::RemoveDialog(RemoveDialogIntent::Cancelled),
                ],
            ),
            (
                AgentsOverlay::KeyringDialog,
                vec![
                    AgentsIntent::KeyringDialog(KeyringDialogIntent::Allowed),
                    AgentsIntent::KeyringDialog(KeyringDialogIntent::NotNow),
                ],
            ),
            (
                AgentsOverlay::StatsDialog,
                vec![
                    AgentsIntent::CloseStats,
                    AgentsIntent::OpenPeriodMenu,
                    AgentsIntent::PickPeriod(UsagePeriod::Today),
                    AgentsIntent::ShowUsageTab(UsageTab::ByProfile),
                    AgentsIntent::PickUsageRow(String::from("Codex")),
                    AgentsIntent::HoverUsageRow(None),
                ],
            ),
            (
                AgentsOverlay::NewSessionDialog,
                vec![
                    new_session_folder(FolderFieldIntent::Changed(
                        String::from("~/projects"),
                    )),
                    new_session_folder(FolderFieldIntent::SuggestionPicked(0)),
                    new_session_folder(
                        FolderFieldIntent::SuggestionHighlighted(Some(0)),
                    ),
                    new_session_folder(FolderFieldIntent::SuggestionsClosed),
                    new_session(NewSessionDialogIntent::ProfileListToggled),
                    new_session(NewSessionDialogIntent::ProfilePicked(work)),
                    new_session(NewSessionDialogIntent::Submitted),
                    new_session(NewSessionDialogIntent::Cancelled),
                ],
            ),
            (
                AgentsOverlay::FoundReport,
                vec![
                    AgentsIntent::FoundReport(FoundReportIntent::Closed),
                    AgentsIntent::FoundReport(FoundReportIntent::Need(
                        NeedAction::Run {
                            title: String::from("Work"),
                            command: AgentCommand::new("codex")
                                .with_arg("login"),
                        },
                    )),
                ],
            ),
        ]
    }

    /// Every overlay of the mode is a dialog that waits for its answer,
    /// but the menu.
    #[test]
    fn each_overlay_is_a_dialog_but_the_menu() {
        for overlay in OVERLAYS {
            let expected = if overlay == AgentsOverlay::Menu {
                OverlayKind::Menu
            } else {
                OverlayKind::Dialog
            };

            assert_eq!(overlay.kind(), expected, "{overlay:?}");
        }
    }

    #[test]
    fn a_dialog_takes_its_own_answers() {
        for (dialog, answers) in dialogs_with_answers() {
            for answer in &answers {
                assert!(dialog.answers(answer), "{dialog:?}: {answer:?}");
            }
        }
    }

    /// The answers of one dialog do not pass another one, and the menu
    /// takes none.
    #[test]
    fn a_dialog_ignores_the_answers_of_another_dialog() {
        let all = dialogs_with_answers();

        for overlay in OVERLAYS {
            let others = all.iter().filter(|(other, _)| *other != overlay);
            for (_, answers) in others {
                for answer in answers {
                    assert!(
                        !overlay.answers(answer),
                        "{overlay:?}: {answer:?}"
                    );
                }
            }
        }
    }

    /// A press away from the dialog, the opening of another one or a read
    /// that answered is no answer of the user: the dialog stays open.
    #[test]
    fn a_dialog_ignores_what_is_not_its_answer() {
        let others = [
            AgentsIntent::Refresh,
            AgentsIntent::CloseMenu,
            AgentsIntent::OpenFilterMenu,
            AgentsIntent::OpenAddProfile,
            AgentsIntent::OpenNewSessionDialog(None),
        ];

        for (dialog, _) in dialogs_with_answers() {
            for intent in &others {
                assert!(!dialog.answers(intent), "{dialog:?}: {intent:?}");
            }
        }
    }

    /// Esc sends one of the answers of a dialog, its Cancel or Close, and
    /// closes the menu.
    #[test]
    fn esc_cancels_each_dialog_and_closes_the_menu() {
        for (dialog, _) in dialogs_with_answers() {
            let escape = dialog.escape_intent();

            assert!(dialog.answers(&escape), "{dialog:?}: {escape:?}");
        }
        assert_eq!(
            AgentsOverlay::Menu.escape_intent(),
            AgentsIntent::CloseMenu
        );
        assert_eq!(
            AgentsOverlay::ProfileDialog.escape_intent(),
            AgentsIntent::ProfileDialog(ProfileDialogIntent::Cancelled)
        );
        assert_eq!(
            AgentsOverlay::KeyringDialog.escape_intent(),
            AgentsIntent::KeyringDialog(KeyringDialogIntent::NotNow)
        );
    }
}
