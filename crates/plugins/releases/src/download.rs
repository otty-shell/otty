//! One version of the catalog, downloaded (issue 10 of spec
//! 2026-11-27-plugins-on-trust): each file the manifest needs, from
//! `{download}/{id}-v{version}/{name}`, within its size limit, and refused
//! unless its SHA-256 is the one the catalog lists. The manifest must be
//! the plugin and the version the catalog names, and the contracts its
//! `.wasm` exports are checked against its parts as a second check.

use std::collections::BTreeMap;

use otty_plugin_manifest::Manifest;
use otty_plugin_registry::{
    Registry, RegistryPlugin, RegistryVersion, release_tag,
};
use otty_plugin_types::{
    InstallError, InstallPlan, InstallStep, MAX_MANIFEST_BYTES, Source,
};

use crate::http::{HttpClient, HttpError};
use crate::package::{
    MANIFEST_FILE, check_contracts, limit_of, needed_files, sha256_hex,
};

/// The version `version` of the plugin `id`, `plugin` of `registry`,
/// downloaded and checked, as the install dialog shows it. `report` hears
/// each download, then the check.
pub(crate) fn of_catalog(
    http: &dyn HttpClient,
    report: &dyn Fn(InstallStep),
    registry: &Registry,
    id: &str,
    plugin: &RegistryPlugin,
    version: &RegistryVersion,
) -> Result<InstallPlan, InstallError> {
    let download_checked = |name: &str, limit: u64| {
        let Some(hash) = version.files().get(name) else {
            return Err(InstallError::MissingFile(name.to_string()));
        };
        let url = registry.file_url(id, version.version(), name);

        let bytes = download(http, report, name, &url, limit)?;

        if !hash.eq_ignore_ascii_case(&sha256_hex(&bytes)) {
            return Err(InstallError::HashMismatch {
                name: name.to_string(),
            });
        }
        Ok(bytes)
    };

    let manifest_bytes = download_checked(MANIFEST_FILE, MAX_MANIFEST_BYTES)?;
    let manifest = Manifest::parse_bytes(&manifest_bytes)?;
    check_is_listed(&manifest, id, version)?;

    let mut files =
        BTreeMap::from([(MANIFEST_FILE.to_string(), manifest_bytes)]);
    for name in needed_files(&manifest) {
        if name == MANIFEST_FILE {
            continue;
        }
        let bytes = download_checked(&name, limit_of(&manifest, &name))?;
        files.insert(name, bytes);
    }

    let wasm_name = manifest.plugin().wasm();
    let Some(wasm) = files.get(wasm_name) else {
        return Err(InstallError::MissingFile(wasm_name.to_string()));
    };
    report(InstallStep::Checking);
    check_contracts(&manifest, wasm)?;

    let tag = release_tag(id, version.version());
    let source = Source::Registry {
        repository: plugin.repository().to_string(),
    };
    Ok(InstallPlan::new(manifest, &tag, source, files))
}

/// Refuses a manifest of another plugin or another version than the one
/// of the catalog.
fn check_is_listed(
    manifest: &Manifest,
    id: &str,
    version: &RegistryVersion,
) -> Result<(), InstallError> {
    let plugin = manifest.plugin();

    if plugin.id() != id {
        return Err(InstallError::OtherPlugin {
            expected: id.to_string(),
            found: plugin.id().to_string(),
        });
    }
    if plugin.version().semver() != version.version() {
        return Err(InstallError::OtherVersion {
            expected: version.version().to_string(),
            found: plugin.version().to_string(),
        });
    }

    Ok(())
}

