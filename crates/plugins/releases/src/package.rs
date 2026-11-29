//! One version of a plugin, found and with a checked manifest, as an
//! `InstallPlan` of `otty-plugin-types`, and its files: downloaded from a
//! release or read from a local folder, each within its size limit and
//! each icon checked. The contracts its `.wasm` exports are checked
//! against the manifest's parts when it is found.

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::Path;

use otty_plugin_host::ExportedApi;
use otty_plugin_manifest::Manifest;
use otty_plugin_types::{
    CompilerError, ContractError, FileHashes, InstallError, InstallPlan,
    InstallStep, LoadError, MAX_ICON_BYTES, PlanFiles, ReleaseFile, Source,
};

use crate::github::Release;
use crate::http::{HttpClient, HttpError};
use crate::icon::check_icon;

/// The manifest's file name in a release or a folder.
pub const MANIFEST_FILE: &str = "otty-plugin.toml";
/// The largest `.wasm` OTTY installs.
pub const MAX_WASM_BYTES: u64 = 20 * 1024 * 1024;
/// The largest manifest OTTY reads.
pub(crate) const MAX_MANIFEST_BYTES: u64 = 64 * 1024;

/// The release `release` of the repository `source`, whose manifest
/// `manifest` was downloaded as `manifest_bytes` and whose `.wasm`,
/// checked against it, as `wasm`.
pub(crate) fn of_release(
    manifest: Manifest,
    manifest_bytes: Vec<u8>,
    wasm: Vec<u8>,
    release: &Release,
    source: Source,
) -> InstallPlan {
    let files = PlanFiles::Release {
        manifest: manifest_bytes,
        wasm,
        assets: release.assets().to_vec(),
    };

    InstallPlan::new(manifest, release.tag(), source, files)
}

/// The plugin made of `files`, by file name: a made-up plugin of the
/// tests.
#[cfg(test)]
pub(crate) fn of_files(
    files: BTreeMap<String, Vec<u8>>,
    source: Source,
) -> Result<InstallPlan, InstallError> {
    let Some(text) = files.get(MANIFEST_FILE) else {
        return Err(InstallError::MissingFile(MANIFEST_FILE.to_string()));
    };
    let manifest = parse_manifest(text)?;
    let tag = manifest.plugin().version().to_string();

    Ok(InstallPlan::new(
        manifest,
        &tag,
        source,
        PlanFiles::Ready(files),
    ))
}

/// The plugin in the local folder `folder`: its manifest, its `.wasm`,
/// whose contracts fit the manifest's parts, and its icons. `report`
/// hears reading the folder, then the check.
pub(crate) fn of_folder(
    folder: &Path,
    report: &dyn Fn(InstallStep),
) -> Result<InstallPlan, InstallError> {
    report(InstallStep::ReadingFolder);
    let folder = fs::canonicalize(folder)
        .map_err(|error| InstallError::disk("open the folder", &error))?;

    let manifest_bytes =
        read_limited(&folder, MANIFEST_FILE, MAX_MANIFEST_BYTES)?;
    let manifest = parse_manifest(&manifest_bytes)?;
    let mut files =
        BTreeMap::from([(MANIFEST_FILE.to_string(), manifest_bytes)]);
    for name in needed_files(&manifest) {
        if name == MANIFEST_FILE {
            continue;
        }
        let bytes = read_limited(&folder, &name, limit_of(&manifest, &name))?;
        files.insert(name, bytes);
    }

    let wasm_name = manifest.plugin().wasm();
    let Some(wasm) = files.get(wasm_name) else {
        return Err(InstallError::MissingFile(wasm_name.to_string()));
    };
    report(InstallStep::Checking);
    check_contracts(&manifest, wasm)?;

    let tag = manifest.plugin().version().to_string();
    Ok(InstallPlan::new(
        manifest,
        &tag,
        Source::Local { folder },
        PlanFiles::Ready(files),
    ))
}

