//! Test values of Plugins mode: the template plugin installed from the
//! registry, official or not, or from a folder, its two parts, and
//! snapshots of it as it runs.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use otty_app_domain::plugin_load::{LoadFailure, PluginLoadFailure};
use otty_plugin_manifest::{Manifest, ManifestError, PartRef};
use otty_plugin_types::fixtures::{example_manifest, installed};
use otty_plugin_types::{
    InstalledFilesError, LastFailure, OFFICIAL_ORGANIZATION, ProcessStop,
    Source,
};

use crate::types::{ListedPlugin, PluginsSnapshot, RunningPart, RunningPlugin};

/// The time the tests draw their pages at.
pub(crate) fn now() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000)
}

/// The agent part of the template plugin.
pub(crate) fn agent() -> PartRef {
    PartRef::agent("example-agent")
}

/// The provider part of the template plugin.
pub(crate) fn provider() -> PartRef {
    PartRef::provider("example-cloud")
}

/// The snapshot of the template plugin as it runs with both its parts:
/// `log` in its log, its agent part paused when `is_agent_paused`, and
/// the plugin process stopped for `process_stop`.
pub(crate) fn running_example(
    log: &str,
    is_agent_paused: bool,
    process_stop: Option<ProcessStop>,
) -> PluginsSnapshot {
    let agent = RunningPart {
        part: agent(),
        is_paused: is_agent_paused,
        last_failure: None,
    };
    let provider = RunningPart {
        part: provider(),
        is_paused: false,
        last_failure: None,
    };

    PluginsSnapshot {
        running: vec![RunningPlugin {
            plugin: String::from("example"),
            log: log.to_string(),
            parts: vec![agent, provider],
        }],
        process_stop,
    }
}

/// The snapshot of [`running_example`] with an empty log and nothing
/// paused, whose agent part last failed with `last`.
pub(crate) fn running_example_failed(last: LastFailure) -> PluginsSnapshot {
    let mut snapshot = running_example("", false, None);
    snapshot.running[0].parts[0].last_failure = Some(last);

    snapshot
}

/// The template plugin at `version` as installed from `source`.
pub(crate) fn example_from(source: Source, version: &str) -> ListedPlugin {
    let text = example_manifest(version);

    ListedPlugin::new(
        installed(&text, source),
        Ok(Manifest::parse(&text).expect("valid")),
        PathBuf::from(format!("/plugins/example/{version}")),
        HashMap::new(),
        None,
    )
}

/// The template plugin installed from the registry, of a repository of
/// the official organization.
pub(crate) fn official_example() -> ListedPlugin {
    example_from(
        Source::Registry {
            repository: format!(
                "https://github.com/{OFFICIAL_ORGANIZATION}/otty-plugin-example"
            ),
        },
        "0.1.0",
    )
}

/// The template plugin installed from a local folder.
pub(crate) fn local_example() -> ListedPlugin {
    example_from(
        Source::Local {
            folder: PathBuf::from("/work/otty-plugin-example"),
        },
        "0.1.0",
    )
}

/// The template plugin installed from the registry, of a community
/// repository.
pub(crate) fn released_example() -> ListedPlugin {
    example_from(
        Source::Registry {
            repository: String::from(
                "https://github.com/someone/otty-plugin-example",
            ),
        },
        "0.1.0",
    )
}

/// The template plugin installed from a local folder, whose installed
/// manifest still holds `[api]`: it can not be read (issue 17 of spec
/// 2026-11-23-accounts-apart-from-profiles).
pub(crate) fn broken_local_example() -> ListedPlugin {
    local_example().with_manifest(Err(InstalledFilesError::Manifest(
        ManifestError::Shape(String::from("unknown field `api`")),
    )))
}

/// What the binary says when it could not load the plugin `plugin`: the
/// host's `reason`.
pub(crate) fn load_failure(plugin: &str, reason: &str) -> PluginLoadFailure {
    PluginLoadFailure {
        plugin: plugin.to_string(),
        reason: LoadFailure::Refused(reason.to_string()),
    }
}

/// What the binary says when the files of the plugin `plugin` are not the
/// ones OTTY installed (issue 23 of spec 2026-11-25-agents-review).
pub(crate) fn files_changed(plugin: &str) -> PluginLoadFailure {
    PluginLoadFailure {
        plugin: plugin.to_string(),
        reason: LoadFailure::FilesChanged,
    }
}

/// Another plugin, `example-fork`, with the same parts as the template.
pub(crate) fn fork() -> ListedPlugin {
    let text = example_manifest("0.1.0")
        .replace("id = \"example\"", "id = \"example-fork\"")
        .replace("name = \"Example\"", "name = \"Example Fork\"");
    let source = Source::Registry {
        repository: String::from(
            "https://github.com/other/otty-plugin-example-fork",
        ),
    };

    ListedPlugin::new(
        installed(&text, source),
        Ok(Manifest::parse(&text).expect("valid")),
        PathBuf::from("/plugins/example-fork/0.1.0"),
        HashMap::new(),
        None,
    )
}

/// The template plugin under the id `id`, installed from the registry of
/// `repository`, such as one of the plugins of the catalog.
pub(crate) fn with_id(id: &str, repository: &str) -> ListedPlugin {
    let text = example_manifest("0.1.0")
        .replace("id = \"example\"", &format!("id = \"{id}\""));
    let source = Source::Registry {
        repository: repository.to_string(),
    };

    ListedPlugin::new(
        installed(&text, source),
        Ok(Manifest::parse(&text).expect("valid")),
        PathBuf::from(format!("/plugins/{id}/0.1.0")),
        HashMap::new(),
        None,
    )
}
