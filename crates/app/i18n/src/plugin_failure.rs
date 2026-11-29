//! Why a call into a plugin part gave no answer, in the user's language.
//! Agents mode writes it in the failure of a source, Plugins mode in the
//! last failed call of a part.

use otty_plugin_types::PluginFailureKind;

use crate::{Key, t};

/// The kind of a failed call into a plugin part, such as "the plugin did
/// not finish in time". The reason a part could not read is not in it:
/// the caller adds it where it shows.
///
/// ```
/// use otty_app_i18n::{Key, plugin_failure_text, t};
/// use otty_plugin_types::PluginFailureKind;
///
/// assert_eq!(
///     plugin_failure_text(PluginFailureKind::TooSlow),
///     t(Key::AgentsPluginFailureTooSlow)
/// );
/// ```
pub fn plugin_failure_text(kind: PluginFailureKind) -> &'static str {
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

    t(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// In English each kind reads as the log writes it.
    #[test]
    fn in_english_each_kind_reads_as_the_log_writes_it() {
        let kinds = [
            PluginFailureKind::Stopped,
            PluginFailureKind::TooSlow,
            PluginFailureKind::Paused,
            PluginFailureKind::CrashedProcess,
            PluginFailureKind::Unreachable,
            PluginFailureKind::CouldNotRead("host error: not found"),
        ];

        for kind in kinds {
            assert_eq!(plugin_failure_text(kind), kind.text(), "{kind:?}");
        }
    }
}