/// The files the plugin of `plan` needs, by name: the manifest, the
/// `.wasm` and the icons, downloaded when they come from a release. Each
/// is within its size limit and each icon passed its check. `report`
/// hears each download.
pub(crate) fn fetch(
    plan: &InstallPlan,
    http: &dyn HttpClient,
    report: &dyn Fn(InstallStep),
) -> Result<BTreeMap<String, Vec<u8>>, InstallError> {
    let manifest_of_plan = plan.manifest();
    let mut files = BTreeMap::new();

    for name in needed_files(manifest_of_plan) {
        let limit = limit_of(manifest_of_plan, &name);
        let bytes = match plan.files() {
            PlanFiles::Release {
                manifest,
                wasm,
                assets,
            } => {
                if name == MANIFEST_FILE {
                    manifest.clone()
                } else if name == manifest_of_plan.plugin().wasm() {
                    wasm.clone()
                } else {
                    let Some(asset) =
                        assets.iter().find(|asset| asset.name() == name)
                    else {
                        return Err(InstallError::MissingFile(name));
                    };
                    download(http, report, asset, limit)?
                }
            },
            PlanFiles::Ready(ready) => {
                let Some(bytes) = ready.get(&name) else {
                    return Err(InstallError::MissingFile(name));
                };
                bytes.clone()
            },
        };

        if bytes.len() as u64 > limit {
            return Err(InstallError::TooLarge { name, limit });
        }
        if is_icon(manifest_of_plan, &name) {
            check_icon(&bytes).map_err(|problem| InstallError::BadIcon {
                name: name.clone(),
                problem,
            })?;
        }
        files.insert(name, bytes);
    }

    Ok(files)
}

/// The SHA-256 of `bytes` in lowercase hex. It is the hash the host keeps
/// the compiled copy of a `.wasm` under, computed in one place, so the hash
/// recorded of a `.wasm` always finds that copy when the plugin goes (issue
/// 08 of spec 2026-11-27-agents-review-followups).
pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    otty_plugin_host::wasm_hash(bytes)
}

/// The SHA-256 of each of `files`, by name.
pub(crate) fn hashes_of(files: &BTreeMap<String, Vec<u8>>) -> FileHashes {
    files
        .iter()
        .map(|(name, bytes)| (name.clone(), sha256_hex(bytes)))
        .collect()
}

/// The manifest in `bytes`, checked.
pub(crate) fn parse_manifest(bytes: &[u8]) -> Result<Manifest, InstallError> {
    let text = std::str::from_utf8(bytes).map_err(|_| {
        InstallError::Manifest(otty_plugin_manifest::ManifestError::Shape(
            "it is not UTF-8 text".to_string(),
        ))
    })?;

    Ok(Manifest::parse(text)?)
}

/// Refuses `wasm` when the contracts it exports do not fit the parts of
/// `manifest`. A contract version this OTTY does not know is "Needs a
/// newer OTTY"; any other misfit is a `.wasm` that does not run.
pub(crate) fn check_contracts(
    manifest: &Manifest,
    wasm: &[u8],
) -> Result<(), InstallError> {
    let checked = ExportedApi::of_wasm(wasm)
        .and_then(|exported| exported.check(manifest));

    match checked {
        Ok(()) => Ok(()),
        Err(ContractError::NeedsNewerOtty { contract, version }) => {
            Err(InstallError::NeedsNewerOtty { contract, version })
        },
        Err(error) => Err(InstallError::Compile(CompilerError::Load(
            LoadError::Contracts(error),
        ))),
    }
}

/// The release file `asset`, at most `limit` bytes. `report` hears the
/// download start, then how much of it came.
pub(crate) fn download(
    http: &dyn HttpClient,
    report: &dyn Fn(InstallStep),
    asset: &ReleaseFile,
    limit: u64,
) -> Result<Vec<u8>, InstallError> {
    let downloading = |received, total| {
        report(InstallStep::Downloading {
            name: asset.name().to_string(),
            received,
            total,
        });
    };

    downloading(0, None);
    let body = http
        .get(asset.url())
        .and_then(|body| body.read(limit, &downloading));
    body.map_err(|error| match error {
        HttpError::TooLarge(_) => InstallError::TooLarge {
            name: asset.name().to_string(),
            limit,
        },
        HttpError::RateLimited => InstallError::RateLimited,
        _ => InstallError::Download {
            name: asset.name().to_string(),
            reason: error.to_string(),
        },
    })
}

