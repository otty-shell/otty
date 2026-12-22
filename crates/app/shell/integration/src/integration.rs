//! OTTY shell integration: writes the bundled zsh and bash scripts to OTTY's
//! own integration folder and wires them into a shell's launch options, so
//! the shell reports its commands and current folder to the terminal.
//!
//! The folder holds a `zsh` and a `bash` folder and nothing else, and no
//! shell ever writes into it. A zsh tab starts as a login shell with
//! `ZDOTDIR` naming the `zsh` folder, whose `.zshenv` puts the user's own
//! `ZDOTDIR` back at once, reads the user's `.zshenv` and loads the hooks
//! at the first prompt; zsh then reads the user's other start files from
//! their normal place. A bash tab starts as a login shell in POSIX mode with
//! `ENV` naming the start file of the `bash` folder, which turns POSIX mode
//! off, reads the user's start files and loads the hooks: a login bash
//! ignores `--rcfile`. The bash of macOS at `/bin/bash`, Apple's build of
//! bash 3.2, never reads `ENV`, so its tab is a plain login bash without
//! the integration.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::{env, fs};

use iced::Task;
use otty_app_background::on_own_thread;
use otty_app_domain::shell_session::shell_name;
use otty_app_login_shell::Zdotdirs;
use otty_ui_term::settings::LocalSessionOptions;

use crate::session::{ShellSession, shell_session_options};

const ZSH_HOOKS_SCRIPT: &str =
    include_str!("../../../../../assets/shell-integrations/zsh/zsh-hooks.zsh");
const ZSH_START_SCRIPT: &str =
    include_str!("../../../../../assets/shell-integrations/zsh/zsh-start.zsh");
const BASH_HOOKS_SCRIPT: &str = include_str!(
    "../../../../../assets/shell-integrations/bash/bash-hooks.bash"
);
const BASH_START_SCRIPT: &str = include_str!(
    "../../../../../assets/shell-integrations/bash/bash-start.bash"
);

/// The variable that tells the zsh `.zshenv` of OTTY the user's own
/// `ZDOTDIR`; without it, the user had none.
const ORIGINAL_ZDOTDIR: &str = "OTTY_ORIG_ZDOTDIR";

/// The variable that tells the bash start file of OTTY the user's own
/// `ENV`; without it, the user had none.
const ORIGINAL_BASH_ENV: &str = "OTTY_BASH_ENV";

/// The bash macOS ships: Apple's build of bash 3.2, which in POSIX mode
/// reads the user's start files itself and never reads `ENV`.
const APPLE_SYSTEM_BASH: &str = "/bin/bash";

/// Build the session of the shell at `shell_path`, started in the home
/// folder, with the OTTY shell integration whose files are written to
/// OTTY's integration folder `dir`. A `ZDOTDIR` OTTY inherited that names
/// one of `otty_zdotdirs`, OTTY's own folders, is not the user's. When the
/// files cannot be written, the shell starts without it.
pub fn integrated_shell_session(
    shell_path: &str,
    dir: &Path,
    otty_zdotdirs: &[PathBuf],
) -> ShellSession {
    let options = shell_session_options(shell_path);

    match with_shell_integration(options, dir, otty_zdotdirs) {
        Ok(options) => ShellSession::from_options(shell_path, options),
        Err(err) => {
            log::warn!("shell integration setup failed: {err}");
            ShellSession::without_integration(shell_path)
        },
    }
}

/// Build the session of the shell at `shell_path` as
/// [`integrated_shell_session`] does, on a thread of its own: the
/// integration files are written to OTTY's integration folder `dir` without
/// holding up the window, and the task ends with the session new terminals
/// start. A thread that stops before it answers gives the shell without
/// the integration.
///
/// # Example
///
/// ```no_run
/// use otty_app_shell::{ShellSession, integrate};
///
/// let task: iced::Task<ShellSession> = integrate(
///     String::from("/bin/zsh"),
///     std::env::temp_dir().join("otty-shell-integration"),
///     Vec::new(),
/// );
/// ```
pub fn integrate(
    shell_path: String,
    dir: PathBuf,
    otty_zdotdirs: Vec<PathBuf>,
) -> Task<ShellSession> {
    let plain_shell = shell_path.clone();

    on_own_thread(
        String::from("writing the shell integration"),
        move || integrated_shell_session(&shell_path, &dir, &otty_zdotdirs),
        move || ShellSession::without_integration(&plain_shell),
        |session| session,
    )
}

