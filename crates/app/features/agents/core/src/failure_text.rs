//! The name of a source and why it failed, in the user's language, such as
//! "Session files: not available: no session files". The dashboard, the
//! statistics dialog and the notices of real failures all write them.
//!
//! `otty-agents` gives the reasons as data; this module writes them. Text
//! that came from outside, such as the system's reason a file could not be
//! read, is put in as it came. The errors of the files Agents mode keeps,
//! `agents.json` and the folders of new profiles and own logins, are
//! written here too.

use std::path::Path;

use otty_agents::{
    KeyRef, SourceError, SourceFailure, SourceId, Unavailable, Unexpected,
};
use otty_app_i18n::{self as i18n, Key};
use otty_plugin_types::PluginFailureKind;

use crate::file_errors::{OwnFolderError, SaveError, SavedFileError};

/// `error` in the user's language, such as "not available: no session
/// files" or "network error: connection refused".
pub(crate) fn source_error_text(error: &SourceError) -> String {
    match error {
        SourceError::NotAvailable(reason) => i18n::filled(
            Key::TplAgentsFailureNotAvailable,
            &[("reason", &unavailable_text(reason))],
        ),
        SourceError::NeedsUser(need) => need.title().to_string(),
        SourceError::Network(detail) => {
            i18n::filled(Key::TplAgentsFailureNetwork, &[("error", detail)])
        },
        SourceError::UnexpectedAnswer(reason) => i18n::filled(
            Key::TplAgentsFailureUnexpected,
            &[("reason", &unexpected_text(reason))],
        ),
        SourceError::Unreadable { path, detail } => i18n::filled(
            Key::TplAgentsFailureUnreadable,
            &[("path", &path.display().to_string()), ("error", detail)],
        ),
        SourceError::FormatChanged(change) => i18n::filled(
            Key::TplAgentsFailureFormatChanged,
            &[
                ("understood", &change.understood().to_string()),
                ("seen", &change.seen().to_string()),
            ],
        ),
        SourceError::PluginFailed(failure) => i18n::filled(
            Key::TplAgentsFailurePlugin,
            &[
                ("plugin", failure.part().name()),
                ("version", failure.part().version()),
                ("reason", plugin_failure_text(failure.kind())),
            ],
        ),
    }
}

/// Why a plugin part gave no answer, such as "the plugin did not finish
/// in time".
fn plugin_failure_text(kind: PluginFailureKind) -> &'static str {
    let key = match kind {
        PluginFailureKind::Stopped => Key::AgentsPluginFailureStopped,
        PluginFailureKind::TooSlow => Key::AgentsPluginFailureTooSlow,
        PluginFailureKind::Paused => Key::AgentsPluginFailurePaused,
        PluginFailureKind::CrashedProcess => {
            Key::AgentsPluginFailureCrashedProcess
        },
        PluginFailureKind::Unreachable => Key::AgentsPluginFailureUnreachable,
        PluginFailureKind::CouldNotRead(_) => {
            Key::AgentsPluginFailureCouldNotRead
        },
    };

    i18n::t(key)
}

/// Why a source can not be used here, such as "no session files".
pub(crate) fn unavailable_text(reason: &Unavailable) -> String {
    match reason {
        Unavailable::NoStatistics(agent) => i18n::filled(
            Key::TplAgentsNoStatistics,
            &[("agent", agent.as_str())],
        ),
        Unavailable::NoBill => i18n::t(Key::AgentsNoBill).to_string(),
        Unavailable::NoLogin => i18n::t(Key::AgentsNoLogin).to_string(),
        Unavailable::KeyMissing(KeyRef::File(path)) => i18n::filled(
            Key::TplAgentsKeyFileMissing,
            &[("path", &path.display().to_string())],
        ),
        Unavailable::KeyMissing(KeyRef::EnvVar(name)) => {
            i18n::filled(Key::TplAgentsVariableNotSet, &[("name", name)])
        },
        Unavailable::KeyEmpty(KeyRef::File(path)) => i18n::filled(
            Key::TplAgentsKeyFileEmpty,
            &[("path", &path.display().to_string())],
        ),
        Unavailable::KeyEmpty(KeyRef::EnvVar(name)) => {
            i18n::filled(Key::TplAgentsVariableEmpty, &[("name", name)])
        },
        Unavailable::KeyVariableNotValid => {
            i18n::t(Key::AgentsKeyVariableNotValid).to_string()
        },
        Unavailable::NoAccountSource => {
            i18n::t(Key::AgentsNoAccountSource).to_string()
        },
        Unavailable::KeyGone => i18n::t(Key::AgentsKeyGone).to_string(),
        Unavailable::NoKeptPriceFile => {
            i18n::t(Key::AgentsNoKeptPriceFile).to_string()
        },
        Unavailable::NoSessionFile(session) => i18n::filled(
            Key::TplAgentsNoSessionFile,
            &[("id", session.as_str())],
        ),
        Unavailable::NoSessionFiles => {
            i18n::t(Key::AgentsNoSessionFiles).to_string()
        },
        Unavailable::NotAFolder(path) => i18n::filled(
            Key::TplAgentsNotAFolder,
            &[("path", &path.display().to_string())],
        ),
        Unavailable::ProgramNotFound(program) => {
            i18n::filled(Key::TplAgentsProgramMissing, &[("program", program)])
        },
        Unavailable::ReadStopped => i18n::t(Key::AgentsReadStopped).to_string(),
        Unavailable::NoLogIn => i18n::t(Key::AgentsNoLogIn).to_string(),
    }
}