/// The file `name` of `folder`, refused when larger than `limit`. A link
/// counts as the file it points at. Anything but a regular file, such as
/// a FIFO, whose open would wait for a writer while the installer lock is
/// held, is refused before it is opened.
pub(crate) fn read_limited(
    folder: &Path,
    name: &str,
    limit: u64,
) -> Result<Vec<u8>, InstallError> {
    let path = folder.join(name);
    let not_read = |error: &std::io::Error| match error.kind() {
        std::io::ErrorKind::NotFound => {
            InstallError::MissingFile(name.to_string())
        },
        _ => InstallError::disk(&format!("read {}", path.display()), error),
    };

    let metadata = fs::metadata(&path).map_err(|error| not_read(&error))?;
    if !metadata.is_file() {
        return Err(InstallError::Disk(format!(
            "OTTY could not read {}: it is not a regular file",
            path.display()
        )));
    }

    let file = fs::File::open(&path).map_err(|error| not_read(&error))?;

    let mut bytes = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| {
            InstallError::disk(&format!("read {}", path.display()), &error)
        })?;
    if bytes.len() as u64 > limit {
        return Err(InstallError::TooLarge {
            name: name.to_string(),
            limit,
        });
    }

    Ok(bytes)
}

/// Whether the file `name` of the plugin of `manifest` is an icon.
fn is_icon(manifest: &Manifest, name: &str) -> bool {
    name != MANIFEST_FILE && name != manifest.plugin().wasm()
}

/// The manifest, the `.wasm` and each icon the manifest names, once each.
fn needed_files(manifest: &Manifest) -> Vec<String> {
    let mut names = vec![
        MANIFEST_FILE.to_string(),
        manifest.plugin().wasm().to_string(),
    ];
    let icons = manifest
        .agents()
        .iter()
        .map(|agent| agent.icon())
        .chain(manifest.providers().iter().map(|provider| provider.icon()));
    for icon in icons {
        if !names.iter().any(|name| name == icon) {
            names.push(icon.to_string());
        }
    }

    names
}

