//! The two files a release of the registry keeps besides the plugin's
//! own, which `registry.json` is built from: `SHA256SUMS`, the SHA-256 of
//! every file in the format of `sha256sum`, and `CONTRACTS`, the contracts
//! the `.wasm` exports, one `<contract> <version>` line each, such as
//! `agents.agent v1`.

use std::collections::BTreeMap;

use otty_plugin_manifest::{Contract, ContractVersion, ExportedApi};
use sha2::{Digest, Sha256};

/// The file of a release with the SHA-256 of every other file.
pub const SHA256SUMS_FILE: &str = "SHA256SUMS";

/// The file of a release with the contracts its `.wasm` exports.
pub const CONTRACTS_FILE: &str = "CONTRACTS";

/// Why `SHA256SUMS` or `CONTRACTS` of a release can not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReleaseFilesError {
    /// A line of `SHA256SUMS` is not `<sha-256>  <file name>`.
    #[error(
        "{SHA256SUMS_FILE} has a line that is not `<sha-256>  <file name>`: {0}"
    )]
    BadSumLine(String),
    /// A line of `CONTRACTS` is not `<contract> <version>`, such as
    /// `agents.agent v1`.
    #[error(
        "{CONTRACTS_FILE} has a line that is not `<contract> <version>`, such \
         as `agents.agent v1`: {0}"
    )]
    BadContractLine(String),
    /// A file or a contract is listed twice.
    #[error("{file} lists `{name}` twice")]
    Twice {
        /// `SHA256SUMS` or `CONTRACTS`.
        file: &'static str,
        /// The file name or the contract.
        name: String,
    },
}

/// The SHA-256 of `bytes` in lowercase hex.
///
/// ```
/// use otty_plugin_registry::sha256_hex;
///
/// assert_eq!(
///     sha256_hex(b"abc"),
///     "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
/// );
/// ```
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The text of `SHA256SUMS` for `files`, by file name: one
/// `<sha-256>  <name>` line per file, ordered by name, as `sha256sum`
/// writes it.
pub(crate) fn sha256_sums(files: &BTreeMap<String, Vec<u8>>) -> String {
    files
        .iter()
        .map(|(name, bytes)| format!("{}  {name}\n", sha256_hex(bytes)))
        .collect()
}

/// The SHA-256 of each file, by name, from the text of `SHA256SUMS`. A
/// name marked binary with `*` reads as the same name.
pub(crate) fn parse_sha256_sums(
    text: &str,
) -> Result<BTreeMap<String, String>, ReleaseFilesError> {
    let mut sums = BTreeMap::new();

    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let bad = || ReleaseFilesError::BadSumLine(line.to_string());
        let Some((hash, name)) = line.split_once(' ') else {
            return Err(bad());
        };
        let name = name
            .strip_prefix(' ')
            .or_else(|| name.strip_prefix('*'))
            .ok_or_else(bad)?;
        if !is_sha256_hex(hash) || !is_plain_file_name(name) {
            return Err(bad());
        }

        if sums.insert(name.to_string(), hash.to_string()).is_some() {
            return Err(ReleaseFilesError::Twice {
                file: SHA256SUMS_FILE,
                name: name.to_string(),
            });
        }
    }

    Ok(sums)
}

/// The text of `CONTRACTS` for the contracts of `exported`: one
/// `<contract> <version>` line each, such as `agents.agent v1`, ordered by
/// contract.
pub(crate) fn contracts_text(exported: &ExportedApi) -> String {
    let lines: BTreeMap<&str, ContractVersion> = exported
        .versions()
        .iter()
        .map(|(contract, version)| (contract.key(), *version))
        .collect();

    lines
        .iter()
        .map(|(key, version)| format!("{key} {version}\n"))
        .collect()
}

