//! The question to the user's login shell: which environment it gives its
//! programs.
//!
//! A program installed by a version manager, such as one under `nvm`, is
//! on `PATH` only after the user's shell has read its start files. When
//! OTTY was started from the desktop, its own `PATH` lacks those folders.
//! So OTTY starts the user's shell as a login and interactive shell, which
//! reads `~/.zprofile` or `~/.bash_profile` and `~/.zshrc` or `~/.bashrc`,
//! and has it run OTTY's own binary with [`PRINT_ENV_FLAG`].

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use crate::print_env::{PRINT_ENV_FLAG, env_in_marks};
use crate::wait::output_with_limit;
use crate::zdotdir::Zdotdirs;

/// How long the user's shell may take to answer. A shell whose start files
/// wait for something is stopped after it.
pub(crate) const ASK_LIMIT: Duration = Duration::from_secs(10);

/// The variable that holds the path of OTTY's binary for the script, so
/// the script holds no data and reads the same in every shell.
const BINARY_VARIABLE: &str = "OTTY_EXE";

/// The variables left out of the environment: they tell about the shell
/// that was asked, not about the programs started later. A stale `ZDOTDIR`
/// and `OTTY_ORIG_ZDOTDIR` are left out too ([`Zdotdirs::drop_from`]).
const DROPPED: [&str; 5] = ["PWD", "OLDPWD", "SHLVL", "_", BINARY_VARIABLE];

/// The environment the user's login shell at `shell` gives, started in
/// `folder` with `binary` as OTTY's own binary. `None` when the shell can
/// not start, fails, takes longer than `limit`, or prints no environment,
/// as a shell this script does not fit (nushell, xonsh, elvish) does.
/// The variables of [`DROPPED`] are left out.
///
/// The shell gets the user's own `ZDOTDIR` as `zdotdirs` tells it, never a
/// stale one OTTY inherited, so zsh reads the user's own start files.
pub(crate) fn ask_login_shell(
    shell: &str,
    binary: &Path,
    folder: &Path,
    zdotdirs: &Zdotdirs,
    limit: Duration,
) -> Option<BTreeMap<String, String>> {
    ask_with(Command::new(shell), binary, folder, zdotdirs, limit)
}

/// OTTY's own environment, without the variables of [`DROPPED`] and the
/// ones `zdotdirs` drops, for when the shell gives none. A variable whose
/// name or value is not UTF-8 is left out.
pub(crate) fn own_env(zdotdirs: &Zdotdirs) -> BTreeMap<String, String> {
    utf8_vars_without_dropped(std::env::vars_os(), zdotdirs)
}

/// [`ask_login_shell`] with `shell` the command of the user's shell,
/// which inherits OTTY's environment and the variables set on it.
fn ask_with(
    mut shell: Command,
    binary: &Path,
    folder: &Path,
    zdotdirs: &Zdotdirs,
    limit: Duration,
) -> Option<BTreeMap<String, String>> {
    let script = format!("\"${BINARY_VARIABLE}\" {PRINT_ENV_FLAG}");
    shell
        .args(["-l", "-i", "-c", &script])
        .env(BINARY_VARIABLE, binary)
        .current_dir(folder);
    zdotdirs.prepare_shell(&mut shell);

    let printed = output_with_limit(&mut shell, limit)?;

    let mut vars = env_in_marks(&printed)?;
    without_dropped(&mut vars, zdotdirs);
    Some(vars)
}

/// The variables of `vars` whose name and value are UTF-8, without the
/// variables of [`DROPPED`] and the ones `zdotdirs` drops.
fn utf8_vars_without_dropped(
    vars: impl Iterator<Item = (OsString, OsString)>,
    zdotdirs: &Zdotdirs,
) -> BTreeMap<String, String> {
    let mut vars: BTreeMap<String, String> = vars
        .filter_map(|(name, value)| {
            Some((name.into_string().ok()?, value.into_string().ok()?))
        })
        .collect();

    without_dropped(&mut vars, zdotdirs);
    vars
}

/// Takes the variables of [`DROPPED`] and the ones `zdotdirs` drops out of
/// `vars`.
fn without_dropped(vars: &mut BTreeMap<String, String>, zdotdirs: &Zdotdirs) {
    for name in DROPPED {
        vars.remove(name);
    }
    zdotdirs.drop_from(vars);
}

#[cfg(all(test, unix))]
mod tests {
    use std::path::PathBuf;

    use otty_app_testing::scripts::{
        executable_script, fake_otty, fake_shell, installed_shell,
    };
    use otty_app_testing::temp_dir::TempDir;

    use super::*;
    use crate::print_env::marked_env;