/// The name a person reads of the source `id`, such as "LiteLLM prices",
/// in the user's language. Both parts of a plugin are "Plugin": where a
/// part reads its usage from is its own business, and "Read by" names
/// the plugin.
pub(crate) fn source_name(id: SourceId) -> &'static str {
    let key = match id {
        SourceId::LiteLlmPrices => Key::AgentsSourceLitellmPrices,
        SourceId::KeptPrices => Key::AgentsSourceKeptPrices,
        SourceId::AgentPart | SourceId::ProviderPart => Key::AgentsSourcePlugin,
    };

    i18n::t(key)
}

/// Each source by its name and why it failed, one source per line, such as
/// "Plugin: not available: no session files" and "LiteLLM prices: network
/// error: timed out".
pub(crate) fn failure_reasons(failures: &[SourceFailure]) -> String {
    let reasons: Vec<String> = failures
        .iter()
        .map(|failure| {
            let reason = source_error_text(failure.error());
            named_failure(source_name(failure.source()), &reason)
        })
        .collect();

    reasons.join("\n")
}

/// Why `name`, a source or a profile, failed: "Work: not logged in".
pub(crate) fn named_failure(name: &str, reason: &str) -> String {
    i18n::filled(
        Key::TplAgentsNamedFailure,
        &[("name", name), ("reason", reason)],
    )
}

/// Why `agents.json` could not be read or written, such as "I/O error:
/// Permission denied".
pub(crate) fn saved_file_error_text(error: &SavedFileError) -> String {
    let (prefix, reason) = match error {
        SavedFileError::Io(reason) => (i18n::t(Key::ErrIoPrefix), reason),
        SavedFileError::Json(reason) => (i18n::t(Key::ErrJsonPrefix), reason),
    };

    format!("{prefix}{reason}")
}

/// Why the profiles could not be saved, such as "The folder
/// /home/user/.claude-work already has files".
pub(crate) fn save_error_text(error: &SaveError) -> String {
    match error {
        SaveError::NotAFolder(path) => {
            i18n::filled(Key::TplAgentsNotAFolder, &[("path", &shown(path))])
        },
        SaveError::FolderNotEmpty(path) => i18n::filled(
            Key::TplAgentsFolderHasFiles,
            &[("path", &shown(path))],
        ),
        SaveError::FolderNotCreated { path, reason } => i18n::filled(
            Key::TplAgentsFolderNotCreated,
            &[("path", &shown(path)), ("error", reason)],
        ),
        SaveError::File(error) => saved_file_error_text(error),
        SaveError::Stopped => i18n::t(Key::AgentsSaveStopped).to_string(),
    }
}

