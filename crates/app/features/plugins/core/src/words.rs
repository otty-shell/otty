//! The words of Plugins mode in the user's language: each reason an
//! install or an update did not happen, the kind of a part and how far a
//! plugin is trusted. Text that came from outside, such as the system's
//! reason a file could not be written, is put in as it came.

use otty_app_i18n::{self as i18n, Key};
use otty_plugin_manifest::{PartKind, PartRef};
use otty_plugin_types::{DiskWork, InstallError, Trust};

/// `error` in the user's language.
pub(crate) fn error_text(error: &InstallError) -> String {
    match error {
        InstallError::NoCatalog => {
            i18n::t(Key::PluginsErrorNoCatalog).to_string()
        },
        InstallError::NotInCatalog(id) => {
            i18n::filled(Key::TplPluginsErrorNotInCatalog, &[("id", id)])
        },
        InstallError::NoVersion => {
            i18n::t(Key::PluginsErrorNoVersion).to_string()
        },
        InstallError::NeedsNewerOtty { contract, version } => i18n::filled(
            Key::TplPluginsErrorNeedsNewerOtty,
            &[("contract", contract), ("version", &version.to_string())],
        ),
        InstallError::UnsupportedContractVersion {
            contract,
            version,
            supported,
        } => i18n::filled(
            Key::TplPluginsErrorUnsupportedContract,
            &[
                ("contract", contract),
                ("version", version),
                ("supported", &supported.to_string()),
            ],
        ),
        InstallError::Manifest(error) => i18n::filled(
            Key::TplPluginsErrorManifest,
            &[("error", &error.to_string())],
        ),
        InstallError::OtherVersion { expected, found } => i18n::filled(
            Key::TplPluginsErrorOtherVersion,
            &[("expected", expected), ("found", found)],
        ),
        InstallError::MissingFile(name) => {
            i18n::filled(Key::TplPluginsErrorMissingFile, &[("name", name)])
        },
        InstallError::Download { name, reason } => i18n::filled(
            Key::TplPluginsErrorDownload,
            &[("name", name), ("error", reason)],
        ),
        InstallError::HashMismatch { name } => {
            i18n::filled(Key::TplPluginsErrorHashMismatch, &[("name", name)])
        },
        InstallError::TooLarge { name, limit } => i18n::filled(
            Key::TplPluginsErrorTooLarge,
            &[("name", name), ("limit", &limit.to_string())],
        ),
        InstallError::BadIcon { name, problem } => i18n::filled(
            Key::TplPluginsErrorBadIcon,
            &[("name", name), ("error", &problem.to_string())],
        ),
        InstallError::IdTaken { id, origin } => i18n::filled(
            Key::TplPluginsErrorIdTaken,
            &[("id", id), ("origin", origin)],
        ),
        InstallError::AlreadyInstalled(id) => {
            i18n::filled(Key::TplPluginsErrorAlreadyInstalled, &[("id", id)])
        },
        InstallError::OtherPlugin { expected, found } => i18n::filled(
            Key::TplPluginsErrorOtherPlugin,
            &[("expected", expected), ("found", found)],
        ),
        InstallError::Compile(reason) => i18n::filled(
            Key::TplPluginsErrorCompile,
            &[("error", &reason.to_string())],
        ),
        InstallError::NotInstalled(id) => {
            i18n::filled(Key::TplPluginsErrorNotInstalled, &[("id", id)])
        },
        InstallError::NoSuchPart { plugin, part } => i18n::filled(
            Key::TplPluginsErrorNoSuchPart,
            &[("id", plugin), ("part", part.id())],
        ),
        InstallError::NotLocal(id) => {
            i18n::filled(Key::TplPluginsErrorNotLocal, &[("id", id)])
        },
        InstallError::Disk { doing, reason } => disk_error_text(doing, reason),
        InstallError::NotRegularFile(path) => {
            i18n::filled(Key::TplPluginsErrorNotRegularFile, &[("path", path)])
        },
        InstallError::Stopped => i18n::t(Key::PluginsErrorStopped).to_string(),
    }
}

/// The kind of `part` as its tag shows it: "Agent" or "Provider".
pub(crate) fn kind_text(part: &PartRef) -> &'static str {
    match part.kind() {
        PartKind::Agent => i18n::t(Key::PluginsPartAgent),
        PartKind::Provider => i18n::t(Key::PluginsPartProvider),
    }
}

/// How far a plugin is trusted, as its row marks it: "Official",
/// "Community" or "Local".
pub(crate) fn trust_text(trust: Trust) -> &'static str {
    match trust {
        Trust::Official => i18n::t(Key::PluginsOfficial),
        Trust::Community => i18n::t(Key::PluginsCommunity),
        Trust::Local => i18n::t(Key::PluginsLocal),
    }
}

/// The line of the install dialog about `trust`.
pub(crate) fn trust_note(trust: Trust) -> &'static str {
    match trust {
        Trust::Official => i18n::t(Key::PluginsOfficialNote),
        Trust::Community => i18n::t(Key::PluginsCommunityNote),
        Trust::Local => i18n::t(Key::PluginsLocalNote),
    }
}