    /// OTTY's config folder and its zsh integration folder.
    const OTTY_FOLDERS: [&str; 2] = [
        "/home/user/.config/otty",
        "/home/user/.local/share/otty/shell-integration/zsh",
    ];

    /// What OTTY knows of `ZDOTDIR` when it inherited none and has no
    /// folders of its own.
    fn none() -> Zdotdirs {
        Zdotdirs::inherited(None, None, &[])
    }

    /// What the made-up OTTY binary prints for a variable that is not set.
    fn unset() -> String {
        String::from("unset")
    }

    /// A made-up OTTY binary in `folder` that prints what it was started
    /// with: `READ`, which the user's start files add to, and `ZDOTDIR` and
    /// `OTTY_ORIG_ZDOTDIR` both under their own names and as `SEEN_ZDOTDIR`
    /// and `SEEN_ORIG`, which are not dropped. A variable that is not set
    /// prints as `unset`.
    fn telling_otty(folder: &TempDir) -> PathBuf {
        let marked = printed(&[
            ("READ", "@READ@"),
            ("ZDOTDIR", "@ZDOTDIR@"),
            ("OTTY_ORIG_ZDOTDIR", "@ORIG@"),
            ("SEEN_ZDOTDIR", "@ZDOTDIR@"),
            ("SEEN_ORIG", "@ORIG@"),
        ]);
        let body = format!(
            "[ \"$1\" = --print-env ] || exit 2\n\
             printf '%s' '{}' | sed \"s|@READ@|${{READ-unset}}|g; \
             s|@ZDOTDIR@|${{ZDOTDIR-unset}}|g; \
             s|@ORIG@|${{OTTY_ORIG_ZDOTDIR-unset}}|g\"",
            marked.trim()
        );

        executable_script(folder.path(), "telling-otty", &body)
    }

    /// A start file `name` in `folder` that adds `note` to `READ`.
    fn start_file(folder: &Path, name: &str, note: &str) {
        std::fs::create_dir_all(folder).expect("the folder is made");
        std::fs::write(
            folder.join(name),
            format!("export READ=\"${{READ-}} {note}\"\n"),
        )
        .expect("the start file is written");
    }

    /// A command of the real zsh `zsh` with only `home` as the home
    /// folder, a plain `PATH`, and `ZDOTDIR` naming `stale` as OTTY
    /// inherits it from an OTTY tab, with `original` kept as the user's.
    fn zsh_started_from_a_tab(
        zsh: &Path,
        home: &Path,
        stale: &Path,
        original: Option<&Path>,
    ) -> Command {
        let mut command = Command::new(zsh);
        command
            .env_clear()
            .env("HOME", home)
            .env("PATH", "/usr/bin:/bin")
            .env("ZDOTDIR", stale);
        if let Some(original) = original {
            command.env("OTTY_ORIG_ZDOTDIR", original);
        }

        command
    }

    fn printed(pairs: &[(&str, &str)]) -> String {
        let vars: BTreeMap<String, String> = pairs
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect();

        marked_env(&vars)
    }

    #[test]
    fn the_shell_gives_the_environment_its_programs_get() {
        let folder = TempDir::new("ask-env");
        let shell = fake_shell(&folder);
        let binary = fake_otty(
            &folder,
            &format!("Welcome!\n{}", printed(&[("PATH", "/opt/node/bin")])),
        );

        let vars =
            ask_login_shell(&shell, &binary, folder.path(), &none(), ASK_LIMIT);

        assert_eq!(
            vars.and_then(|vars| vars.get("PATH").cloned()).as_deref(),
            Some("/opt/node/bin")
        );
    }

    /// The variables that tell about the asked shell itself are left out.
    #[test]
    fn the_variables_of_the_asked_shell_are_dropped() {
        let folder = TempDir::new("ask-env-dropped");
        let shell = fake_shell(&folder);
        let binary = fake_otty(
            &folder,
            &printed(&[
                ("PWD", "/home/user"),
                ("OLDPWD", "/"),
                ("SHLVL", "2"),
                ("_", "/usr/bin/otty"),
                ("OTTY_EXE", "/usr/bin/otty"),
                ("ZDOTDIR", "/home/user/.config/otty"),
                ("OTTY_ORIG_ZDOTDIR", "/home/user/.zsh"),
                ("EDITOR", "vi"),
            ]),
        );

        let zdotdirs =
            Zdotdirs::inherited(None, None, &["/home/user/.config/otty"]);

        let vars = ask_login_shell(
            &shell,
            &binary,
            folder.path(),
            &zdotdirs,
            ASK_LIMIT,
        )
        .expect("an environment");

        assert_eq!(vars.keys().collect::<Vec<_>>(), ["EDITOR"]);
    }

