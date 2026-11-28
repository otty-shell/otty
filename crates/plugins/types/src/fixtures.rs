//! Made-up plugin records for the tests of other crates, such as the
//! Plugins mode: an installed plugin, an install plan and the report of
//! an update check, each from the text of a manifest. Only with the
//! `fixtures` feature, which only test builds turn on.

use std::collections::BTreeMap;

use otty_plugin_manifest::{Contract, ContractVersion, Manifest, PartRef};

use crate::install_error::InstallError;
use crate::install_plan::{InstallPlan, PlanFiles};
use crate::installed_plugin::InstalledPlugin;
use crate::source::Source;
use crate::update_report::{SkippedRelease, UpdateOutcome, UpdateReport};

/// The manifest of the example test plugin of `otty-plugin-host`, a copy
/// of the plugin template, at `version`: an agent part `example-agent` and
/// a provider part `example-cloud`.
///
/// The version line of the `[plugin]` table, the first that starts with
/// `version =`, is replaced whatever version the example has now, so a
/// new version of the example changes no test.
pub fn example_manifest(version: &str) -> String {
    let text =
        include_str!("../../host/tests/fixtures/example/otty-plugin.toml");

    let mut is_replaced = false;
    let lines: Vec<String> = text
        .lines()
        .map(|line| {
            if is_replaced || !line.starts_with("version =") {
                return line.to_string();
            }

            is_replaced = true;
            format!("version = \"{version}\"")
        })
        .collect();

    lines.join("\n") + "\n"
}

/// The plugin of `manifest` as `plugins.json` records it, installed from
/// `source`, all its parts on.
///
/// ```
/// use std::path::PathBuf;
///
/// use otty_plugin_types::Source;
/// use otty_plugin_types::fixtures::{example_manifest, installed};
///
/// let folder = PathBuf::from("/work/example");
/// let plugin =
///     installed(&example_manifest("0.1.0"), Source::Local { folder });
///
/// assert_eq!(plugin.id(), "example");
/// assert!(plugin.parts().iter().all(|part| part.is_on()));
/// ```
pub fn installed(manifest: &str, source: Source) -> InstalledPlugin {
    let parsed = parse(manifest);
    let tag = parsed.plugin().version().to_string();

    InstalledPlugin::new(&parsed, source, &tag)
}

/// `plugin` with the part `part` turned on or off.
pub fn with_part_on(
    mut plugin: InstalledPlugin,
    part: &PartRef,
    on: bool,
) -> InstalledPlugin {
    plugin.set_part_on(part, on);

    plugin
}

/// The install plan of the plugin of `manifest` from `source`: its tag is
/// its version, and its one file the manifest.
pub fn install_plan(manifest: &str, source: Source) -> InstallPlan {
    let parsed = parse(manifest);
    let tag = parsed.plugin().version().to_string();
    // The manifest's file name in a release or a folder, as the installer
    // names it.
    let files = BTreeMap::from([(
        "otty-plugin.toml".to_string(),
        manifest.as_bytes().to_vec(),
    )]);

    InstallPlan::new(parsed, &tag, source, PlanFiles::Ready(files))
}

/// What a check of `plugin_id` did, with the tag of the newest release
/// skipped for needing a newer OTTY: one that exports the `agents.agent`
/// contract 0.2.
pub fn report(
    plugin_id: &str,
    outcome: Result<UpdateOutcome, InstallError>,
    too_new: Option<&str>,
) -> UpdateReport {
    let too_new = too_new.map(|tag| {
        SkippedRelease::new(tag, Contract::Agent, ContractVersion::new(0, 2))
    });

    UpdateReport::new(plugin_id, outcome, too_new)
}

fn parse(manifest: &str) -> Manifest {
    Manifest::parse(manifest).expect("a valid manifest")
}
