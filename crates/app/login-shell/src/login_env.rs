//! The environment of the user's login shell, kept for the whole run: one
//! copy for the home folder and one for each project folder a program
//! starts in, so the tool versions a project sets with mise, asdf or
//! direnv are used there.
//!
//! A copy is asked for the first time it is needed, and asked again only
//! when a program or a variable is missing in it, at most once a minute,
//! so an agent that an install just added to `PATH` in `~/.zshrc` is found
//! without restarting OTTY, and a program that is really missing does not
//! start a shell on every check.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::ask::{ASK_LIMIT, ask_login_shell, own_env};
use crate::program_file::find_on_path;

/// How long a copy is kept before a missing program or variable asks for
/// it again.
const ASK_AGAIN_AFTER: Duration = Duration::from_secs(60);

/// The environment of the user's login shell, one copy per folder. The
/// app and the plugin process each keep their own.
///
/// It asks the shell, which may take up to ten seconds, so it is never
/// used on the UI thread.
///
/// # Example
///
/// ```no_run
/// use std::path::Path;
///
/// use otty_app_login_shell::{LoginEnvironment, this_binary};
///
/// let env = LoginEnvironment::new(
///     "/bin/zsh",
///     &this_binary(),
///     Path::new("/home/user"),
/// );
///
/// let node = env.find_program(env.home(), "node");
/// ```
pub struct LoginEnvironment {
    shell: String,
    binary: PathBuf,
    home: PathBuf,
    ask_again_after: Duration,
    copies: Mutex<HashMap<PathBuf, KeptCopy>>,
}

impl LoginEnvironment {
    /// The user's shell the environment is asked of, such as `/bin/zsh`.
    pub fn shell(&self) -> &str {
        &self.shell
    }

    /// The home folder, the folder of the copy that is not of a project.
    pub fn home(&self) -> &Path {
        &self.home
    }

    /// The environment of the user's shell at `shell`, asked by running
    /// OTTY's own binary at `binary` with `--print-env` in it, with
    /// `home` as the home folder. Nothing is asked until it is needed.
    pub fn new(shell: &str, binary: &Path, home: &Path) -> Self {
        Self {
            shell: shell.to_string(),
            binary: binary.to_path_buf(),
            home: home.to_path_buf(),
            ask_again_after: ASK_AGAIN_AFTER,
            copies: Mutex::new(HashMap::new()),
        }
    }

    /// The variables of the copy of `folder`, asked the first time.
    fn vars(&self, folder: &Path) -> Arc<BTreeMap<String, String>> {
        let mut copies = self.lock_copies();

        self.copy_in(&mut copies, folder)
    }

    /// The file `program` runs in `folder`, found on the `PATH` of the
    /// copy of that folder; a path is used as given. When it is not found
    /// and the copy was taken a minute ago or more, the copy is asked for
    /// again and the program looked up once more. `None` when it is still
    /// not found.
    pub fn find_program(
        &self,
        folder: &Path,
        program: &str,
    ) -> Option<PathBuf> {
        let mut copies = self.lock_copies();

        let vars = self.copy_in(&mut copies, folder);
        let path = vars.get("PATH").map(String::as_str);
        if let Some(found) = find_on_path(path, folder, program) {
            return Some(found);
        }

        let vars = self.ask_again_if_due(&mut copies, folder)?;
        find_on_path(vars.get("PATH").map(String::as_str), folder, program)
    }

    /// The value of the variable `name` in the copy of `folder`. When it
    /// is not set and the copy was taken a minute ago or more, the copy is
    /// asked for again. `None` when it is still not set.
    pub fn variable(&self, folder: &Path, name: &str) -> Option<String> {
        let mut copies = self.lock_copies();

        let vars = self.copy_in(&mut copies, folder);
        if let Some(value) = vars.get(name) {
            return Some(value.clone());
        }

        let vars = self.ask_again_if_due(&mut copies, folder)?;
        vars.get(name).cloned()
    }

