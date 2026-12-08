//! Collecting a built version for its release: what OTTY installs, the
//! manifest, the `.wasm` it names and every icon it names, each within the
//! size OTTY takes, with `SHA256SUMS` and `CONTRACTS` (issue 03 of spec
//! 2026-11-27-plugins-on-trust, "After the merge").

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use otty_plugin_manifest::{
    ContractError, ExportedApi, MANIFEST_FILE, Manifest,
};
use otty_plugin_types::{MAX_ICON_BYTES, MAX_MANIFEST_BYTES, MAX_WASM_BYTES};

use crate::entry::Entry;
use crate::files::{FileError, read_limited, write};
use crate::manifest_match::{ManifestMatchError, check_manifest_bytes};
use crate::release_files::{
    CONTRACTS_FILE, SHA256SUMS_FILE, contracts_text, sha256_sums,
};

/// Why a built version can not be collected.
#[derive(Debug, thiserror::Error)]
pub enum CollectError {
    /// The manifest does not fit the author file.
    #[error(transparent)]
    Manifest(#[from] ManifestMatchError),
    /// A file could not be read or written, or is too large.
    #[error(transparent)]
    File(#[from] FileError),
    /// The contracts of the `.wasm` can not be read.
    #[error(transparent)]
    Contracts(#[from] ContractError),
    /// The output folder already holds files.
    #[error("the output folder {0} is not empty")]
    OutNotEmpty(String),
}

/// Collects the version `version` of `entry`, whose code is the plugin
/// folder `source` and whose build is the `.wasm` at `wasm`, into the
/// folder `out`, which must be missing or empty. It holds the manifest,
/// the `.wasm` under the name the manifest gives, every icon the manifest
/// names, `SHA256SUMS` and `CONTRACTS`.
pub fn collect(
    entry: &Entry,
    version: &str,
    source: &Path,
    wasm: &Path,
    out: &Path,
) -> Result<(), CollectError> {
    let manifest_bytes =
        read_limited(&source.join(MANIFEST_FILE), MAX_MANIFEST_BYTES)?;
    let manifest = check_manifest_bytes(entry, version, &manifest_bytes)?;
    let wasm_bytes = read_limited(wasm, MAX_WASM_BYTES)?;
    let exported = ExportedApi::of_wasm(&wasm_bytes)?;

    let mut files = BTreeMap::from([
        (MANIFEST_FILE.to_string(), manifest_bytes),
        (manifest.plugin().wasm().to_string(), wasm_bytes),
    ]);
    for icon in icons_of(&manifest) {
        let bytes = read_limited(&source.join(icon), MAX_ICON_BYTES)?;
        files.insert(icon.to_string(), bytes);
    }

    prepare_out(out)?;
    for (name, bytes) in &files {
        write(&out.join(name), bytes)?;
    }
    write(&out.join(SHA256SUMS_FILE), sha256_sums(&files).as_bytes())?;
    write(
        &out.join(CONTRACTS_FILE),
        contracts_text(&exported).as_bytes(),
    )?;

    Ok(())
}

/// Every icon the parts of `manifest` name, once each.
fn icons_of(manifest: &Manifest) -> Vec<&str> {
    let mut icons: Vec<&str> = manifest
        .agents()
        .iter()
        .map(|agent| agent.icon())
        .chain(manifest.providers().iter().map(|provider| provider.icon()))
        .collect();
    icons.sort_unstable();
    icons.dedup();

    icons
}

/// Makes the folder `out`, refused when it holds files already.
fn prepare_out(out: &Path) -> Result<(), CollectError> {
    let not_written = |source| FileError::Write {
        path: out.to_path_buf(),
        source,
    };

    fs::create_dir_all(out).map_err(not_written)?;
    let mut items = fs::read_dir(out).map_err(not_written)?;
    if items.next().is_some() {
        return Err(CollectError::OutNotEmpty(out.display().to_string()));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::release_files::{
        parse_contracts, parse_sha256_sums, sha256_hex,
    };
    use crate::testing::{
        COMMIT_A, EXAMPLE_VERSION, TempDir, entry, example_folder, example_wasm,
    };

    fn example_entry() -> Entry {
        entry(&[(EXAMPLE_VERSION, COMMIT_A)])
    }

    fn names_in(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .expect("the folder")
            .map(|item| {
                item.expect("an item")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();

        names
    }

    #[test]
    fn a_built_version_gives_its_files_sums_and_contracts() {
        let folder = TempDir::new();
        let out = folder.path().join("example-v0.1.11");

        collect(
            &example_entry(),
            EXAMPLE_VERSION,
            &example_folder(),
            &example_wasm(),
            &out,
        )
        .expect("collected");

        assert_eq!(
            names_in(&out),
            [
                CONTRACTS_FILE,
                SHA256SUMS_FILE,
                "example-agent.svg",
                "example-cloud.svg",
                "example.wasm",
                MANIFEST_FILE,
            ]
        );
        let sums = fs::read_to_string(out.join(SHA256SUMS_FILE)).expect("sums");
        let sums = parse_sha256_sums(&sums).expect("valid sums");
        let wasm = fs::read(example_wasm()).expect("the wasm");
        assert_eq!(sums.len(), 4);
        assert_eq!(sums["example.wasm"], sha256_hex(&wasm));
        let contracts =
            fs::read_to_string(out.join(CONTRACTS_FILE)).expect("contracts");
        assert_eq!(
            contracts,
            "agents.agent 0.1\nagents.provider 0.2\nlanguage 0.1\n"
        );
        assert_eq!(parse_contracts(&contracts).map(|read| read.len()), Ok(3));
    }

    #[test]
    fn a_manifest_that_does_not_fit_is_not_collected() {
        let folder = TempDir::new();
        let out = folder.path().join("out");
        let other = entry(&[("0.1.10", COMMIT_A)]);

        let error =
            collect(&other, "0.1.10", &example_folder(), &example_wasm(), &out)
                .expect_err("refused");

        assert!(matches!(error, CollectError::Manifest(_)), "{error}");
        assert!(!out.exists());
    }

    #[test]
    fn a_large_icon_is_not_collected() {
        let folder = TempDir::new();
        let source =
            crate::testing::source_with(folder.path(), "[plugin]", "[plugin]");
        fs::write(source.join("example-cloud.svg"), vec![b' '; 17 * 1024])
            .expect("write");

        let error = collect(
            &example_entry(),
            EXAMPLE_VERSION,
            &source,
            &example_wasm(),
            &folder.path().join("out"),
        )
        .expect_err("refused");

        assert!(
            matches!(
                error,
                CollectError::File(FileError::TooLarge {
                    limit: MAX_ICON_BYTES,
                    ..
                })
            ),
            "{error}"
        );
    }

    #[test]
    fn a_file_that_is_not_a_component_is_not_collected() {
        let folder = TempDir::new();
        let wasm = folder.path().join("broken.wasm");
        fs::write(&wasm, b"not wasm").expect("write");

        let error = collect(
            &example_entry(),
            EXAMPLE_VERSION,
            &example_folder(),
            &wasm,
            &folder.path().join("out"),
        )
        .expect_err("refused");

        assert!(
            matches!(
                error,
                CollectError::Contracts(ContractError::Unreadable(_))
            ),
            "{error}"
        );
    }

    #[test]
    fn an_output_folder_with_files_is_refused() {
        let folder = TempDir::new();
        let out = folder.path().join("out");
        fs::create_dir_all(&out).expect("create");
        fs::write(out.join("left-over.txt"), b"old").expect("write");

        let error = collect(
            &example_entry(),
            EXAMPLE_VERSION,
            &example_folder(),
            &example_wasm(),
            &out,
        )
        .expect_err("refused");

        assert!(matches!(error, CollectError::OutNotEmpty(_)), "{error}");
    }
}
