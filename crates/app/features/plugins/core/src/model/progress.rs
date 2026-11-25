//! How far a work the user asked for is, as a dialog or the page of a
//! plugin shows it in its row of buttons: one line naming the step, and
//! the bytes of a download whose size is known, for the bar (issue 27 of
//! spec 2026-11-23-accounts-apart-from-profiles).

use otty_app_i18n::{self as i18n, Key};
use otty_plugin_releases::InstallStep;

use crate::state::PluginsState;

/// Bytes in a kilobyte, as file sizes count them.
const KILOBYTE: u64 = 1_000;
/// Bytes in a megabyte, as file sizes count them.
const MEGABYTE: f64 = 1_000_000.0;

/// The step of a work that runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProgressViewModel {
    /// "Downloading example.wasm, 1.2 MB of 4.7 MB".
    pub(crate) line: String,
    /// The bytes that came and the size of a download whose size is
    /// known: the bar fills; else a spinner turns.
    pub(crate) bytes: Option<(u64, u64)>,
}

impl ProgressViewModel {
    /// The progress of `step`, or, before the first step comes, the line
    /// `waiting` that says what the work is.
    pub(crate) fn of_step(step: Option<&InstallStep>, waiting: Key) -> Self {
        let Some(step) = step else {
            return Self::line(i18n::t(waiting));
        };

        match step {
            InstallStep::ListingReleases => {
                Self::line(i18n::t(Key::PluginsStepListing))
            },
            InstallStep::Downloading {
                name,
                received,
                total,
            } => downloading(name, *received, *total),
            InstallStep::ReadingFolder => {
                Self::line(i18n::t(Key::PluginsStepReadingFolder))
            },
            InstallStep::Checking => {
                Self::line(i18n::t(Key::PluginsStepChecking))
            },
            InstallStep::Compiling => {
                Self::line(i18n::t(Key::PluginsStepCompiling))
            },
            InstallStep::PuttingInPlace => {
                Self::line(i18n::t(Key::PluginsStepInstalling))
            },
        }
    }

    /// A step with no size: a line only.
    fn line(line: &str) -> Self {
        Self {
            line: line.to_string(),
            bytes: None,
        }
    }
}

/// The progress of the dialog work of `state` while it runs, with the
/// line `waiting` before its first step.
pub(crate) fn dialog_progress(
    state: &PluginsState,
    waiting: Key,
) -> Option<ProgressViewModel> {
    state
        .is_busy()
        .then(|| ProgressViewModel::of_step(state.step(), waiting))
}

/// The progress of the work on the page of the plugin `plugin` while it
/// runs: Reload, Reinstall or Check for updates.
pub(crate) fn page_progress(
    state: &PluginsState,
    plugin: &str,
) -> Option<ProgressViewModel> {
    (state.working_on() == Some(plugin)).then(|| {
        ProgressViewModel::of_step(state.step(), Key::PluginsStepChecking)
    })
}

/// "Downloading example.wasm…" as it starts, then how much came, of the
/// size when the server told it.
fn downloading(
    name: &str,
    received: u64,
    total: Option<u64>,
) -> ProgressViewModel {
    if received == 0 {
        return ProgressViewModel {
            line: i18n::filled(Key::TplPluginsStepDownload, &[("name", name)]),
            bytes: None,
        };
    }

    let done = size_text(received);
    match total {
        Some(total) => ProgressViewModel {
            line: i18n::filled(
                Key::TplPluginsStepDownloadOf,
                &[
                    ("name", name),
                    ("done", &done),
                    ("total", &size_text(total)),
                ],
            ),
            bytes: Some((received, total)),
        },
        None => ProgressViewModel {
            line: i18n::filled(
                Key::TplPluginsStepDownloadSoFar,
                &[("name", name), ("done", &done)],
            ),
            bytes: None,
        },
    }
}

/// `bytes` as a size: whole kilobytes under a megabyte, "2 kB", else
/// megabytes with one decimal, "1.2 MB".
fn size_text(bytes: u64) -> String {
    let kilobytes = (bytes + KILOBYTE / 2) / KILOBYTE;
    if kilobytes < KILOBYTE {
        return format!("{kilobytes} kB");
    }

    let megabytes = bytes as f64 / MEGABYTE;
    format!("{megabytes:.1} MB")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line_of(step: InstallStep) -> String {
        ProgressViewModel::of_step(Some(&step), Key::PluginsStepInstalling).line
    }

    fn downloading(received: u64, total: Option<u64>) -> InstallStep {
        InstallStep::Downloading {
            name: String::from("example.wasm"),
            received,
            total,
        }
    }

    /// Issue 27 of spec 2026-11-23-accounts-apart-from-profiles: each step
    /// is one line in plain words.
    #[test]
    fn each_step_is_one_line() {
        let lines = [
            (
                InstallStep::ListingReleases,
                i18n::t(Key::PluginsStepListing),
            ),
            (
                InstallStep::ReadingFolder,
                i18n::t(Key::PluginsStepReadingFolder),
            ),
            (InstallStep::Checking, i18n::t(Key::PluginsStepChecking)),
            (InstallStep::Compiling, i18n::t(Key::PluginsStepCompiling)),
            (
                InstallStep::PuttingInPlace,
                i18n::t(Key::PluginsStepInstalling),
            ),
        ];

        for (step, line) in lines {
            assert_eq!(line_of(step), line);
        }
    }

    /// Issue 27: a download names its file and how much came, of the total
    /// when the server told it; only then the bar fills.
    #[test]
    fn a_download_says_how_much_came() {
        let starting = ProgressViewModel::of_step(
            Some(&downloading(0, None)),
            Key::PluginsStepInstalling,
        );
        let known = ProgressViewModel::of_step(
            Some(&downloading(1_234_567, Some(4_700_000))),
            Key::PluginsStepInstalling,
        );
        let unknown = ProgressViewModel::of_step(
            Some(&downloading(2_300, None)),
            Key::PluginsStepInstalling,
        );

        assert_eq!(
            starting.line,
            i18n::filled(
                Key::TplPluginsStepDownload,
                &[("name", "example.wasm")]
            )
        );
        assert_eq!(starting.bytes, None);
        assert_eq!(
            known.line,
            i18n::filled(
                Key::TplPluginsStepDownloadOf,
                &[
                    ("name", "example.wasm"),
                    ("done", "1.2 MB"),
                    ("total", "4.7 MB")
                ]
            )
        );
        assert_eq!(known.bytes, Some((1_234_567, 4_700_000)));
        assert_eq!(
            unknown.line,
            i18n::filled(
                Key::TplPluginsStepDownloadSoFar,
                &[("name", "example.wasm"), ("done", "2 kB")]
            )
        );
        assert_eq!(unknown.bytes, None);
    }

    /// Before the first step comes, the line says what the work is.
    #[test]
    fn no_step_yet_says_what_runs() {
        let waiting = ProgressViewModel::of_step(None, Key::PluginsLooking);

        assert_eq!(waiting.line, i18n::t(Key::PluginsLooking));
        assert_eq!(waiting.bytes, None);
    }
}