/// The version of each contract, by its key such as `agents.agent`, from
/// the text of `CONTRACTS`.
pub(crate) fn parse_contracts(
    text: &str,
) -> Result<BTreeMap<String, ContractVersion>, ReleaseFilesError> {
    let mut contracts = BTreeMap::new();

    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let bad = || ReleaseFilesError::BadContractLine(line.to_string());
        let Some((key, version)) = line.split_once(' ') else {
            return Err(bad());
        };
        let is_contract = Contract::ALL.iter().any(|known| known.key() == key);
        let version = ContractVersion::parse(version).ok_or_else(bad)?;
        if !is_contract {
            return Err(bad());
        }

        if contracts.insert(key.to_string(), version).is_some() {
            return Err(ReleaseFilesError::Twice {
                file: CONTRACTS_FILE,
                name: key.to_string(),
            });
        }
    }

    Ok(contracts)
}

/// Whether `hash` is a SHA-256 in lowercase hex.
fn is_sha256_hex(hash: &str) -> bool {
    hash.len() == 64
        && hash
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// Whether `name` is a file name with no folder.
fn is_plain_file_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\'])
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABC_SHA256: &str =
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn sums_are_written_by_name_as_sha256sum_writes_them() {
        let files = BTreeMap::from([
            ("b.svg".to_string(), b"abc".to_vec()),
            ("a.wasm".to_string(), b"abc".to_vec()),
        ]);

        let text = sha256_sums(&files);

        assert_eq!(
            text,
            format!("{ABC_SHA256}  a.wasm\n{ABC_SHA256}  b.svg\n")
        );
    }

    #[test]
    fn sums_are_read_back_by_name() {
        let text = format!("{ABC_SHA256}  a.wasm\n{ABC_SHA256} *b.svg\n");

        let sums = parse_sha256_sums(&text).expect("valid");

        assert_eq!(
            sums,
            BTreeMap::from([
                ("a.wasm".to_string(), ABC_SHA256.to_string()),
                ("b.svg".to_string(), ABC_SHA256.to_string()),
            ])
        );
    }

    #[test]
    fn a_broken_sum_line_is_refused() {
        for line in [
            "abc  a.wasm".to_string(),
            format!("{ABC_SHA256} a.wasm"),
            format!("{ABC_SHA256}  ../a.wasm"),
            ABC_SHA256.to_uppercase() + "  a.wasm",
        ] {
            let error = parse_sha256_sums(&line).expect_err(&line);

            assert_eq!(error, ReleaseFilesError::BadSumLine(line.clone()));
        }
    }

    #[test]
    fn contracts_are_written_one_line_each_by_key() {
        let exported = ExportedApi::of_exports(
            [
                "otty:language/language@1.0.0",
                "otty:agents-agent/agent@1.0.0",
            ]
            .into_iter(),
        )
        .expect("exports");

        let text = contracts_text(&exported);

        assert_eq!(text, "agents.agent v1\nlanguage v1\n");
    }

    #[test]
    fn contracts_are_read_back_by_key() {
        let contracts = parse_contracts("agents.agent v1\nlanguage v2beta1\n")
            .expect("valid");

        assert_eq!(
            contracts,
            BTreeMap::from([
                ("agents.agent".to_string(), ContractVersion::stable(1)),
                ("language".to_string(), ContractVersion::beta(2, 1)),
            ])
        );
    }

    #[test]
    fn a_broken_contract_line_is_refused() {
        for line in [
            "agents.agent",
            "agents.agent 0.1",
            "agents.agent 1.0",
            "agents.agent 1.0.0",
            "agents.agent v1.0",
            "agents.other v1",
        ] {
            let error = parse_contracts(line).expect_err(line);

            assert_eq!(
                error,
                ReleaseFilesError::BadContractLine(line.to_string())
            );
        }
        // The review of PR #147: the message names the shape the parser
        // reads, with a line that fits, and shows the line that does not.
        let error = parse_contracts("agents.agent 1.0").expect_err("refused");
        assert_eq!(
            error.to_string(),
            "CONTRACTS has a line that is not `<contract> <version>`, such \
             as `agents.agent v1`: agents.agent 1.0"
        );
    }
}