/// Add the OTTY shell integration, with its files written to OTTY's
/// integration folder `dir`, to a session whose program is zsh or bash, so
/// the shell reports its commands and folder. The shell starts as a login
/// shell and reads the user's own start files. A `ZDOTDIR` OTTY inherited
/// that names one of `otty_zdotdirs`, OTTY's own folders, or the zsh
/// folder of `dir` is not the user's, so a zsh tab does not get it back.
/// The bash of macOS at `/bin/bash` cannot load the integration, so it
/// starts as a plain login shell. Other programs are returned unchanged.
///
/// `dir` must be a folder only OTTY uses, never the user's config folder:
/// the files there are written again when they differ from OTTY's.
pub fn with_shell_integration(
    options: LocalSessionOptions,
    dir: &Path,
    otty_zdotdirs: &[PathBuf],
) -> std::io::Result<LocalSessionOptions> {
    integration_with(
        options,
        dir,
        otty_zdotdirs,
        cfg!(target_os = "macos"),
        &|name| env::var(name).ok(),
    )
}

/// Return the folder of OTTY's integration folder `dir` that zsh tabs get
/// as `ZDOTDIR`. A `ZDOTDIR` naming it outside a tab's start is stale.
///
/// # Example
///
/// ```
/// use std::path::Path;
///
/// let folder = otty_app_shell::zsh_integration_folder(Path::new("/data"));
///
/// assert_eq!(folder, Path::new("/data/zsh"));
/// ```
pub fn zsh_integration_folder(dir: &Path) -> PathBuf {
    dir.join("zsh")
}

/// [`with_shell_integration`] on macOS when `on_macos` is set, with
/// `own_var` giving the variables of OTTY's own environment that the shell
/// must get back: `ZDOTDIR`, `OTTY_ORIG_ZDOTDIR` and `ENV`.
fn integration_with(
    options: LocalSessionOptions,
    dir: &Path,
    otty_zdotdirs: &[PathBuf],
    on_macos: bool,
    own_var: &impl Fn(&str) -> Option<String>,
) -> std::io::Result<LocalSessionOptions> {
    match shell_name(options.program()).as_str() {
        "zsh" => {
            let folder = zsh_integration_folder(dir);
            let mut otty_folders = otty_zdotdirs.to_vec();
            otty_folders.push(folder.clone());
            let zdotdirs = Zdotdirs::new(
                own_var("ZDOTDIR").map(OsString::from),
                own_var(ORIGINAL_ZDOTDIR).map(OsString::from),
                otty_folders,
            );

            zsh_integration(options, &folder, &zdotdirs)
        },
        "bash" if on_macos && is_apple_system_bash(options.program()) => {
            Ok(options.with_args(vec![String::from("-l")]))
        },
        "bash" => bash_integration(options, &dir.join("bash"), own_var),
        _ => Ok(options),
    }
}

/// zsh starts as a login shell with `ZDOTDIR` naming `folder`, which holds
/// OTTY's `.zshenv` and the hooks. The user's own `ZDOTDIR`, as `zdotdirs`
/// tells it, goes along in [`ORIGINAL_ZDOTDIR`] for the `.zshenv` to put
/// back; without one, an inherited [`ORIGINAL_ZDOTDIR`] is removed so the
/// `.zshenv` unsets `ZDOTDIR`.
fn zsh_integration(
    options: LocalSessionOptions,
    folder: &Path,
    zdotdirs: &Zdotdirs,
) -> std::io::Result<LocalSessionOptions> {
    fs::create_dir_all(folder)?;
    write_if_changed(&folder.join(".zshenv"), ZSH_START_SCRIPT)?;
    write_if_changed(&folder.join("zsh-hooks.zsh"), ZSH_HOOKS_SCRIPT)?;

    let options = options
        .with_args(vec![String::from("-l")])
        .with_env("ZDOTDIR", &folder.to_string_lossy());

    Ok(match zdotdirs.users_own() {
        Some(value) => {
            options.with_env(ORIGINAL_ZDOTDIR, &value.to_string_lossy())
        },
        None => options.with_env_removed(ORIGINAL_ZDOTDIR),
    })
}

