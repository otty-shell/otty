//! The session new terminal tabs start: the user's shell, in the home
//! folder or in a folder the tab asks for. Building it writes nothing; the
//! OTTY shell integration is added by [`crate::integrated_shell_session`].
//!
//! A program OTTY starts by name, such as a coding agent, starts directly
//! with the environment of the user's login shell instead
//! ([`command_session`]), so a program installed by a version manager is
//! found.

use std::env;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use iced::futures::channel::oneshot;
use otty_app_domain::shell_session::shell_name;
use otty_app_login_shell::LoginEnvironment;
use otty_ui_term::settings::{LocalSessionOptions, SessionKind};

/// The user's shell that new terminal tabs start: its name and its launch
/// options. A shell always runs on this computer.
///
/// # Examples
///
/// ```
/// use std::path::Path;
///
/// use otty_app_shell::ShellSession;
/// use otty_ui_term::settings::SessionKind;
///
/// let shell = ShellSession::without_integration("/bin/sh");
/// assert_eq!(shell.name(), "sh");
///
/// let SessionKind::Local(options) = shell.session(Some(Path::new("/tmp")))
/// else {
///     panic!("a shell runs on this computer");
/// };
/// assert_eq!(options.working_directory(), &Some("/tmp".into()));
/// ```
#[derive(Debug, Clone)]
pub struct ShellSession {
    name: String,
    options: LocalSessionOptions,
}

impl ShellSession {
    /// Return shell label shown in tab titles.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Return the path of the user's shell, such as `/bin/zsh`.
    pub fn program(&self) -> &str {
        self.options.program()
    }

    /// Return the session a new terminal tab starts: the shell in `folder`,
    /// or without one in the folder its options start in, the home folder.
    pub fn session(&self, folder: Option<&Path>) -> SessionKind {
        let mut options = self.options.clone();
        if let Some(folder) = folder {
            options = options.with_working_directory(folder.to_path_buf());
        }

        SessionKind::from_local_options(options)
    }

    /// Build the session of the shell at `shell_path` from its launch
    /// `options`, named after the shell.
    pub fn from_options(
        shell_path: &str,
        options: LocalSessionOptions,
    ) -> Self {
        Self {
            name: shell_name(shell_path),
            options,
        }
    }

    /// Build the session of the shell at `shell_path`, started in the home
    /// folder, without the OTTY shell integration.
    pub fn without_integration(shell_path: &str) -> Self {
        Self::from_options(shell_path, shell_session_options(shell_path))
    }
}

/// Return the launch options of the shell at `shell_path`: that program,
/// started in the home folder.
///
/// # Examples
///
/// ```
/// use otty_app_shell::shell_session_options;
///
/// let options = shell_session_options("/bin/zsh");
///
/// assert_eq!(options.program(), "/bin/zsh");
/// ```
pub fn shell_session_options(shell_path: &str) -> LocalSessionOptions {
    let options = LocalSessionOptions::default().with_program(shell_path);

    if let Some(home) = env::var_os("HOME") {
        return options.with_working_directory(PathBuf::from(home));
    }

    options
}

/// Return, on a thread of its own, the session that runs `program` with
/// `args` in `folder` directly, with no shell: the program found on the
/// `PATH` of the copy of `login_env` for that folder, the arguments as they
/// are, and the variables of that copy with the terminal's and `env`, the
/// command's own, on top. Asking the user's shell for the copy may take seconds, so
/// it never runs on the UI thread. The task gives nothing when the thread
/// can not start or stops without an answer.
///
/// # Example
///
/// ```
/// use std::path::Path;
/// use std::sync::Arc;
///
/// use otty_app_login_shell::LoginEnvironment;
///
/// let login_env = Arc::new(LoginEnvironment::new(
///     "/bin/zsh",
///     Path::new("/usr/bin/otty"),
///     Path::new("/home/user"),
/// ));
///
/// let session = otty_app_shell::command_session(
///     &login_env,
///     Path::new("/home/user/otty"),
///     "codex",
///     &[String::from("resume")],
///     &[],
/// );
///
/// assert_eq!(session.units(), 1);
/// ```
pub fn command_session(
    login_env: &Arc<LoginEnvironment>,
    folder: &Path,
    program: &str,
    args: &[String],
    env: &[(String, String)],
) -> Task<SessionKind> {
    let login_env = Arc::clone(login_env);
    let folder = folder.to_path_buf();
    let program = program.to_string();
    let args = args.to_vec();
    let env = env.to_vec();

    let built = on_own_thread(move || {
        direct_session(&login_env, &folder, &program, &args, &env)
    });

    Task::perform(built, |session| {
        if session.is_none() {
            log::warn!("the session of a command could not be built");
        }
        session
    })
    .and_then(Task::done)
}