    /// The path of the binary is data in a variable, so a path with
    /// spaces, quotes and `$` reaches the shell unchanged.
    #[test]
    fn a_binary_path_with_quotes_and_spaces_is_run_as_it_is() {
        let folder = TempDir::new("ask-env-path");
        let odd = folder.path().join("it's a $HOME");
        std::fs::create_dir_all(&odd).expect("the folder is made");
        let shell = fake_shell(&folder);
        let binary = executable_script(
            &odd,
            "otty",
            &format!("printf '%s' '{}'", printed(&[("EDITOR", "vi")]).trim()),
        );

        let vars =
            ask_login_shell(&shell, &binary, folder.path(), &none(), ASK_LIMIT);

        assert!(vars.is_some_and(|vars| vars.contains_key("EDITOR")));
    }

    #[test]
    fn the_shell_is_asked_in_the_folder_given() {
        let folder = TempDir::new("ask-env-folder");
        let project = folder.path().join("project");
        std::fs::create_dir_all(&project).expect("the folder is made");
        let shell = fake_shell(&folder);
        let binary = fake_otty(&folder, &printed(&[("ASKED_IN", "@PWD@")]));

        let vars =
            ask_login_shell(&shell, &binary, &project, &none(), ASK_LIMIT)
                .expect("an environment");

        let asked_in = vars.get("ASKED_IN").map(Path::new);
        assert_eq!(
            asked_in.and_then(|path| path.canonicalize().ok()),
            project.canonicalize().ok()
        );
    }

    /// A shell that prints no environment, as one this script does not
    /// fit, a shell that fails and one that is not there give none.
    #[test]
    fn a_shell_that_gives_no_environment_gives_none() {
        let folder = TempDir::new("ask-env-none");
        let silent = executable_script(folder.path(), "nu", "echo 'nope'");
        let failing = executable_script(folder.path(), "bad", "exit 1");
        let binary = fake_otty(&folder, "");

        for shell in [silent, failing, folder.path().join("missing")] {
            let shell = shell.display().to_string();
            let vars = ask_login_shell(
                &shell,
                &binary,
                folder.path(),
                &none(),
                ASK_LIMIT,
            );

            assert_eq!(vars, None, "{shell}");
        }
    }

    #[test]
    fn a_shell_that_does_not_answer_in_time_is_stopped() {
        let folder = TempDir::new("ask-env-slow");
        let shell = executable_script(folder.path(), "slow-shell", "sleep 5");
        let binary = fake_otty(&folder, "");
        let started = std::time::Instant::now();

        let vars = ask_login_shell(
            &shell.display().to_string(),
            &binary,
            folder.path(),
            &none(),
            Duration::from_millis(100),
        );

        assert_eq!(vars, None);
        assert!(started.elapsed() < Duration::from_secs(4));
    }

    #[test]
    fn the_own_environment_has_no_dropped_variables() {
        let vars = own_env(&none());

        for name in DROPPED {
            assert!(!vars.contains_key(name), "{name}");
        }
    }

    /// OTTY's own environment, which it uses when the shell gives none,
    /// has no stale `ZDOTDIR` and no `OTTY_ORIG_ZDOTDIR`, and keeps the
    /// user's own `ZDOTDIR`.
    #[test]
    fn the_own_environment_keeps_only_the_users_own_zdotdir() {
        let zdotdirs =
            Zdotdirs::inherited(None, None, &["/home/user/.config/otty"]);
        let inherited = |zdotdir: &str| {
            [
                ("ZDOTDIR", zdotdir),
                ("OTTY_ORIG_ZDOTDIR", "/home/user/.zsh"),
                ("EDITOR", "vi"),
            ]
            .map(|(name, value)| (OsString::from(name), OsString::from(value)))
            .into_iter()
        };

        let stale = utf8_vars_without_dropped(
            inherited("/home/user/.config/otty"),
            &zdotdirs,
        );
        let own = utf8_vars_without_dropped(
            inherited("/home/user/.config/zsh"),
            &zdotdirs,
        );

        assert_eq!(stale.keys().collect::<Vec<_>>(), ["EDITOR"]);
        assert_eq!(own.keys().collect::<Vec<_>>(), ["EDITOR", "ZDOTDIR"]);
    }