    /// How `program` starts directly in `folder`: the file
    /// [`Self::find_program`] finds, or `program` as given when none is
    /// found, so starting it says it is missing; and the variables of the
    /// copy of `folder` with `own_env`, the command's own variables, on
    /// top.
    pub fn direct_start(
        &self,
        folder: &Path,
        program: &str,
        own_env: &[(String, String)],
    ) -> DirectStart {
        let found = self.find_program(folder, program);
        let program = found
            .and_then(|file| file.into_os_string().into_string().ok())
            .unwrap_or_else(|| program.to_string());

        let mut vars = self.vars(folder).as_ref().clone();
        for (name, value) in own_env {
            vars.insert(name.clone(), value.clone());
        }

        DirectStart {
            program,
            env: vars.into_iter().collect(),
        }
    }

    /// The copy of `folder` in `copies`, asked of the shell when there is
    /// none yet.
    fn copy_in(
        &self,
        copies: &mut HashMap<PathBuf, KeptCopy>,
        folder: &Path,
    ) -> Arc<BTreeMap<String, String>> {
        if let Some(copy) = copies.get(folder) {
            return Arc::clone(&copy.vars);
        }

        let copy = self.ask(folder);
        let vars = Arc::clone(&copy.vars);
        copies.insert(folder.to_path_buf(), copy);
        vars
    }

    /// The copy of `folder` asked again, when the one in `copies` was
    /// taken at least [`ASK_AGAIN_AFTER`] ago; `None` when it is too soon.
    fn ask_again_if_due(
        &self,
        copies: &mut HashMap<PathBuf, KeptCopy>,
        folder: &Path,
    ) -> Option<Arc<BTreeMap<String, String>>> {
        let is_due = copies
            .get(folder)
            .is_none_or(|copy| copy.asked_at.elapsed() >= self.ask_again_after);
        if !is_due {
            return None;
        }

        let copy = self.ask(folder);
        let vars = Arc::clone(&copy.vars);
        copies.insert(folder.to_path_buf(), copy);
        Some(vars)
    }

    /// A new copy of `folder`: what the user's shell gives there, or
    /// OTTY's own environment when it gives none.
    fn ask(&self, folder: &Path) -> KeptCopy {
        let asked =
            ask_login_shell(&self.shell, &self.binary, folder, ASK_LIMIT);

        let vars = asked.unwrap_or_else(|| {
            log::warn!(
                "the shell {} gave no environment in {}; using OTTY's own",
                self.shell,
                folder.display()
            );
            own_env()
        });

        KeptCopy {
            vars: Arc::new(vars),
            asked_at: Instant::now(),
        }
    }

    /// The kept copies, also after a thread panicked while it held them:
    /// a copy is whole either way.
    fn lock_copies(&self) -> MutexGuard<'_, HashMap<PathBuf, KeptCopy>> {
        self.copies.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
impl LoginEnvironment {
    /// The same environment, asked again after `ask_again_after` instead of
    /// a minute.
    fn with_ask_again_after(mut self, ask_again_after: Duration) -> Self {
        self.ask_again_after = ask_again_after;
        self
    }
}

impl fmt::Debug for LoginEnvironment {
    /// Names the shell and the folders of the copies, never a value: a
    /// value may be a secret, such as a key exported in `~/.zshrc`.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let folders: Vec<PathBuf> =
            self.lock_copies().keys().cloned().collect();

        formatter
            .debug_struct("LoginEnvironment")
            .field("shell", &self.shell)
            .field("home", &self.home)
            .field("folders", &folders)
            .finish()
    }
}

/// One kept copy: the variables and when they were asked.
struct KeptCopy {
    vars: Arc<BTreeMap<String, String>>,
    asked_at: Instant,
}

/// How a program starts directly, with no shell: the file to run and every
/// variable to run it with. The arguments go to it as they are.
pub struct DirectStart {
    program: String,
    env: Vec<(String, String)>,
}

impl DirectStart {
    /// The file to run: the full path found on `PATH`, or the program as
    /// given.
    pub fn program(&self) -> &str {
        &self.program
    }