/// bash starts as a login shell in POSIX mode with `ENV` naming the start
/// file in `folder`, next to the hooks. The user's own `ENV` goes along in
/// [`ORIGINAL_BASH_ENV`] for the start file to put back.
fn bash_integration(
    options: LocalSessionOptions,
    folder: &Path,
    own_var: &impl Fn(&str) -> Option<String>,
) -> std::io::Result<LocalSessionOptions> {
    fs::create_dir_all(folder)?;
    let start_path = folder.join("bash-start.bash");
    write_if_changed(&start_path, BASH_START_SCRIPT)?;
    write_if_changed(&folder.join("bash-hooks.bash"), BASH_HOOKS_SCRIPT)?;

    let options = options
        .with_args(vec![String::from("--posix"), String::from("-l")])
        .with_env("ENV", &start_path.to_string_lossy());

    Ok(match own_var("ENV") {
        Some(value) => options.with_env(ORIGINAL_BASH_ENV, &value),
        None => options.with_env_removed(ORIGINAL_BASH_ENV),
    })
}

/// Whether `program` is the bash macOS ships at `/bin/bash`, which never
/// reads `ENV`, so the bash start file of OTTY would never run in it.
fn is_apple_system_bash(program: &str) -> bool {
    Path::new(program) == Path::new(APPLE_SYSTEM_BASH)
}

