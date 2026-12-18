//! `otty-plugin-registry`: the commands the registry's workflows call.
//! Each reads its arguments and calls the library; a failure prints why
//! and exits with 1.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::ExitCode;

use otty_plugin_registry::{
    ChangeError, CollectError, Entry, EntryError, IndexError, LockDiffError,
    ManifestMatchError, UnreleasedError, check_change, check_manifest, collect,
    lock_diff, lock_diff_markdown, unreleased, write_index,
};

/// How to call the tool.
const USAGE: &str = "usage:
  otty-plugin-registry check-change --id <id> --new <path> [--old <path>]
  otty-plugin-registry check-manifest --entry <plugins/id.toml> --version <v> --source <plugin folder>
  otty-plugin-registry collect --entry <plugins/id.toml> --version <v> --source <plugin folder> --wasm <built .wasm> --out <folder>
  otty-plugin-registry unreleased --plugins <plugins folder> --releases <file of release tags>
  otty-plugin-registry index --plugins <plugins folder> --releases <folder of release folders> --download <url> --out <registry.json>
  otty-plugin-registry lock-diff --old <Cargo.lock> --new <Cargo.lock>";

/// The options of one command, `--name value` each.
struct Options {
    values: BTreeMap<String, String>,
}

impl Options {
    /// The value of `--name`, which the command needs.
    fn required(&self, name: &str) -> Result<&str, CommandError> {
        self.optional(name)
            .ok_or_else(|| CommandError::Usage(format!("--{name} is missing")))
    }

    /// The value of `--name`, if given.
    fn optional(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(String::as_str)
    }

    /// The options in `args`, every one of them in `allowed`.
    fn parse(args: &[String], allowed: &[&str]) -> Result<Self, CommandError> {
        let mut values = BTreeMap::new();

        let mut rest = args.iter();
        while let Some(flag) = rest.next() {
            let name = flag
                .strip_prefix("--")
                .filter(|name| allowed.contains(name))
                .ok_or_else(|| {
                    CommandError::Usage(format!("unknown option {flag}"))
                })?;
            let value = rest.next().ok_or_else(|| {
                CommandError::Usage(format!("{flag} needs a value"))
            })?;
            values.insert(name.to_string(), value.clone());
        }

        Ok(Self { values })
    }
}

/// Why a command failed.
#[derive(Debug, thiserror::Error)]
enum CommandError {
    #[error("{0}\n{USAGE}")]
    Usage(String),
    #[error(transparent)]
    Entry(#[from] EntryError),
    #[error(transparent)]
    Change(#[from] ChangeError),
    #[error(transparent)]
    Manifest(#[from] ManifestMatchError),
    #[error(transparent)]
    Collect(#[from] CollectError),
    #[error(transparent)]
    Unreleased(#[from] UnreleasedError),
    #[error(transparent)]
    Index(#[from] IndexError),
    #[error(transparent)]
    LockDiff(#[from] LockDiffError),
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();

    match run(&args) {
        Ok(output) => {
            print!("{output}");
            ExitCode::SUCCESS
        },
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        },
    }
}

/// Runs the command of `args` and gives what it prints.
fn run(args: &[String]) -> Result<String, CommandError> {
    let Some((command, rest)) = args.split_first() else {
        return Err(CommandError::Usage("no command given".to_string()));
    };

    match command.as_str() {
        "check-change" => check_change_command(rest),
        "check-manifest" => check_manifest_command(rest),
        "collect" => collect_command(rest),
        "unreleased" => unreleased_command(rest),
        "index" => index_command(rest),
        "lock-diff" => lock_diff_command(rest),
        _ => Err(CommandError::Usage(format!("unknown command {command}"))),
    }
}

fn check_change_command(args: &[String]) -> Result<String, CommandError> {
    let options = Options::parse(args, &["id", "new", "old"])?;
    let id = options.required("id")?;

    let new = Entry::read_as(id, Path::new(options.required("new")?))?;
    let old = match options.optional("old") {
        Some(path) => Some(Entry::read_as(id, Path::new(path))?),
        None => None,
    };
    let added = check_change(old.as_ref(), &new)?;

    let repository = new.repository();
    Ok(added
        .iter()
        .filter(|version| version.blocked().is_none())
        .map(|version| {
            let commit = version.commit();
            let previous = new
                .previous_of(version.version())
                .map_or("-", |previous| previous.commit());
            let version = version.version();
            format!("{id} {version} {commit} {repository} {previous}\n")
        })
        .collect())
}

fn check_manifest_command(args: &[String]) -> Result<String, CommandError> {
    let options = Options::parse(args, &["entry", "version", "source"])?;

    let entry = Entry::read(Path::new(options.required("entry")?))?;
    check_manifest(
        &entry,
        options.required("version")?,
        Path::new(options.required("source")?),
    )?;

    Ok(String::new())
}

fn collect_command(args: &[String]) -> Result<String, CommandError> {
    let options =
        Options::parse(args, &["entry", "version", "source", "wasm", "out"])?;

    let entry = Entry::read(Path::new(options.required("entry")?))?;
    collect(
        &entry,
        options.required("version")?,
        Path::new(options.required("source")?),
        Path::new(options.required("wasm")?),
        Path::new(options.required("out")?),
    )?;

    Ok(String::new())
}

fn unreleased_command(args: &[String]) -> Result<String, CommandError> {
    let options = Options::parse(args, &["plugins", "releases"])?;

    let found = unreleased(
        Path::new(options.required("plugins")?),
        Path::new(options.required("releases")?),
    )?;

    Ok(found.iter().map(|version| format!("{version}\n")).collect())
}

fn index_command(args: &[String]) -> Result<String, CommandError> {
    let options =
        Options::parse(args, &["plugins", "releases", "download", "out"])?;

    let left_out = write_index(
        Path::new(options.required("plugins")?),
        Path::new(options.required("releases")?),
        options.required("download")?,
        Path::new(options.required("out")?),
    )?;

    for release in &left_out {
        eprintln!("warning: {release}");
    }
    Ok(String::new())
}

fn lock_diff_command(args: &[String]) -> Result<String, CommandError> {
    let options = Options::parse(args, &["old", "new"])?;

    let changes = lock_diff(
        Path::new(options.required("old")?),
        Path::new(options.required("new")?),
    )?;

    Ok(lock_diff_markdown(&changes))
}