    /// Every variable to run the program with, as names and values.
    pub fn env(&self) -> &[(String, String)] {
        &self.env
    }
}

impl fmt::Debug for DirectStart {
    /// Names the program and the variables, never a value.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> =
            self.env.iter().map(|(name, _)| name.as_str()).collect();

        formatter
            .debug_struct("DirectStart")
            .field("program", &self.program)
            .field("env", &names)
            .finish()
    }
}

/// Return the path of the running binary, OTTY's own, which the user's
/// shell runs with `--print-env`; `otty`, looked up on the shell's
/// `PATH`, when the system does not tell it.
pub fn this_binary() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|err| {
        log::warn!("the path of OTTY's binary is not known: {err}");
        PathBuf::from("otty")
    })
}

#[cfg(all(test, unix))]
mod tests {
    use otty_app_testing::scripts::{
        executable_script, fake_otty, fake_shell, starts,
    };
    use otty_app_testing::temp_dir::TempDir;

    use super::*;
    use crate::print_env::marked_env;

    /// The environment of a made-up shell in `folder` whose start files
    /// give `PATH` and `pairs`; `@PWD@` in a value is the folder it was
    /// asked in.
    fn env_of(
        folder: &TempDir,
        path: &str,
        pairs: &[(&str, &str)],
    ) -> LoginEnvironment {
        let mut vars =
            BTreeMap::from([(String::from("PATH"), path.to_string())]);
        for (name, value) in pairs {
            vars.insert(name.to_string(), value.to_string());
        }
        let shell = fake_shell(folder);
        let binary = fake_otty(folder, &marked_env(&vars));

        LoginEnvironment::new(&shell, &binary, folder.path())
    }

    /// A folder `name` in `folder` with a program `program` in it.
    fn bin_with(folder: &TempDir, name: &str, program: &str) -> PathBuf {
        let bin = folder.path().join(name);
        std::fs::create_dir_all(&bin).expect("the folder is made");

        executable_script(&bin, program, "exit 0")
    }

    #[test]
    fn a_program_is_found_on_the_path_of_the_shell() {
        let folder = TempDir::new("login-env-found");
        let coder = bin_with(&folder, "bin", "coder");
        let path = folder.path().join("bin").display().to_string();
        let env = env_of(&folder, &path, &[]);

        assert_eq!(env.find_program(env.home(), "coder"), Some(coder));
    }

    /// The copy is asked once and kept: more lookups and reads start no
    /// shell.
    #[test]
    fn the_copy_is_asked_once_and_kept() {
        let folder = TempDir::new("login-env-kept");
        let _coder = bin_with(&folder, "bin", "coder");
        let path = folder.path().join("bin").display().to_string();
        let env = env_of(&folder, &path, &[("EDITOR", "vi")]);

        let _ = env.find_program(env.home(), "coder");
        let _ = env.find_program(env.home(), "coder");
        let editor = env.variable(env.home(), "EDITOR");

        assert_eq!(editor.as_deref(), Some("vi"));
        assert_eq!(starts(&folder), 1);
    }

    /// A program the copy does not find asks for the copy again once a
    /// minute has passed, so a program an install just added to `PATH` is
    /// found.
    #[test]
    fn a_missing_program_asks_again_when_the_copy_is_old_enough() {
        let folder = TempDir::new("login-env-again");
        let env = env_of(&folder, "/no/such/bin", &[])
            .with_ask_again_after(Duration::ZERO);

        let found = env.find_program(env.home(), "coder");

        assert_eq!(found, None);
        assert_eq!(starts(&folder), 2);
    }

    /// Within a minute of the last ask, a missing program asks nothing.
    #[test]
    fn a_missing_program_asks_nothing_within_a_minute() {
        let folder = TempDir::new("login-env-not-again");
        let env = env_of(&folder, "/no/such/bin", &[]);

        let first = env.find_program(env.home(), "coder");
        let second = env.find_program(env.home(), "coder");

        assert_eq!((first, second), (None, None));
        assert_eq!(starts(&folder), 1);
    }