/// Write `text` to `path` unless the file already holds it, so a shell
/// that starts while the settings are applied never reads a file that is
/// being written.
fn write_if_changed(path: &Path, text: &str) -> std::io::Result<()> {
    if fs::read_to_string(path).is_ok_and(|current| current == text) {
        return Ok(());
    }

    fs::write(path, text)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::{Path, PathBuf};

    use otty_app_testing::temp_dir::TempDir;
    use otty_ui_term::settings::LocalSessionOptions;
    #[cfg(unix)]
    use otty_ui_term::settings::SessionKind;

    #[cfg(unix)]
    use super::integrated_shell_session;
    use super::integration_with;

    /// OTTY's config folder, which tabs of an older OTTY gave as
    /// `ZDOTDIR`.
    const OTTY_CONFIG_FOLDER: &str = "/home/user/.config/otty";

    fn shell_options(program: &str) -> LocalSessionOptions {
        LocalSessionOptions::default()
            .with_program(program)
            .with_working_directory(PathBuf::from("/home/user/projects"))
    }

    /// The integration of `options` in `dir` with `own` as OTTY's own
    /// variables, on a system other than macOS.
    fn integrated(
        options: LocalSessionOptions,
        dir: &Path,
        own: &[(&str, &str)],
    ) -> LocalSessionOptions {
        integrated_on(false, options, dir, own)
    }

    /// The integration of `options` in `dir` with `own` as OTTY's own
    /// variables, on macOS when `on_macos` is set.
    fn integrated_on(
        on_macos: bool,
        options: LocalSessionOptions,
        dir: &Path,
        own: &[(&str, &str)],
    ) -> LocalSessionOptions {
        let own: BTreeMap<String, String> = own
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect();

        let otty_zdotdirs = [PathBuf::from(OTTY_CONFIG_FOLDER)];

        integration_with(options, dir, &otty_zdotdirs, on_macos, &|name| {
            own.get(name).cloned()
        })
        .expect("setup")
    }

    /// The names of the files in `folder`.
    fn files_in(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .expect("the folder is there")
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();

        names
    }

    #[test]
    fn a_zsh_tab_starts_as_a_login_shell_with_the_zsh_folder_as_zdotdir() {
        let dir = TempDir::new("integration-zsh");

        let options = integrated(shell_options("/bin/zsh"), dir.path(), &[]);

        let zsh_folder = dir.path().join("zsh");
        assert_eq!(files_in(dir.path()), ["zsh"]);
        assert_eq!(files_in(&zsh_folder), [".zshenv", "zsh-hooks.zsh"]);
        assert_eq!(options.program(), "/bin/zsh");
        assert_eq!(options.args(), ["-l"]);
        assert_eq!(
            options.envs().get("ZDOTDIR"),
            Some(&zsh_folder.to_string_lossy().to_string()),
        );
        assert_eq!(options.envs().get("OTTY_ORIG_ZDOTDIR"), None);
        assert_eq!(options.removed_envs(), ["OTTY_ORIG_ZDOTDIR"]);
        assert_eq!(
            options.working_directory(),
            &Some(PathBuf::from("/home/user/projects")),
        );
    }

    /// The user's own `ZDOTDIR` goes to the tab for the `.zshenv` to put
    /// back; OTTY's own folder is never taken for the user's.
    #[test]
    fn the_users_own_zdotdir_goes_to_the_zsh_tab_as_the_original() {
        let dir = TempDir::new("integration-zsh-own");
        let zsh_folder = dir.path().join("zsh").to_string_lossy().to_string();

        let with_own = integrated(
            shell_options("/bin/zsh"),
            dir.path(),
            &[("ZDOTDIR", "/home/user/.config/zsh")],
        );
        let with_otty_folder = integrated(
            shell_options("/bin/zsh"),
            dir.path(),
            &[("ZDOTDIR", &zsh_folder)],
        );

        assert_eq!(
            with_own.envs().get("OTTY_ORIG_ZDOTDIR").map(String::as_str),
            Some("/home/user/.config/zsh")
        );
        assert!(with_own.removed_envs().is_empty());
        assert_eq!(with_otty_folder.envs().get("OTTY_ORIG_ZDOTDIR"), None);
        assert_eq!(with_otty_folder.removed_envs(), ["OTTY_ORIG_ZDOTDIR"]);
    }

    /// An OTTY started from a tab of an older OTTY inherits its config
    /// folder as `ZDOTDIR`: that is not the user's, so the tab does not
    /// get it as the original and its zsh unsets `ZDOTDIR`. The user's own
    /// one that older tab kept goes to the tab instead.
    #[test]
    fn a_stale_zdotdir_does_not_go_to_the_zsh_tab_as_the_original() {
        let dir = TempDir::new("integration-zsh-stale");

        let stale = integrated(
            shell_options("/bin/zsh"),
            dir.path(),
            &[("ZDOTDIR", OTTY_CONFIG_FOLDER)],
        );
        let kept = integrated(
            shell_options("/bin/zsh"),
            dir.path(),
            &[
                ("ZDOTDIR", OTTY_CONFIG_FOLDER),
                ("OTTY_ORIG_ZDOTDIR", "/home/user/.zsh"),
            ],
        );

        assert_eq!(stale.envs().get("OTTY_ORIG_ZDOTDIR"), None);
        assert_eq!(stale.removed_envs(), ["OTTY_ORIG_ZDOTDIR"]);
        assert_eq!(
            kept.envs().get("OTTY_ORIG_ZDOTDIR").map(String::as_str),
            Some("/home/user/.zsh")
        );
        assert!(kept.removed_envs().is_empty());
    }

    #[test]
    fn a_bash_tab_starts_as_a_login_shell_with_env_naming_the_start_file() {
        let dir = TempDir::new("integration-bash");

        let options = integrated(shell_options("/bin/bash"), dir.path(), &[]);
        let with_own_env = integrated(
            shell_options("/bin/bash"),
            dir.path(),
            &[("ENV", "/home/user/.shrc")],
        );

        let bash_folder = dir.path().join("bash");
        assert_eq!(files_in(dir.path()), ["bash"]);
        assert_eq!(
            files_in(&bash_folder),
            ["bash-hooks.bash", "bash-start.bash"]
        );
        assert_eq!(options.program(), "/bin/bash");
        assert_eq!(options.args(), ["--posix", "-l"]);
        assert_eq!(
            options.envs().get("ENV"),
            Some(
                &bash_folder
                    .join("bash-start.bash")
                    .to_string_lossy()
                    .to_string()
            ),
        );
        assert_eq!(options.removed_envs(), ["OTTY_BASH_ENV"]);
        assert_eq!(
            with_own_env.envs().get("OTTY_BASH_ENV").map(String::as_str),
            Some("/home/user/.shrc")
        );
        assert!(with_own_env.removed_envs().is_empty());
    }

    /// The bash of macOS at `/bin/bash` never reads `ENV` in POSIX mode,
    /// so its tab starts as a plain login bash, without the integration:
    /// no POSIX mode, no `ENV`, no files written. Elsewhere `/bin/bash` and
    /// on macOS any other bash, such as Homebrew's, get the integration.
    #[test]
    fn the_bash_of_macos_starts_as_a_plain_login_shell() {
        let dir = TempDir::new("integration-apple-bash");
        let homebrew_dir = TempDir::new("integration-homebrew-bash");

        let apple = integrated_on(
            true,
            shell_options("/bin/bash"),
            dir.path(),
            &[("ENV", "/home/user/.shrc")],
        );
        let homebrew = integrated_on(
            true,
            shell_options("/opt/homebrew/bin/bash"),
            homebrew_dir.path(),
            &[],
        );

        assert_eq!(apple.program(), "/bin/bash");
        assert_eq!(apple.args(), ["-l"]);
        assert!(apple.envs().get("ENV").is_none());
        assert!(apple.removed_envs().is_empty());
        assert_eq!(
            apple.working_directory(),
            &Some(PathBuf::from("/home/user/projects")),
        );
        assert!(files_in(dir.path()).is_empty());
        assert_eq!(homebrew.args(), ["--posix", "-l"]);
        assert!(homebrew.envs().get("ENV").is_some());
    }

    #[test]
    fn given_other_program_when_integration_added_then_options_are_unchanged() {
        let temp_dir = TempDir::new("htop");
        let options = LocalSessionOptions::default().with_program("htop");

        let integrated = integrated(options, temp_dir.path(), &[]);

        assert_eq!(integrated.program(), "htop");
        assert!(integrated.args().is_empty());
        assert!(integrated.envs().get("ZDOTDIR").is_none());
        assert!(files_in(temp_dir.path()).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn given_zsh_when_integrated_session_built_then_it_starts_with_the_integration()
     {
        let temp_dir = TempDir::new("session-zsh");
        let home = std::env::var_os("HOME").map(PathBuf::from);

        let session =
            integrated_shell_session("/bin/zsh", temp_dir.path(), &[]);

        assert_eq!(session.name(), "zsh");
        let SessionKind::Local(options) = session.session(None) else {
            panic!("expected local session kind");
        };
        assert_eq!(options.program(), "/bin/zsh");
        assert_eq!(options.working_directory(), &home);
        assert_eq!(
            options.envs().get("ZDOTDIR"),
            Some(&temp_dir.path().join("zsh").to_string_lossy().to_string()),
        );
        assert!(temp_dir.path().join("zsh").join("zsh-hooks.zsh").exists());
    }

    #[cfg(unix)]
    #[test]
    fn given_folder_that_cannot_be_created_when_integrated_session_built_then_shell_starts_without_it()
     {
        let temp_dir = TempDir::new("session-blocked");
        let file = temp_dir.path().join("file");
        fs::write(&file, "").expect("failed to create a file");

        let session =
            integrated_shell_session("/bin/zsh", &file.join("otty"), &[]);

        assert_eq!(session.name(), "zsh");
        let SessionKind::Local(options) = session.session(None) else {
            panic!("expected local session kind");
        };
        assert_eq!(options.program(), "/bin/zsh");
        assert!(options.args().is_empty());
        assert!(options.envs().get("ZDOTDIR").is_none());
    }

    /// The tests that start a real zsh or bash, as a tab does, in a made-up
    /// home folder whose start files set their own prompt and hooks, with
    /// none of the environment of the user running them. A test whose
    /// shell is not installed says so and passes.
    #[cfg(unix)]
    mod real_shells {
        use std::fs;
        use std::path::{Path, PathBuf};
        use std::process::{Command, Stdio};
        use std::time::Duration;

        use otty_app_login_shell::wait_with_limit;
        use otty_app_testing::scripts::installed_shell;
        use otty_app_testing::temp_dir::TempDir;
        use otty_ui_term::settings::LocalSessionOptions;

        use super::{files_in, integrated_on};

        /// The start of a block event the hooks print.
        const BLOCK_EVENT: &str = "\u{1b}Potty-dcs;block;";

        /// The end of a block event.
        const EVENT_END: &str = "\u{1b}\\";

        /// The command typed in the tab, whose block events are checked.
        const MARKED_COMMAND: &str = "echo marked-command";

        /// The line the tab prints when it is asked what it read.
        const REPORT: &str = r#"echo "READ=$READ;ZDOTDIR=${ZDOTDIR-unset};ORIG=${OTTY_ORIG_ZDOTDIR-unset};ENV=${ENV-unset};HISTFILE=${HISTFILE-unset};USER_HOOKS=${USER_HOOKS-};HOOKS=$(typeset -f _otty_precmd >/dev/null && echo on);POSIX=$(shopt -qo posix 2>/dev/null && echo on)""#;

        /// A `.zshrc` as oh-my-zsh, powerlevel10k or starship set one up:
        /// a prompt of its own and precmd and preexec hooks of its own.
        const ZSHRC_WITH_HOOKS: &str = "autoload -Uz add-zsh-hook\n\
             PROMPT='user> '\n\
             user_precmd() { USER_HOOKS=\"$USER_HOOKS precmd\"; }\n\
             user_preexec() { USER_HOOKS=\"$USER_HOOKS preexec\"; }\n\
             add-zsh-hook precmd user_precmd\n\
             add-zsh-hook preexec user_preexec\n\
             precmd_functions+=(user_starship)\n\
             user_starship() { :; }";

        /// A `~/.bash_profile` with a prompt and a `PROMPT_COMMAND` of its
        /// own.
        const BASH_PROFILE_WITH_HOOKS: &str = "PS1='user$ '\n\
             PROMPT_COMMAND='USER_HOOKS=\"$USER_HOOKS prompt\"'";

        /// A made-up home folder and an integration folder of OTTY.
        struct Place {
            _folder: TempDir,
            home: PathBuf,
            integration: PathBuf,
        }

        impl Place {
            fn new(name: &str) -> Self {
                let folder = TempDir::new(name);
                let home = folder.path().join("home");
                let integration = folder.path().join("integration");
                fs::create_dir_all(&home).expect("the home is made");

                Self {
                    _folder: folder,
                    home,
                    integration,
                }
            }
        }

        /// A start file `name` in `folder` that adds `note` to `READ` when
        /// it is read, then runs `more`.
        fn start_file(folder: &Path, name: &str, note: &str, more: &str) {
            fs::create_dir_all(folder).expect("the folder is made");
            fs::write(
                folder.join(name),
                format!("READ=\"$READ {note}\"\n{more}\n"),
            )
            .expect("the start file is written");
        }

        /// The session of the shell at `program` with the integration in
        /// `place`, OTTY having `own` as its own variables.
        fn tab_of(
            program: &Path,
            place: &Place,
            own: &[(&str, &str)],
        ) -> LocalSessionOptions {
            let options = LocalSessionOptions::default()
                .with_program(&program.to_string_lossy());

            integrated_on(
                cfg!(target_os = "macos"),
                options,
                &place.integration,
                own,
            )
        }

        /// An installed bash the integration loads in. On macOS that is not
        /// the system bash at `/bin/bash`, which never reads `ENV`, but one
        /// from Homebrew.
        fn integrated_bash() -> Option<PathBuf> {
            if !cfg!(target_os = "macos") {
                return installed_shell("bash");
            }

            ["/opt/homebrew/bin/bash", "/usr/local/bin/bash"]
                .iter()
                .map(PathBuf::from)
                .find(|path| path.is_file())
        }

        /// What the tab of `options` prints when [`MARKED_COMMAND`] is
        /// typed and it is asked what it read, started in `home` as an
        /// interactive shell reading its input.
        fn run_tab(options: &LocalSessionOptions, home: &Path) -> String {
            let input = home.join("otty-test-input");
            let output = home.join("otty-test-output");
            fs::write(&input, format!("{MARKED_COMMAND}\n{REPORT}\nexit\n"))
                .expect("the input is written");

            let mut command = Command::new(options.program());
            command
                .args(options.args())
                .arg("-i")
                .env_clear()
                .env("HOME", home)
                .env("PATH", "/usr/bin:/bin")
                // The bash hooks report a command only when they print to a
                // terminal; this stands in for one, as the output is a file.
                .env("__bp_delay_install", "1")
                .envs(options.envs())
                .current_dir(home)
                .stdin(fs::File::open(&input).expect("the input is there"))
                .stdout(fs::File::create(&output).expect("output is made"))
                .stderr(Stdio::null());
            for name in options.removed_envs() {
                command.env_remove(name);
            }
            let mut child = command.spawn().expect("the shell starts");
            let status = wait_with_limit(&mut child, Duration::from_secs(30));
            if status.is_none() {
                let _ = child.kill();
                let _ = child.wait();
                panic!("the shell did not end");
            }

            let printed = fs::read_to_string(&output).expect("output is read");
            let _ = fs::remove_file(&input);
            let _ = fs::remove_file(&output);
            printed
        }

        /// The value of `name` in the report line of `printed`.
        fn reported(printed: &str, name: &str) -> String {
            let line = printed
                .split(EVENT_END)
                .flat_map(str::lines)
                .find(|line| line.starts_with("READ="))
                .unwrap_or_else(|| panic!("no report in {printed:?}"));

            line.split(';')
                .find_map(|part| part.strip_prefix(&format!("{name}=")))
                .unwrap_or_else(|| panic!("no {name} in {printed:?}"))
                .to_string()
        }

        /// The JSON of the block events in `printed`, in order.
        fn events(printed: &str) -> Vec<String> {
            printed
                .split(BLOCK_EVENT)
                .skip(1)
                .filter_map(|rest| rest.split_once(EVENT_END))
                .map(|(hex, _)| {
                    let bytes: Vec<u8> = (0..hex.len())
                        .step_by(2)
                        .filter_map(|at| hex.get(at..at + 2))
                        .filter_map(|pair| u8::from_str_radix(pair, 16).ok())
                        .collect();
                    String::from_utf8_lossy(&bytes).into_owned()
                })
                .collect()
        }

        /// The hooks reported the first prompt, [`MARKED_COMMAND`] when it
        /// started and how it ended, as command blocks need them.
        fn assert_command_is_marked(printed: &str) {
            let events = events(printed);
            let first_prompt = events.first().map(String::as_str);
            assert!(
                first_prompt
                    .is_some_and(|event| event.contains(r#""phase":"precmd""#)),
                "{events:?}"
            );
            let started = events
                .iter()
                .find(|event| {
                    event.contains(r#""phase":"preexec""#)
                        && event
                            .contains(&format!(r#""cmd":"{MARKED_COMMAND}""#))
                })
                .unwrap_or_else(|| {
                    panic!("no start of the command: {events:?}")
                });
            let id = started
                .split(r#""id":""#)
                .nth(1)
                .and_then(|rest| rest.split('"').next())
                .expect("the event has an id");
            let ended = format!(r#""id":"{id}","phase":"exit","exit_code":0"#);
            assert!(
                events.iter().any(|event| event.contains(&ended)),
                "{events:?}"
            );
        }

        /// A zsh tab reads all the user's start files from the home folder,
        /// with `ZDOTDIR` unset. OTTY's hooks run beside the user's own and
        /// mark the command. The integration folder gets nothing: what the
        /// user's `.zshrc` writes to its zsh folder lands in the home.
        #[test]
        fn a_zsh_tab_reads_the_users_files_and_marks_commands() {
            let Some(zsh) = installed_shell("zsh") else {
                eprintln!("zsh is not installed; skipped");
                return;
            };
            let place = Place::new("real-zsh");
            start_file(&place.home, ".zshenv", "zshenv", "");
            start_file(&place.home, ".zprofile", "zprofile", "");
            start_file(
                &place.home,
                ".zshrc",
                "zshrc",
                &format!(
                    "{ZSHRC_WITH_HOOKS}\n\
                     echo dump > \"${{ZDOTDIR:-$HOME}}/.zcompdump-test\""
                ),
            );
            start_file(&place.home, ".zlogin", "zlogin", "");
            let options = tab_of(&zsh, &place, &[]);

            let printed = run_tab(&options, &place.home);

            assert_eq!(
                reported(&printed, "READ"),
                " zshenv zprofile zshrc zlogin"
            );
            assert_eq!(reported(&printed, "ZDOTDIR"), "unset");
            assert_eq!(reported(&printed, "ORIG"), "unset");
            assert_eq!(reported(&printed, "HOOKS"), "on");
            assert_eq!(
                reported(&printed, "USER_HOOKS"),
                " precmd preexec precmd preexec"
            );
            assert_command_is_marked(&printed);
            assert!(place.home.join(".zcompdump-test").exists());
            assert_eq!(files_in(&place.integration), ["zsh"]);
            assert_eq!(
                files_in(&place.integration.join("zsh")),
                [".zshenv", "zsh-hooks.zsh"]
            );
        }

        /// With a `ZDOTDIR` of the user, the zsh tab has it back and reads
        /// the user's start files from it.
        #[test]
        fn a_zsh_tab_gets_the_users_own_zdotdir_back() {
            let Some(zsh) = installed_shell("zsh") else {
                eprintln!("zsh is not installed; skipped");
                return;
            };
            let place = Place::new("real-zsh-own");
            let own = place.home.join(".config").join("zsh");
            start_file(&own, ".zshenv", "own-zshenv", "");
            start_file(&own, ".zprofile", "own-zprofile", "");
            start_file(&own, ".zshrc", "own-zshrc", ZSHRC_WITH_HOOKS);
            start_file(&place.home, ".zshenv", "home-zshenv", "");
            start_file(&place.home, ".zshrc", "home-zshrc", "");
            let own_text = own.to_string_lossy();
            let options = tab_of(&zsh, &place, &[("ZDOTDIR", &own_text)]);

            let printed = run_tab(&options, &place.home);

            assert_eq!(
                reported(&printed, "READ"),
                " own-zshenv own-zprofile own-zshrc"
            );
            assert_eq!(reported(&printed, "ZDOTDIR"), own_text);
            assert_eq!(reported(&printed, "ORIG"), "unset");
            assert_command_is_marked(&printed);
        }

        /// A bash tab is a login shell: it reads `~/.bash_profile`, keeps
        /// the user's `PROMPT_COMMAND` running, keeps its history in
        /// `~/.bash_history`, passes no `ENV` on, and its hooks mark the
        /// command.
        #[test]
        fn a_bash_tab_reads_the_bash_profile_and_marks_commands() {
            let Some(bash) = integrated_bash() else {
                eprintln!("no bash with the integration is installed; skipped");
                return;
            };
            let place = Place::new("real-bash");
            start_file(
                &place.home,
                ".bash_profile",
                "bash_profile",
                BASH_PROFILE_WITH_HOOKS,
            );
            start_file(&place.home, ".bashrc", "bashrc", "");
            let options = tab_of(&bash, &place, &[]);

            let printed = run_tab(&options, &place.home);

            assert_eq!(reported(&printed, "READ"), " bash_profile");
            assert_eq!(reported(&printed, "ENV"), "unset");
            assert_eq!(reported(&printed, "POSIX"), "");
            assert_eq!(
                reported(&printed, "HISTFILE"),
                place.home.join(".bash_history").to_string_lossy()
            );
            assert_eq!(reported(&printed, "HOOKS"), "on");
            assert_eq!(reported(&printed, "USER_HOOKS"), " prompt prompt");
            assert_command_is_marked(&printed);
            assert_eq!(files_in(&place.integration), ["bash"]);
            assert_eq!(
                files_in(&place.integration.join("bash")),
                ["bash-hooks.bash", "bash-start.bash"]
            );
        }

        /// A login bash without `~/.bash_profile` reads the next file
        /// bash itself would: `~/.profile`.
        #[test]
        fn a_bash_tab_without_a_bash_profile_reads_the_profile() {
            let Some(bash) = integrated_bash() else {
                eprintln!("no bash with the integration is installed; skipped");
                return;
            };
            let place = Place::new("real-bash-profile");
            start_file(&place.home, ".profile", "profile", "");
            start_file(&place.home, ".bashrc", "bashrc", "");
            let options = tab_of(&bash, &place, &[]);

            let printed = run_tab(&options, &place.home);

            assert_eq!(reported(&printed, "READ"), " profile");
            assert_command_is_marked(&printed);
        }

        /// The start file also fits a bash that is not a login shell: it
        /// reads `~/.bashrc` then, and the hooks mark the command.
        #[test]
        fn a_bash_that_is_no_login_shell_reads_the_bashrc_and_marks_commands() {
            let Some(bash) = integrated_bash() else {
                eprintln!("no bash with the integration is installed; skipped");
                return;
            };
            let place = Place::new("real-bash-rc");
            start_file(&place.home, ".bash_profile", "bash_profile", "");
            start_file(
                &place.home,
                ".bashrc",
                "bashrc",
                BASH_PROFILE_WITH_HOOKS,
            );
            let options = tab_of(&bash, &place, &[])
                .with_args(vec![String::from("--posix")]);

            let printed = run_tab(&options, &place.home);

            assert_eq!(reported(&printed, "READ"), " bashrc");
            assert_eq!(reported(&printed, "USER_HOOKS"), " prompt prompt");
            assert_command_is_marked(&printed);
        }

        /// The system bash of macOS starts as a plain login bash, as in
        /// Terminal: it reads `~/.bash_profile` itself, is not in POSIX
        /// mode, and has no hooks, because it never reads `ENV`.
        #[cfg(target_os = "macos")]
        #[test]
        fn the_bash_of_macos_is_a_plain_login_shell() {
            let place = Place::new("real-apple-bash");
            start_file(
                &place.home,
                ".bash_profile",
                "bash_profile",
                BASH_PROFILE_WITH_HOOKS,
            );
            start_file(&place.home, ".bashrc", "bashrc", "");
            let options = tab_of(Path::new("/bin/bash"), &place, &[]);

            let printed = run_tab(&options, &place.home);

            assert_eq!(reported(&printed, "READ"), " bash_profile");
            assert_eq!(reported(&printed, "ENV"), "unset");
            assert_eq!(reported(&printed, "POSIX"), "");
            assert_eq!(reported(&printed, "HOOKS"), "");
            assert_eq!(reported(&printed, "USER_HOOKS"), " prompt prompt");
            assert!(events(&printed).is_empty());
        }
    }
}
