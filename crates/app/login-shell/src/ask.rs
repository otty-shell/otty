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
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use crate::print_env::{PRINT_ENV_FLAG, env_in_marks};
use crate::wait::output_with_limit;

/// How long the user's shell may take to answer. A shell whose start files
/// wait for something is stopped after it.
pub(crate) const ASK_LIMIT: Duration = Duration::from_secs(10);

/// The variable that holds the path of OTTY's binary for the script, so
/// the script holds no data and reads the same in every shell.
const BINARY_VARIABLE: &str = "OTTY_EXE";

/// The variables left out of the environment: they tell about the shell
/// that was asked, not about the programs started later.
const DROPPED: [&str; 5] = ["PWD", "OLDPWD", "SHLVL", "_", BINARY_VARIABLE];

/// The environment the user's login shell at `shell` gives, started in
/// `folder` with `binary` as OTTY's own binary. `None` when the shell can
/// not start, fails, takes longer than `limit`, or prints no environment,
/// as a shell this script does not fit (nushell, xonsh, elvish) does.
/// The variables of [`DROPPED`] are left out.
pub(crate) fn ask_login_shell(
    shell: &str,
    binary: &Path,
    folder: &Path,
    limit: Duration,
) -> Option<BTreeMap<String, String>> {
    let script = format!("\"${BINARY_VARIABLE}\" {PRINT_ENV_FLAG}");
    let mut command = Command::new(shell);
    command
        .args(["-l", "-i", "-c", &script])
        .env(BINARY_VARIABLE, binary)
        .current_dir(folder);

    let printed = output_with_limit(&mut command, limit)?;

    let mut vars = env_in_marks(&printed)?;
    without_dropped(&mut vars);
    Some(vars)
}

/// OTTY's own environment, without the variables of [`DROPPED`], for when
/// the shell gives none. A variable whose name or value is not UTF-8 is
/// left out.
pub(crate) fn own_env() -> BTreeMap<String, String> {
    let mut vars: BTreeMap<String, String> = std::env::vars_os()
        .filter_map(|(name, value)| {
            Some((name.into_string().ok()?, value.into_string().ok()?))
        })
        .collect();

    without_dropped(&mut vars);
    vars
}

/// Takes the variables of [`DROPPED`] out of `vars`.
fn without_dropped(vars: &mut BTreeMap<String, String>) {
    for name in DROPPED {
        vars.remove(name);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use otty_app_testing::scripts::{executable_script, fake_otty, fake_shell};
    use otty_app_testing::temp_dir::TempDir;

    use super::*;
    use crate::print_env::marked_env;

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

        let vars = ask_login_shell(&shell, &binary, folder.path(), ASK_LIMIT);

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
                ("EDITOR", "vi"),
            ]),
        );

        let vars = ask_login_shell(&shell, &binary, folder.path(), ASK_LIMIT)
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

        let vars = ask_login_shell(&shell, &binary, folder.path(), ASK_LIMIT);

        assert!(vars.is_some_and(|vars| vars.contains_key("EDITOR")));
    }

    #[test]
    fn the_shell_is_asked_in_the_folder_given() {
        let folder = TempDir::new("ask-env-folder");
        let project = folder.path().join("project");
        std::fs::create_dir_all(&project).expect("the folder is made");
        let shell = fake_shell(&folder);
        let binary = fake_otty(&folder, &printed(&[("ASKED_IN", "@PWD@")]));

        let vars = ask_login_shell(&shell, &binary, &project, ASK_LIMIT)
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
            let vars =
                ask_login_shell(&shell, &binary, folder.path(), ASK_LIMIT);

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
            Duration::from_millis(100),
        );

        assert_eq!(vars, None);
        assert!(started.elapsed() < Duration::from_secs(4));
    }

    #[test]
    fn the_own_environment_has_no_dropped_variables() {
        let vars = own_env();

        for name in DROPPED {
            assert!(!vars.contains_key(name), "{name}");
        }
    }
}