    /// The copy asked again is the one kept from then on: a program that
    /// joined `PATH` meanwhile is found.
    #[test]
    fn the_copy_asked_again_finds_a_program_added_meanwhile() {
        let folder = TempDir::new("login-env-added");
        let path = folder.path().join("bin").display().to_string();
        let env =
            env_of(&folder, &path, &[]).with_ask_again_after(Duration::ZERO);
        assert_eq!(env.find_program(env.home(), "coder"), None);

        let coder = bin_with(&folder, "bin", "coder");
        let found = env.find_program(env.home(), "coder");

        assert_eq!(found, Some(coder));
    }

    #[test]
    fn a_missing_variable_asks_again_only_when_the_copy_is_old_enough() {
        let soon = TempDir::new("login-env-variable-soon");
        let due = TempDir::new("login-env-variable-due");
        let asked_soon = env_of(&soon, "/bin", &[]);
        let asked_due =
            env_of(&due, "/bin", &[]).with_ask_again_after(Duration::ZERO);

        let _ = asked_soon.variable(asked_soon.home(), "OTTY_TEST_KEY");
        let _ = asked_soon.variable(asked_soon.home(), "OTTY_TEST_KEY");
        let value = asked_due.variable(asked_due.home(), "OTTY_TEST_KEY");

        assert_eq!(value, None);
        assert_eq!(starts(&soon), 1);
        assert_eq!(starts(&due), 2);
    }

    /// Each project folder has a copy of its own, asked in that folder.
    #[test]
    fn each_folder_has_its_own_copy_asked_there() {
        let folder = TempDir::new("login-env-folders");
        let project = folder.path().join("project");
        std::fs::create_dir_all(&project).expect("the folder is made");
        let env = env_of(&folder, "/bin", &[("ASKED_IN", "@PWD@")]);

        let at_home = env.variable(env.home(), "ASKED_IN");
        let in_project = env.variable(&project, "ASKED_IN");

        let real = |value: Option<String>| {
            value.and_then(|value| Path::new(&value).canonicalize().ok())
        };
        assert_eq!(real(at_home), folder.path().canonicalize().ok());
        assert_eq!(real(in_project), project.canonicalize().ok());
        assert_eq!(starts(&folder), 2);
    }

    /// A shell that gives no environment leaves OTTY's own.
    #[test]
    fn a_shell_that_gives_nothing_leaves_the_own_environment() {
        let folder = TempDir::new("login-env-own");
        let env = LoginEnvironment::new(
            "/no/such/shell",
            Path::new("/no/such/otty"),
            folder.path(),
        );

        let vars = env.vars(env.home());

        assert_eq!(vars.get("PATH"), std::env::var("PATH").ok().as_ref());
    }

    /// A program starts by the file found, with the variables of the copy
    /// and the command's own on top.
    #[test]
    fn a_direct_start_has_the_found_file_and_the_variables_on_top() {
        let folder = TempDir::new("login-env-start");
        let coder = bin_with(&folder, "bin", "coder");
        let path = folder.path().join("bin").display().to_string();
        let env = env_of(&folder, &path, &[("CODER_HOME", "/kept")]);
        let own = [(String::from("CODER_HOME"), String::from("/own"))];

        let start = env.direct_start(env.home(), "coder", &own);
        let missing = env.direct_start(env.home(), "no-such-coder", &[]);

        assert_eq!(start.program(), coder.display().to_string());
        assert!(
            start
                .env()
                .contains(&(String::from("CODER_HOME"), String::from("/own")))
        );
        assert!(start.env().contains(&(String::from("PATH"), path)));
        assert_eq!(missing.program(), "no-such-coder");
    }

    #[test]
    fn the_debug_text_shows_no_value() {
        let folder = TempDir::new("login-env-debug");
        let env = env_of(&folder, "/bin", &[("SECRET_KEY", "made-up-secret")]);
        let start = env.direct_start(env.home(), "sh", &[]);

        assert!(!format!("{env:?} {start:?}").contains("made-up-secret"));
    }
}