/// Why OTTY could not do `doing` on the disk, with the system's `reason`.
fn disk_error_text(doing: &DiskWork, reason: &str) -> String {
    let key = match doing {
        DiskWork::ReadInstalledPlugins => {
            Key::TplPluginsDiskReadInstalledPlugins
        },
        DiskWork::SaveInstalledPlugins => {
            Key::TplPluginsDiskSaveInstalledPlugins
        },
        DiskWork::ReadUpdateCheckTime => Key::TplPluginsDiskReadUpdateCheckTime,
        DiskWork::SaveUpdateCheckTime => Key::TplPluginsDiskSaveUpdateCheckTime,
        DiskWork::ReadCatalog => Key::TplPluginsDiskReadCatalog,
        DiskWork::SaveCatalog => Key::TplPluginsDiskSaveCatalog,
        DiskWork::OpenFolder => Key::TplPluginsDiskOpenFolder,
        DiskWork::CreatePluginFolder => Key::TplPluginsDiskCreatePluginFolder,
        DiskWork::WritePluginFiles => Key::TplPluginsDiskWritePluginFiles,
        DiskWork::ReplacePluginFolder => Key::TplPluginsDiskReplacePluginFolder,
        DiskWork::MovePluginFolder => Key::TplPluginsDiskMovePluginFolder,
        DiskWork::ReadFile(path) => {
            return i18n::filled(
                Key::TplPluginsDiskReadFile,
                &[("path", path), ("error", reason)],
            );
        },
    };

    i18n::filled(key, &[("error", reason)])
}

#[cfg(test)]
mod tests {
    use otty_app_i18n::Locale;
    use otty_app_testing::alone::is_alone;
    use otty_plugin_manifest::ContractVersion;

    use super::*;

    /// Issue 02 of spec 2026-11-27-agents-review-followups: "Needs a newer
    /// OTTY" names the contract and its version from the error's data, not
    /// from its English text.
    #[test]
    fn needs_a_newer_otty_names_the_contract_and_its_version() {
        let text = error_text(&InstallError::NeedsNewerOtty {
            contract: String::from("agents.agent"),
            version: ContractVersion::stable(2),
        });

        assert_eq!(
            text,
            i18n::filled(
                Key::TplPluginsErrorNeedsNewerOtty,
                &[("contract", "agents.agent"), ("version", "v2")]
            )
        );
    }

    /// The review of PR #147: a plugin built for an earlier contract
    /// version names the version it needs and the one this OTTY supports,
    /// and asks for no newer OTTY.
    #[test]
    fn an_unsupported_contract_names_the_version_and_the_supported_one() {
        let text = error_text(&InstallError::UnsupportedContractVersion {
            contract: String::from("agents.agent"),
            version: String::from("v1beta1"),
            supported: ContractVersion::stable(1),
        });

        assert_eq!(
            text,
            i18n::filled(
                Key::TplPluginsErrorUnsupportedContract,
                &[
                    ("contract", "agents.agent"),
                    ("version", "v1beta1"),
                    ("supported", "v1"),
                ]
            )
        );
    }

    /// Issue 02: work on the plugins that stopped before it answered says
    /// so in the user's language.
    #[test]
    fn stopped_work_is_said_in_the_users_language() {
        assert_eq!(
            error_text(&InstallError::Stopped),
            i18n::t(Key::PluginsErrorStopped)
        );
    }

    /// Issue 10 of spec 2026-11-27-agents-review-followups: a disk error
    /// is written from what OTTY was doing and the system's reason, in
    /// English as the log writes it.
    #[test]
    fn a_disk_error_names_what_otty_was_doing_and_why() {
        let reason = String::from("disk full");
        let works = [
            DiskWork::ReadInstalledPlugins,
            DiskWork::SaveInstalledPlugins,
            DiskWork::ReadUpdateCheckTime,
            DiskWork::SaveUpdateCheckTime,
            DiskWork::ReadCatalog,
            DiskWork::SaveCatalog,
            DiskWork::OpenFolder,
            DiskWork::CreatePluginFolder,
            DiskWork::WritePluginFiles,
            DiskWork::ReplacePluginFolder,
            DiskWork::MovePluginFolder,
            DiskWork::ReadFile(String::from("/plugins/example/icon.svg")),
        ];

        for doing in works {
            let error = InstallError::Disk {
                doing,
                reason: reason.clone(),
            };

            assert_eq!(error_text(&error), error.to_string());
        }
        let not_a_file =
            InstallError::NotRegularFile(String::from("/plugins/x/icon.svg"));
        assert_eq!(error_text(&not_a_file), not_a_file.to_string());
    }

    /// No disk error reaches the user in English: it is written in the
    /// language of the app. It switches the language of the whole process,
    /// so it runs alone in a copy of the test program.
    #[test]
    fn a_disk_error_is_written_in_the_language_of_the_app() {
        if !is_alone("a_disk_error_is_written_in_the_language_of_the_app") {
            return;
        }

        i18n::set_locale(Locale::Ru);

        assert_eq!(
            error_text(&InstallError::Disk {
                doing: DiskWork::SaveInstalledPlugins,
                reason: String::from("disk full"),
            }),
            "OTTY не смог сохранить установленные плагины: disk full"
        );
        assert_eq!(
            error_text(&InstallError::NotRegularFile(String::from("/x.svg"))),
            "OTTY не смог прочитать /x.svg: это не обычный файл"
        );
    }

    /// Issue 35: the card of a part tags its kind.
    #[test]
    fn each_kind_of_part_has_its_tag() {
        assert_eq!(
            kind_text(&PartRef::agent("coder")),
            i18n::t(Key::PluginsPartAgent)
        );
        assert_eq!(
            kind_text(&PartRef::provider("coder")),
            i18n::t(Key::PluginsPartProvider)
        );
    }

    #[test]
    fn each_trust_has_its_mark() {
        assert_eq!(trust_text(Trust::Official), i18n::t(Key::PluginsOfficial));
        assert_eq!(
            trust_text(Trust::Community),
            i18n::t(Key::PluginsCommunity)
        );
        assert_eq!(trust_text(Trust::Local), i18n::t(Key::PluginsLocal));
    }
}