/// Why the folder of an own login could not be made or removed, with the
/// folder.
pub(crate) fn own_folder_error_text(error: &OwnFolderError) -> String {
    let (key, folder, reason) = match error {
        OwnFolderError::NotMade { folder, reason } => {
            (Key::TplAgentsOwnFolderNotMade, folder, reason.as_str())
        },
        OwnFolderError::NotRemoved { folder, reason } => {
            (Key::TplAgentsOwnFolderNotRemoved, folder, reason.as_str())
        },
        OwnFolderError::LeadsOut(folder) => (
            Key::TplAgentsOwnFolderNotRemoved,
            folder,
            i18n::t(Key::AgentsOwnFolderLeadsOut),
        ),
        OwnFolderError::UsedByProfile(folder) => (
            Key::TplAgentsOwnFolderNotRemoved,
            folder,
            i18n::t(Key::AgentsOwnFolderUsedByProfile),
        ),
        OwnFolderError::Stopped => {
            return i18n::t(Key::AgentsSaveStopped).to_string();
        },
    };

    i18n::filled(key, &[("path", &shown(folder)), ("error", reason)])
}

/// `path` as the user is shown it.
fn shown(path: &Path) -> String {
    path.display().to_string()
}

/// What an answer has that the code does not expect, such as "the answer
/// is not a JSON object".
fn unexpected_text(reason: &Unexpected) -> String {
    let key = match reason {
        Unexpected::ServerStatus(code) => {
            return i18n::filled(
                Key::TplAgentsServerAnswered,
                &[("code", &format!("{code}"))],
            );
        },
        Unexpected::NotJsonObject => Key::AgentsAnswerNotJsonObject,
        Unexpected::NoPrices => Key::AgentsPriceFileNoPrices,
        Unexpected::PriceTableTooLarge => Key::AgentsPriceTableTooLarge,
    };

    i18n::t(key).to_string()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use otty_agents::fixtures::format_change;
    use otty_agents::{AgentId, SessionId};
    use otty_app_i18n::Locale;
    use otty_app_testing::alone::is_alone;

    use super::*;

    fn not_available(reason: Unavailable) -> SourceError {
        SourceError::NotAvailable(reason)
    }

    fn unexpected(reason: Unexpected) -> SourceError {
        SourceError::UnexpectedAnswer(reason)
    }

    /// One failure of each kind, with each reason and each program error.
    fn every_failure() -> Vec<SourceError> {
        let path = PathBuf::from("/home/user/.coder/projects");
        let detail = String::from("Permission denied (os error 13)");
        let key_file = KeyRef::File(PathBuf::from("/home/user/org-key"));
        let key_variable = KeyRef::EnvVar(String::from("ORG_KEY"));

        vec![
            crate::testing::login_expired(),
            crate::testing::refused_key_need(),
            SourceError::Network(String::from("connection refused")),
            SourceError::Unreadable {
                path: path.clone(),
                detail: detail.clone(),
            },
            SourceError::FormatChanged(Box::new(format_change(
                Some("2.2.0"),
                40,
                3,
            ))),
            not_available(Unavailable::NoStatistics(AgentId::new("coder"))),
            not_available(Unavailable::NoBill),
            not_available(Unavailable::NoLogin),
            not_available(Unavailable::KeyMissing(key_file.clone())),
            not_available(Unavailable::KeyMissing(key_variable.clone())),
            not_available(Unavailable::KeyEmpty(key_file)),
            not_available(Unavailable::KeyEmpty(key_variable)),
            not_available(Unavailable::KeyVariableNotValid),
            not_available(Unavailable::NoKeptPriceFile),
            not_available(Unavailable::NoSessionFile(SessionId::new("a1"))),
            not_available(Unavailable::NoSessionFiles),
            not_available(Unavailable::NotAFolder(path.clone())),
            not_available(Unavailable::ProgramNotFound("coder")),
            not_available(Unavailable::ReadStopped),
            not_available(Unavailable::NoLogIn),
            unexpected(Unexpected::ServerStatus(502)),
            unexpected(Unexpected::NotJsonObject),
            unexpected(Unexpected::NoPrices),
            unexpected(Unexpected::PriceTableTooLarge),
            plugin_failed(PluginFailureKind::Stopped),
            plugin_failed(PluginFailureKind::TooSlow),
            plugin_failed(PluginFailureKind::Paused),
            plugin_failed(PluginFailureKind::CrashedProcess),
            plugin_failed(PluginFailureKind::Unreachable),
            plugin_failed(PluginFailureKind::CouldNotRead("failed")),
        ]
    }

    fn plugin_failed(kind: PluginFailureKind) -> SourceError {
        let part = otty_plugin_types::PluginPart::new(
            "example",
            "Example",
            "0.1.0",
            "https://github.com/otty-shell/otty-plugin-example",
            "example-agent",
        );

        let failure =
            otty_plugin_types::PluginFailure::new(part, "read-spend", kind);

        SourceError::PluginFailed(Box::new(failure))
    }

    /// Issue 16 of spec 2026-11-23-accounts-apart-from-profiles: the
    /// failures of several sources are a list, one source per line, with
    /// no middle dot between them.
    #[test]
    fn the_failures_of_several_sources_are_one_per_line() {
        let failures = [
            SourceFailure::new(
                SourceId::AgentPart,
                not_available(Unavailable::NoSessionFiles),
            ),
            SourceFailure::new(
                SourceId::LiteLlmPrices,
                SourceError::Network(String::from("timed out")),
            ),
        ];

        let reasons = failure_reasons(&failures);

        let lines: Vec<&str> = reasons.lines().collect();
        assert_eq!(
            lines,
            [
                named_failure(
                    source_name(SourceId::AgentPart),
                    &source_error_text(&not_available(
                        Unavailable::NoSessionFiles
                    ))
                ),
                named_failure(
                    source_name(SourceId::LiteLlmPrices),
                    &source_error_text(&SourceError::Network(String::from(
                        "timed out"
                    )))
                ),
            ]
        );
    }

    /// The app writes every failure in English as `otty-agents` writes it
    /// in its log.
    #[test]
    fn in_english_a_failure_reads_as_the_log_writes_it() {
        for error in every_failure() {
            assert_eq!(source_error_text(&error), error.to_string());
        }
    }

    /// Issue 07 of spec 2026-11-27-agents-review-followups: the errors of
    /// the files Agents mode keeps read as the io crate wrote them before,
    /// with the folder and the system's reason.
    #[test]
    fn the_errors_of_the_files_name_the_folder_and_the_reason() {
        let folder = PathBuf::from("/home/user/.claude-semrush");
        let not_created = SaveError::FolderNotCreated {
            path: folder.clone(),
            reason: String::from("Permission denied"),
        };
        let disk_full =
            SaveError::File(SavedFileError::Io(String::from("disk full")));
        let not_removed = OwnFolderError::NotRemoved {
            folder: folder.clone(),
            reason: String::from("busy"),
        };

        assert_eq!(
            save_error_text(&SaveError::FolderNotEmpty(folder.clone())),
            "the folder /home/user/.claude-semrush already has files in it"
        );
        assert_eq!(
            save_error_text(&not_created),
            "can not create the folder /home/user/.claude-semrush: \
             Permission denied"
        );
        assert_eq!(save_error_text(&disk_full), "I/O error: disk full");
        assert_eq!(save_error_text(&SaveError::Stopped), "the save stopped");
        assert_eq!(
            saved_file_error_text(&SavedFileError::Json(String::from("EOF"))),
            "JSON error: EOF"
        );
        assert_eq!(
            own_folder_error_text(&not_removed),
            "Could not remove the folder /home/user/.claude-semrush: busy"
        );
        assert_eq!(
            own_folder_error_text(&OwnFolderError::LeadsOut(folder)),
            "Could not remove the folder /home/user/.claude-semrush: it \
             leads out of the folder of OTTY's own logins of its plugin"
        );
    }

    /// It switches the language of the whole process, so it runs alone in
    /// a copy of the test program.
    #[test]
    fn a_failure_is_written_in_the_language_of_the_app() {
        if !is_alone("a_failure_is_written_in_the_language_of_the_app") {
            return;
        }

        i18n::set_locale(Locale::Ru);

        assert_eq!(
            source_error_text(&not_available(Unavailable::NoSessionFiles)),
            "недоступно: нет файлов сессий"
        );
        assert_eq!(
            source_error_text(&SourceError::Network(String::from(
                "connection refused"
            ))),
            "ошибка сети: connection refused"
        );
        // A need of a part is written in the language the host told the
        // part, not by OTTY: it is shown as the part gave it.
        let written_by_otty = every_failure()
            .into_iter()
            .filter(|error| !matches!(error, SourceError::NeedsUser(_)));
        for error in written_by_otty {
            assert_ne!(source_error_text(&error), error.to_string());
        }
        assert_eq!(
            source_error_text(&crate::testing::login_expired()),
            "The login expired"
        );
    }
}
