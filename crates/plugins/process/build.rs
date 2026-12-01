//! Names the git commit this crate is built from, so OTTY and a plugin
//! process started from a binary that was updated meanwhile tell each
//! other apart (`BUILD_ID`). It reads no clock, so a build can be
//! reproduced: `OTTY_BUILD_COMMIT` names the commit where there is no git
//! checkout, such as a package build, and `unknown` stands for none.

use std::path::PathBuf;
use std::process::Command;

/// The variable a package build names the commit with.
const COMMIT_VARIABLE: &str = "OTTY_BUILD_COMMIT";

fn main() {
    println!("cargo:rerun-if-env-changed={COMMIT_VARIABLE}");

    let commit = std::env::var(COMMIT_VARIABLE)
        .ok()
        .filter(|commit| !commit.is_empty())
        .or_else(|| git(&["rev-parse", "HEAD"]))
        .unwrap_or_else(|| "unknown".to_string());

    for file in watched_git_files() {
        println!("cargo:rerun-if-changed={}", file.display());
    }
    println!("cargo:rustc-env=OTTY_PLUGIN_BUILD_COMMIT={commit}");
}

/// The files whose change means another commit: `HEAD`, the ref it points
/// to, the packed refs and the log of `HEAD`, which every commit writes to
/// even when the branch's ref is only in the packed refs, where they
/// exist. A file that is not there is left out, as cargo would build again
/// each time for it.
fn watched_git_files() -> Vec<PathBuf> {
    let mut names: Vec<String> = ["HEAD", "packed-refs", "logs/HEAD"]
        .map(String::from)
        .to_vec();
    if let Some(branch) = git(&["symbolic-ref", "-q", "HEAD"]) {
        names.push(branch);
    }

    names
        .iter()
        .filter_map(|name| git(&["rev-parse", "--git-path", name]))
        .map(PathBuf::from)
        .map(|path| match path.is_absolute() {
            true => path,
            false => PathBuf::from(manifest_dir()).join(path),
        })
        .filter(|path| path.exists())
        .collect()
}

/// What `git args` prints, trimmed, run in this crate's folder; `None`
/// when git is not there or fails.
fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(manifest_dir())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }

    let text = String::from_utf8(output.stdout).ok()?;
    Some(text.trim().to_string()).filter(|text| !text.is_empty())
}

/// This crate's folder.
fn manifest_dir() -> String {
    std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".to_string())
}