/// The session that runs `program` with `args` and the variables `env` in
/// `folder` directly, with the copy of `login_env` for that folder; it may
/// ask the user's shell for it.
fn direct_session(
    login_env: &LoginEnvironment,
    folder: &Path,
    program: &str,
    args: &[String],
    env: &[(String, String)],
) -> SessionKind {
    let defaults = LocalSessionOptions::default();
    let mut own_env: Vec<(String, String)> = defaults
        .envs()
        .iter()
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    own_env.extend_from_slice(env);

    let start = login_env.direct_start(folder, folder, program, &own_env);

    let mut options = defaults
        .with_program(start.program())
        .with_args(args.to_vec())
        .with_envs(start.env().iter().cloned().collect())
        .with_working_directory(start.folder().to_path_buf());
    for name in start.removed_env() {
        options = options.with_env_removed(name);
    }
    SessionKind::from_local_options(options)
}

/// Run `work` on a thread of its own and wait for its answer without
/// holding up the runtime. Not on the runtime's blocking pool: closing the
/// runtime waits for that pool, so a shell stuck in its start files would
/// keep the app from exiting.
async fn on_own_thread<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (sender, receiver) = oneshot::channel();

    let thread = std::thread::Builder::new()
        .name(String::from("otty-command-session"))
        .spawn(move || {
            let _ = sender.send(work());
        });
    if let Err(err) = thread {
        log::warn!("no thread to build the session of a command: {err}");
        return None;
    }

    receiver.await.ok()
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};

    #[cfg(unix)]
    use iced::futures::StreamExt;
    #[cfg(unix)]
    use iced::futures::executor::block_on;
    #[cfg(unix)]
    use iced_test::runtime::Action;
    #[cfg(unix)]
    use iced_test::runtime::task::into_stream;
    #[cfg(unix)]
    use otty_app_login_shell::marked_env;
    #[cfg(unix)]
    use otty_app_testing::scripts::{executable_script, fake_otty, fake_shell};
    #[cfg(unix)]
    use otty_app_testing::temp_dir::TempDir;
    use otty_ui_term::settings::{LocalSessionOptions, SessionKind};

    use super::*;

    #[test]
    fn given_shell_session_when_constructed_then_getters_return_values() {
        let options = LocalSessionOptions::default().with_program("/bin/sh");
        let session = ShellSession::from_options("/bin/sh", options);

        assert_eq!(session.name(), "sh");
        match session.session(None) {
            SessionKind::Local(options) => {
                assert_eq!(options.program(), "/bin/sh");
            },
            SessionKind::Ssh(_) => {
                panic!("expected local session kind");
            },
        }
    }

    #[test]
    fn given_shell_path_when_session_without_integration_built_then_uses_local_program()
     {
        let session = ShellSession::without_integration("/usr/bin/bash");

        assert_eq!(session.name(), "bash");
        match session.session(None) {
            SessionKind::Local(options) => {
                assert_eq!(options.program(), "/usr/bin/bash");
                assert!(options.args().is_empty());
            },
            SessionKind::Ssh(_) => {
                panic!("expected local session kind");
            },
        }
    }

    #[test]
    fn given_home_when_session_without_integration_built_then_starts_in_home() {
        let home = std::env::var_os("HOME").map(PathBuf::from);

        let session = ShellSession::without_integration("/bin/zsh");

        match session.session(None) {
            SessionKind::Local(options) => {
                assert_eq!(options.working_directory(), &home);
                assert!(options.envs().get("ZDOTDIR").is_none());
            },
            SessionKind::Ssh(_) => {
                panic!("expected local session kind");
            },
        }
    }

    /// A session asked for in a folder starts there and keeps the rest of
    /// the shell's options: its program, arguments and environment.
    #[test]
    fn a_session_in_a_folder_starts_there_and_keeps_the_shell_options() {
        let options = LocalSessionOptions::default()
            .with_program("/bin/zsh")
            .with_args(vec![String::from("-l")])
            .with_env("ZDOTDIR", "/tmp/otty-integration")
            .with_working_directory(PathBuf::from("/home/user"));
        let shell = ShellSession::from_options("/bin/zsh", options);

        let session = shell.session(Some(Path::new("/tmp/project/src")));

        let SessionKind::Local(options) = session else {
            panic!("expected local session kind");
        };
        assert_eq!(options.program(), "/bin/zsh");
        assert_eq!(options.args(), ["-l"]);
        assert_eq!(
            options.envs().get("ZDOTDIR").map(String::as_str),
            Some("/tmp/otty-integration")
        );
        assert_eq!(
            options.working_directory(),
            &Some(PathBuf::from("/tmp/project/src"))
        );
    }

    /// A login environment of a made-up shell in `folder` whose start
    /// files give `vars`; `@PWD@` in a value is the folder it was asked in.
    #[cfg(unix)]
    fn login_env_of(
        folder: &TempDir,
        vars: &[(&str, &str)],
    ) -> LoginEnvironment {
        let vars: BTreeMap<String, String> = vars
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect();
        let shell = fake_shell(folder);
        let binary = fake_otty(folder, &marked_env(&vars));

        LoginEnvironment::new(&shell, &binary, folder.path())
    }

    /// A command starts directly, with no shell: its program found on the
    /// kept `PATH`, its arguments as they are, in its folder, with the
    /// kept variables, the terminal's and its own on top.
    #[cfg(unix)]
    #[test]
    fn a_command_starts_directly_with_the_kept_environment() {
        let folder = TempDir::new("shell-command-direct");
        let bin = folder.path().join("bin");
        std::fs::create_dir_all(&bin).expect("the folder is made");
        let codex = executable_script(&bin, "codex", "exit 0");
        let path = bin.display().to_string();
        let login_env = login_env_of(
            &folder,
            &[("PATH", &path), ("TERM", "dumb"), ("EDITOR", "vi")],
        );
        let args = [String::from(r"it's a \ $HOME")];
        let env = [(
            String::from("CODEX_HOME"),
            String::from("/home/user/.codex-work"),
        )];

        let session =
            direct_session(&login_env, folder.path(), "codex", &args, &env);

        let SessionKind::Local(options) = session else {
            panic!("expected local session kind");
        };
        let env = |name: &str| options.envs().get(name).map(String::as_str);
        assert_eq!(options.program(), &codex.display().to_string());
        assert_eq!(options.args(), [r"it's a \ $HOME"]);
        assert_eq!(
            options.working_directory(),
            &Some(folder.path().to_path_buf())
        );
        assert_eq!(env("CODEX_HOME"), Some("/home/user/.codex-work"));
        assert_eq!(env("EDITOR"), Some("vi"));
        assert_eq!(env("TERM"), Some("xterm-256color"));
        assert_eq!(env("PATH"), Some(path.as_str()));
        assert_eq!(env("ZDOTDIR"), None);
    }

    /// A command gets `PWD` naming the folder it starts in, also over one
    /// of its own, and does not get the `OLDPWD` OTTY runs with.
    #[cfg(unix)]
    #[test]
    fn a_command_gets_pwd_of_its_folder_and_no_oldpwd() {
        let folder = TempDir::new("shell-command-pwd");
        let login_env = login_env_of(&folder, &[("PATH", "/bin")]);
        let env = [(String::from("PWD"), String::from("/own"))];

        let session =
            direct_session(&login_env, folder.path(), "sh", &[], &env);

        let SessionKind::Local(options) = session else {
            panic!("expected local session kind");
        };
        let folder_text = folder.path().display().to_string();
        assert_eq!(options.envs().get("PWD"), Some(&folder_text));
        assert_eq!(options.removed_envs(), ["OLDPWD", "OTTY_ORIG_ZDOTDIR"]);
    }

    /// A tab in a project folder gets the copy taken in that folder, so
    /// the tools a project sets with mise, asdf or direnv are used.
    #[cfg(unix)]
    #[test]
    fn a_tab_in_a_project_gets_the_copy_of_that_folder() {
        let folder = TempDir::new("shell-command-project");
        let project = folder.path().join("project");
        std::fs::create_dir_all(&project).expect("the folder is made");
        let login_env =
            login_env_of(&folder, &[("PATH", "/bin"), ("ASKED_IN", "@PWD@")]);

        let session = direct_session(&login_env, &project, "sh", &[], &[]);

        let SessionKind::Local(options) = session else {
            panic!("expected local session kind");
        };
        let asked_in = options.envs().get("ASKED_IN").map(Path::new);
        assert_eq!(
            asked_in.and_then(|folder| folder.canonicalize().ok()),
            project.canonicalize().ok()
        );
    }

    /// The session is built on a thread of its own, and the task answers
    /// with it.
    #[cfg(unix)]
    #[test]
    fn the_session_is_built_off_the_ui_thread() {
        let folder = TempDir::new("shell-command-task");
        let login_env = Arc::new(login_env_of(&folder, &[("PATH", "/bin")]));

        let task = command_session(&login_env, folder.path(), "sh", &[], &[]);
        let stream = into_stream(task).expect("a task");
        let actions: Vec<Action<SessionKind>> = block_on(stream.collect());

        let sessions: Vec<SessionKind> = actions
            .into_iter()
            .filter_map(|action| match action {
                Action::Output(session) => Some(session),
                _ => None,
            })
            .collect();
        assert!(
            matches!(sessions.as_slice(), [SessionKind::Local(options)]
                if options.program() == "/bin/sh"),
            "{sessions:?}"
        );
    }

    /// Without a folder the session starts where its options say, the home
    /// folder for a shell of the user.
    #[test]
    fn a_session_without_a_folder_starts_in_the_folder_of_its_options() {
        let options = LocalSessionOptions::default()
            .with_program("/bin/sh")
            .with_working_directory(PathBuf::from("/home/user"));
        let shell = ShellSession::from_options("/bin/sh", options);

        let SessionKind::Local(options) = shell.session(None) else {
            panic!("expected local session kind");
        };
        assert_eq!(
            options.working_directory(),
            &Some(PathBuf::from("/home/user"))
        );
    }
}