/// The file `name` at `url`, at most `limit` bytes. `report` hears the
/// download start, then how much of it came.
fn download(
    http: &dyn HttpClient,
    report: &dyn Fn(InstallStep),
    name: &str,
    url: &str,
    limit: u64,
) -> Result<Vec<u8>, InstallError> {
    let downloading = |received, total| {
        report(InstallStep::Downloading {
            name: name.to_string(),
            received,
            total,
        });
    };

    downloading(0, None);
    let body = http
        .get(url)
        .and_then(|body| body.read(limit, &downloading));
    body.map_err(|error| match error {
        HttpError::TooLarge(_) => InstallError::TooLarge {
            name: name.to_string(),
            limit,
        },
        _ => InstallError::Download {
            name: name.to_string(),
            reason: error.to_string(),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{
        FakeRegistry, FakeVersion, agent_only_wasm, download_steps,
        example_files, no_provider_contract_error,
    };

    const REPO: &str = "someone/otty-plugin-example";

    /// The version `number` of the plugin `example` of `registry`,
    /// downloaded, with the steps it reported.
    fn find(
        registry: &FakeRegistry,
        number: &str,
    ) -> (Result<InstallPlan, InstallError>, Vec<InstallStep>) {
        let steps = std::sync::Mutex::new(Vec::new());
        let report = |step| steps.lock().expect("not poisoned").push(step);
        let catalog = registry.catalog();
        let plugin = &catalog.plugins()["example"];
        let version = plugin
            .versions()
            .iter()
            .find(|version| version.version().to_string() == number)
            .expect("the version");

        let found = of_catalog(
            &registry.client(),
            &report,
            &catalog,
            "example",
            plugin,
            version,
        );

        (found, steps.into_inner().expect("not poisoned"))
    }

    #[test]
    fn a_version_downloads_each_file_and_is_from_the_registry() {
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);

        let (found, steps) = find(&registry, "0.1.0");

        let plan = found.expect("a plan");
        assert_eq!(plan.tag(), "example-v0.1.0");
        assert_eq!(
            *plan.source(),
            Source::Registry {
                repository: format!("https://github.com/{REPO}"),
            }
        );
        assert_eq!(*plan.files(), example_files("0.1.0"));
        let files = example_files("0.1.0");
        let mut expected = download_steps(MANIFEST_FILE, &files[MANIFEST_FILE]);
        for name in ["example.wasm", "example-agent.svg", "example-cloud.svg"] {
            expected.extend(download_steps(name, &files[name]));
        }
        expected.push(InstallStep::Checking);
        assert_eq!(steps, expected);
    }

    /// A file whose SHA-256 is not the one of the catalog is refused: it
    /// is not what the registry built.
    #[test]
    fn a_hash_mismatch_refuses_the_install() {
        let registry = FakeRegistry::new();
        registry.publish(
            "example",
            REPO,
            vec![
                FakeVersion::example("0.1.0")
                    .serving("example.wasm", b"other bytes"),
            ],
        );

        let (found, _) = find(&registry, "0.1.0");

        assert_eq!(
            found,
            Err(InstallError::HashMismatch {
                name: "example.wasm".to_string(),
            })
        );
    }

    #[test]
    fn a_manifest_of_another_version_or_plugin_is_refused() {
        let registry = FakeRegistry::new();
        registry.publish(
            "example",
            REPO,
            vec![
                FakeVersion::example("0.2.0").with_manifest_edit(
                    "version = \"0.2.0\"",
                    "version = \"0.1.0\"",
                ),
                FakeVersion::example("0.3.0")
                    .with_manifest_edit("id = \"example\"", "id = \"other\""),
            ],
        );

        let (other_version, _) = find(&registry, "0.2.0");
        let (other_plugin, _) = find(&registry, "0.3.0");

        assert_eq!(
            other_version,
            Err(InstallError::OtherVersion {
                expected: "0.2.0".to_string(),
                found: "0.1.0".to_string(),
            })
        );
        assert_eq!(
            other_plugin,
            Err(InstallError::OtherPlugin {
                expected: "example".to_string(),
                found: "other".to_string(),
            })
        );
    }

    #[test]
    fn a_file_the_catalog_does_not_list_is_missing() {
        let registry = FakeRegistry::new();
        registry.publish(
            "example",
            REPO,
            vec![
                FakeVersion::example("0.1.0").without_file("example-cloud.svg"),
            ],
        );

        let (found, _) = find(&registry, "0.1.0");

        assert_eq!(
            found,
            Err(InstallError::MissingFile("example-cloud.svg".to_string()))
        );
    }

    /// The `.wasm` contract check stays as a second check after the hashes.
    #[test]
    fn a_wasm_that_does_not_serve_a_part_is_refused() {
        let registry = FakeRegistry::new();
        registry.publish(
            "example",
            REPO,
            vec![
                FakeVersion::example("0.1.0")
                    .with_file("example.wasm", &agent_only_wasm()),
            ],
        );

        let (found, _) = find(&registry, "0.1.0");

        assert_eq!(found, Err(no_provider_contract_error()));
    }
}