/// The size limit of the file `name` of the plugin of `manifest`.
fn limit_of(manifest: &Manifest, name: &str) -> u64 {
    if name == MANIFEST_FILE {
        MAX_MANIFEST_BYTES
    } else if name == manifest.plugin().wasm() {
        MAX_WASM_BYTES
    } else {
        MAX_ICON_BYTES
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use crate::testing::make_fifo;
    use crate::testing::{
        TempDir, agent_only_wasm, example_files, needs_agent_0_2_error,
        no_provider_contract_error, wasm_with_agent_0_2, write_folder,
    };

    /// A local folder the made-up plugin of a test comes from.
    fn test_folder() -> Source {
        Source::Local {
            folder: std::path::PathBuf::from("/work/example"),
        }
    }

    #[test]
    fn a_folder_gives_its_manifest_wasm_and_icons() {
        let folder = TempDir::new();
        write_folder(folder.path(), &example_files("0.1.0"));
        std::fs::write(folder.path().join("notes.txt"), b"not needed")
            .expect("write");

        let package = of_folder(folder.path(), &|_| {}).expect("a plugin");
        let files =
            fetch(&package, &crate::http::MockHttpClient::new(), &|_| {})
                .expect("files");

        assert_eq!(package.id(), "example");
        assert_eq!(package.tag(), "0.1.0");
        assert!(matches!(package.source(), Source::Local { .. }));
        assert_eq!(
            files.keys().map(String::as_str).collect::<Vec<_>>(),
            [
                "example-agent.svg",
                "example-cloud.svg",
                "example.wasm",
                MANIFEST_FILE
            ]
        );
    }

    #[test]
    fn a_folder_without_an_icon_is_refused() {
        let folder = TempDir::new();
        let mut files = example_files("0.1.0");
        files.remove("example-cloud.svg");
        write_folder(folder.path(), &files);

        let error = of_folder(folder.path(), &|_| {}).expect_err("refused");

        assert_eq!(
            error,
            InstallError::MissingFile("example-cloud.svg".to_string())
        );
    }

    /// Issue 15 of spec 2026-11-23-accounts-apart-from-profiles: a folder
    /// whose `.wasm` exports a contract version this OTTY does not know
    /// needs a newer OTTY, as a release does.
    #[test]
    fn a_folder_whose_wasm_exports_an_unknown_contract_version_needs_a_newer_otty()
     {
        let folder = TempDir::new();
        let mut files = example_files("0.1.0");
        files.insert("example.wasm".to_string(), wasm_with_agent_0_2());
        write_folder(folder.path(), &files);

        let error = of_folder(folder.path(), &|_| {}).expect_err("refused");

        assert_eq!(error, needs_agent_0_2_error());
    }

    #[test]
    fn a_folder_whose_wasm_does_not_serve_a_part_is_refused() {
        let folder = TempDir::new();
        let mut files = example_files("0.1.0");
        files.insert("example.wasm".to_string(), agent_only_wasm());
        write_folder(folder.path(), &files);

        let error = of_folder(folder.path(), &|_| {}).expect_err("refused");

        assert_eq!(error, no_provider_contract_error());
    }

    /// Issue 07 of spec 2026-11-27-plugins-on-trust: a FIFO in place of a
    /// file is refused before it is opened, since opening it would wait
    /// for a writer for ever while the installer lock is held.
    #[cfg(unix)]
    #[test]
    fn a_fifo_in_place_of_a_file_is_refused_without_opening_it() {
        let folder = TempDir::new();
        let mut files = example_files("0.1.0");
        files.remove("example-cloud.svg");
        write_folder(folder.path(), &files);
        make_fifo(&folder.path().join("example-cloud.svg"));

        let error = of_folder(folder.path(), &|_| {}).expect_err("refused");

        assert!(
            matches!(
                &error,
                InstallError::Disk(reason)
                    if reason.contains("example-cloud.svg")
                        && reason.ends_with("it is not a regular file")
            ),
            "{error}"
        );
    }

    /// A link to a file counts as the file it points at.
    #[cfg(unix)]
    #[test]
    fn a_link_to_a_file_is_read_as_the_file() {
        let folder = TempDir::new();
        let mut files = example_files("0.1.0");
        let icon = files.remove("example-cloud.svg").expect("an icon");
        write_folder(folder.path(), &files);
        std::fs::write(folder.path().join("real.svg"), &icon).expect("write");
        std::os::unix::fs::symlink(
            folder.path().join("real.svg"),
            folder.path().join("example-cloud.svg"),
        )
        .expect("a link");

        let read = read_limited(folder.path(), "example-cloud.svg", 1024)
            .expect("read");

        assert_eq!(read, icon);
    }

    #[test]
    fn a_large_icon_is_refused() {
        let mut files = example_files("0.1.0");
        files.insert("example-agent.svg".to_string(), vec![b' '; 17 * 1024]);
        let package = of_files(files, test_folder()).expect("a plugin");

        let error =
            fetch(&package, &crate::http::MockHttpClient::new(), &|_| {})
                .expect_err("refused");

        assert_eq!(
            error,
            InstallError::TooLarge {
                name: "example-agent.svg".to_string(),
                limit: MAX_ICON_BYTES,
            }
        );
    }

    #[test]
    fn an_icon_with_a_script_is_refused() {
        let mut files = example_files("0.1.0");
        files.insert(
            "example-cloud.svg".to_string(),
            br#"<svg xmlns="http://www.w3.org/2000/svg"><script>x()</script></svg>"#.to_vec(),
        );
        let package = of_files(files, test_folder()).expect("a plugin");

        let error =
            fetch(&package, &crate::http::MockHttpClient::new(), &|_| {})
                .expect_err("refused");

        assert!(matches!(error, InstallError::BadIcon { .. }), "{error}");
    }

    #[test]
    fn the_hash_is_lowercase_hex_sha256() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