    /// What the asked shell saw of `ZDOTDIR` and `OTTY_ORIG_ZDOTDIR` with
    /// `zdotdir` and `original` as OTTY inherited them and `otty_folders`
    /// as OTTY's own folders.
    fn seen_by_the_shell(
        zdotdir: Option<&str>,
        original: Option<&str>,
        otty_folders: &[&str],
    ) -> (String, String) {
        let folder = TempDir::new("ask-env-zdotdir");
        let mut shell = Command::new(fake_shell(&folder));
        if let Some(zdotdir) = zdotdir {
            shell.env("ZDOTDIR", zdotdir);
        }
        if let Some(original) = original {
            shell.env("OTTY_ORIG_ZDOTDIR", original);
        }
        let zdotdirs = Zdotdirs::inherited(zdotdir, original, otty_folders);

        let vars = ask_with(
            shell,
            &telling_otty(&folder),
            folder.path(),
            &zdotdirs,
            ASK_LIMIT,
        )
        .expect("an environment");

        assert!(!vars.contains_key("OTTY_ORIG_ZDOTDIR"));
        let seen = |name: &str| vars.get(name).cloned().unwrap_or_default();
        (seen("SEEN_ZDOTDIR"), seen("SEEN_ORIG"))
    }

    /// The user's own `ZDOTDIR`, set in the desktop session, reaches the
    /// asked shell.
    #[test]
    fn the_users_own_zdotdir_reaches_the_shell() {
        let seen = seen_by_the_shell(
            Some("/home/user/.config/zsh"),
            None,
            &OTTY_FOLDERS,
        );

        assert_eq!(seen, (String::from("/home/user/.config/zsh"), unset()));
    }

    /// A `ZDOTDIR` naming OTTY's config folder, as a tab of an older OTTY
    /// gave it, or its integration folder does not reach the asked shell.
    #[test]
    fn a_stale_zdotdir_does_not_reach_the_shell() {
        for stale in OTTY_FOLDERS {
            let seen = seen_by_the_shell(Some(stale), None, &OTTY_FOLDERS);

            assert_eq!(seen, (unset(), unset()), "{stale}");
        }
    }

    /// The user's own `ZDOTDIR` an OTTY tab kept is put back for the asked
    /// shell.
    #[test]
    fn the_kept_original_zdotdir_is_put_back_for_the_shell() {
        let seen = seen_by_the_shell(
            Some("/home/user/.config/otty"),
            Some("/home/user/.zsh"),
            &OTTY_FOLDERS,
        );

        assert_eq!(seen, (String::from("/home/user/.zsh"), unset()));
    }

    /// With `ZDOTDIR` naming OTTY's old config folder in OTTY's own
    /// environment, a real zsh asked reads the user's own start files, not
    /// the ones of that folder, and the kept copy has no `ZDOTDIR`. With
    /// the user's own `ZDOTDIR` kept by a tab, it reads the files there.
    #[test]
    fn a_real_zsh_asked_with_a_stale_zdotdir_reads_the_users_files() {
        let Some(zsh) = installed_shell("zsh") else {
            eprintln!("zsh is not installed; skipped");
            return;
        };
        let folder = TempDir::new("ask-env-real-zsh");
        let home = folder.path().join("home");
        let stale = folder.path().join("stale");
        let own = home.join(".config").join("zsh");
        for (place, note) in [(&home, "home"), (&stale, "stale"), (&own, "own")]
        {
            for name in [".zshenv", ".zprofile", ".zshrc"] {
                start_file(place, name, &format!("{note}{name}"));
            }
        }
        let binary = telling_otty(&folder);
        let stale_text = stale.to_string_lossy();
        let own_text = own.to_string_lossy();
        let otty_folders = [stale_text.as_ref()];

        let without = ask_with(
            zsh_started_from_a_tab(&zsh, &home, &stale, None),
            &binary,
            &home,
            &Zdotdirs::inherited(Some(&stale_text), None, &otty_folders),
            ASK_LIMIT,
        )
        .expect("an environment");
        let with_own = ask_with(
            zsh_started_from_a_tab(&zsh, &home, &stale, Some(&own)),
            &binary,
            &home,
            &Zdotdirs::inherited(
                Some(&stale_text),
                Some(&own_text),
                &otty_folders,
            ),
            ASK_LIMIT,
        )
        .expect("an environment");

        assert_eq!(
            without.get("READ").map(String::as_str),
            Some(" home.zshenv home.zprofile home.zshrc")
        );
        assert_eq!(
            without.get("SEEN_ZDOTDIR").map(String::as_str),
            Some("unset")
        );
        assert_eq!(
            with_own.get("READ").map(String::as_str),
            Some(" own.zshenv own.zprofile own.zshrc")
        );
        assert_eq!(
            with_own.get("ZDOTDIR").map(String::as_str),
            Some(own_text.as_ref())
        );
        for vars in [&without, &with_own] {
            assert!(!vars.contains_key("OTTY_ORIG_ZDOTDIR"));
        }
    }
}
