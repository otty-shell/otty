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
use std::ffi::OsStr;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::ask::{ASK_LIMIT, ask_login_shell, own_env};
use crate::program_file::find_on_path;
use crate::zdotdir::Zdotdirs;

/// How long a copy is kept before a missing program or variable asks for
/// it again.
const ASK_AGAIN_AFTER: Duration = Duration::from_secs(60);

/// The environment of the user's login shell, one copy per folder. The
/// app and the plugin process each keep their own.
///
/// It asks the shell, which may take up to ten seconds, so it is never
/// used on the UI thread. Each folder has a lock of its own, held while
/// its copy is read or asked, and the lock of the list of folders is held
/// only to find or add a folder: a slow ask in one folder makes no lookup
/// in another folder wait, while two lookups of the same folder still ask
/// once, the second one waiting for the answer of the first.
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
    zdotdirs: Zdotdirs,
    ask_again_after: Duration,
    folders: Mutex<HashMap<PathBuf, Arc<FolderCopy>>>,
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

    /// OTTY's own folders a stale `ZDOTDIR` names, as
    /// [`Self::with_otty_zdotdirs`] gave them.
    pub fn otty_zdotdirs(&self) -> &[PathBuf] {
        self.zdotdirs.otty_folders()
    }

    /// The environment of the user's shell at `shell`, asked by running
    /// OTTY's own binary at `binary` with `--print-env` in it, with
    /// `home` as the home folder. Nothing is asked until it is needed.
    pub fn new(shell: &str, binary: &Path, home: &Path) -> Self {
        Self {
            shell: shell.to_string(),
            binary: binary.to_path_buf(),
            home: home.to_path_buf(),
            zdotdirs: Zdotdirs::of_this_process(Vec::new()),
            ask_again_after: ASK_AGAIN_AFTER,
            folders: Mutex::new(HashMap::new()),
        }
    }

    /// The same environment, with `folders` as OTTY's own folders a
    /// `ZDOTDIR` may name: its zsh integration folder and its config
    /// folder, which tabs of an older OTTY gave as `ZDOTDIR`. Such a
    /// `ZDOTDIR`, inherited by OTTY, is stale: neither the asked shell nor
    /// a program started directly gets it, and the copies leave it out.
    /// Any other `ZDOTDIR` is the user's own and is kept.
    ///
    /// # Example
    ///
    /// ```
    /// use std::path::{Path, PathBuf};
    ///
    /// use otty_app_login_shell::LoginEnvironment;
    ///
    /// let folders = vec![PathBuf::from("/home/user/.config/otty")];
    /// let env = LoginEnvironment::new(
    ///     "/bin/zsh",
    ///     Path::new("/usr/bin/otty"),
    ///     Path::new("/home/user"),
    /// )
    /// .with_otty_zdotdirs(folders.clone());
    ///
    /// assert_eq!(env.otty_zdotdirs(), folders);
    /// ```
    pub fn with_otty_zdotdirs(mut self, folders: Vec<PathBuf>) -> Self {
        self.zdotdirs = Zdotdirs::of_this_process(folders);
        self
    }

    /// The environment of the user's shell at `shell`, asked with the same
    /// binary, home folder and OTTY's own folders as this one: another
    /// shell gives its programs another environment. `None` when `shell`
    /// is this one, which keeps the copies asked so far.
    ///
    /// # Example
    ///
    /// ```
    /// use std::path::Path;
    ///
    /// use otty_app_login_shell::LoginEnvironment;
    ///
    /// let zsh = LoginEnvironment::new(
    ///     "/bin/zsh",
    ///     Path::new("/usr/bin/otty"),
    ///     Path::new("/home/user"),
    /// );
    ///
    /// assert!(zsh.for_shell("/bin/zsh").is_none());
    /// let fish = zsh.for_shell("/usr/bin/fish").expect("another shell");
    /// assert_eq!(fish.shell(), "/usr/bin/fish");
    /// ```
    pub fn for_shell(&self, shell: &str) -> Option<Self> {
        if shell == self.shell {
            return None;
        }

        let env = Self::new(shell, &self.binary, &self.home)
            .with_otty_zdotdirs(self.otty_zdotdirs().to_vec());
        Some(env)
    }

    /// The variables of the copy of `folder`, asked the first time.
    fn vars(&self, folder: &Path) -> Arc<BTreeMap<String, String>> {
        let folder_copy = self.folder_copy(folder);
        let mut kept = folder_copy.lock();

        self.copy_in(&mut kept, folder)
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
        let folder_copy = self.folder_copy(folder);
        let mut kept = folder_copy.lock();

        let vars = self.copy_in(&mut kept, folder);
        let path = vars.get("PATH").map(OsStr::new);
        if let Some(found) = find_on_path(path, folder, program) {
            return Some(found);
        }

        let vars = self.ask_again_if_due(&mut kept, folder)?;
        find_on_path(vars.get("PATH").map(OsStr::new), folder, program)
    }

    /// The value of the variable `name` in the copy of `folder`. When it
    /// is not set and the copy was taken a minute ago or more, the copy is
    /// asked for again. `None` when it is still not set.
    pub fn variable(&self, folder: &Path, name: &str) -> Option<String> {
        let folder_copy = self.folder_copy(folder);
        let mut kept = folder_copy.lock();

        let vars = self.copy_in(&mut kept, folder);
        if let Some(value) = vars.get(name) {
            return Some(value.clone());
        }

        let vars = self.ask_again_if_due(&mut kept, folder)?;
        vars.get(name).cloned()
    }

    /// How `program` starts directly in `working_folder` with the copy of
    /// `folder`: the file [`Self::find_program`] finds there, or `program`
    /// as given when none is found, so starting it says it is missing; the
    /// variables of the copy with `own_env`, the command's own variables,
    /// on top; and `PWD` naming `working_folder` in full, as a shell sets
    /// it.
    pub fn direct_start(
        &self,
        folder: &Path,
        working_folder: &Path,
        program: &str,
        own_env: &[(String, String)],
    ) -> DirectStart {
        let found = self.find_program(folder, program);
        let program = found
            .and_then(|file| file.into_os_string().into_string().ok())
            .unwrap_or_else(|| program.to_string());
        let working_folder = std::path::absolute(working_folder)
            .unwrap_or_else(|_| working_folder.to_path_buf());

        let mut vars = self.vars(folder).as_ref().clone();
        for (name, value) in own_env {
            vars.insert(name.clone(), value.clone());
        }
        let mut removed = vec![String::from("OLDPWD")];
        removed.extend(self.zdotdirs.removed_from_direct_start(&vars));
        match working_folder.to_str() {
            Some(text) => {
                vars.insert(String::from("PWD"), text.to_string());
            },
            // A `PWD` that is not the folder is worse than none.
            None => {
                vars.remove("PWD");
                removed.push(String::from("PWD"));
            },
        }

        DirectStart {
            program,
            folder: working_folder,
            env: vars.into_iter().collect(),
            removed,
        }
    }

    /// The place of the copy of `folder`, added empty when the folder is
    /// new. The list of folders is locked only while it is looked in.
    fn folder_copy(&self, folder: &Path) -> Arc<FolderCopy> {
        let mut folders =
            self.folders.lock().unwrap_or_else(PoisonError::into_inner);

        if let Some(folder_copy) = folders.get(folder) {
            return Arc::clone(folder_copy);
        }

        let folder_copy = Arc::new(FolderCopy::default());
        folders.insert(folder.to_path_buf(), Arc::clone(&folder_copy));
        folder_copy
    }

    /// The copy `kept` of `folder`, asked of the shell when there is none
    /// yet.
    fn copy_in(
        &self,
        kept: &mut Option<KeptCopy>,
        folder: &Path,
    ) -> Arc<BTreeMap<String, String>> {
        let copy = kept.get_or_insert_with(|| self.ask(folder));

        Arc::clone(&copy.vars)
    }

    /// The copy of `folder` asked again and kept in `kept`, when the one
    /// there was taken at least [`ASK_AGAIN_AFTER`] ago; `None` when it is
    /// too soon.
    fn ask_again_if_due(
        &self,
        kept: &mut Option<KeptCopy>,
        folder: &Path,
    ) -> Option<Arc<BTreeMap<String, String>>> {
        let is_due = kept
            .as_ref()
            .is_none_or(|copy| copy.asked_at.elapsed() >= self.ask_again_after);
        if !is_due {
            return None;
        }

        let copy = kept.insert(self.ask(folder));
        Some(Arc::clone(&copy.vars))
    }

    /// A new copy of `folder`: what the user's shell gives there, or
    /// OTTY's own environment when it gives none.
    fn ask(&self, folder: &Path) -> KeptCopy {
        let asked = ask_login_shell(
            &self.shell,
            &self.binary,
            folder,
            &self.zdotdirs,
            ASK_LIMIT,
        );

        let vars = asked.unwrap_or_else(|| {
            log::warn!(
                "the shell {} gave no environment in {}; using OTTY's own",
                self.shell,
                folder.display()
            );
            own_env(&self.zdotdirs)
        });

        KeptCopy {
            vars: Arc::new(vars),
            asked_at: Instant::now(),
        }
    }
}

#[cfg(all(test, unix))]
impl LoginEnvironment {
    /// The same environment, asked again after `ask_again_after` instead of
    /// a minute.
    fn with_ask_again_after(mut self, ask_again_after: Duration) -> Self {
        self.ask_again_after = ask_again_after;
        self
    }

    /// The same environment, with `zdotdirs` as what OTTY knows of the
    /// `ZDOTDIR` it inherited.
    fn with_zdotdirs(mut self, zdotdirs: Zdotdirs) -> Self {
        self.zdotdirs = zdotdirs;
        self
    }
}

impl fmt::Debug for LoginEnvironment {
    /// Names the shell and the folders of the copies, never a value: a
    /// value may be a secret, such as a key exported in `~/.zshrc`.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let folders: Vec<PathBuf> = self
            .folders
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .keys()
            .cloned()
            .collect();

        formatter
            .debug_struct("LoginEnvironment")
            .field("shell", &self.shell)
            .field("home", &self.home)
            .field("folders", &folders)
            .finish()
    }
}

/// The place of the copy of one folder: none until it is first asked.
/// Its lock is held while the copy is read or asked, so a lookup of the
/// same folder waits for an ask that runs and then reads its answer.
#[derive(Default)]
struct FolderCopy {
    kept: Mutex<Option<KeptCopy>>,
}

impl FolderCopy {
    /// The copy, also after a thread panicked while it held it: a copy is
    /// whole either way.
    fn lock(&self) -> MutexGuard<'_, Option<KeptCopy>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// One kept copy: the variables and when they were asked.
struct KeptCopy {
    vars: Arc<BTreeMap<String, String>>,
    asked_at: Instant,
}

/// How a program starts directly, with no shell: the file to run, the
/// folder to run it in, every variable to run it with and the variables it
/// must not get. The arguments go to it as they are.
///
/// The program inherits OTTY's own environment under these variables, so
/// the ones of [`Self::removed_env`] are removed last.
pub struct DirectStart {
    program: String,
    folder: PathBuf,
    env: Vec<(String, String)>,
    removed: Vec<String>,
}

impl DirectStart {
    /// The file to run: the full path found on `PATH`, or the program as
    /// given.
    pub fn program(&self) -> &str {
        &self.program
    }

    /// The folder to run the program in, in full; `PWD` names it.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Every variable to run the program with, as names and values.
    pub fn env(&self) -> &[(String, String)] {
        &self.env
    }

    /// The variables to remove after [`Self::env`] is set: `OLDPWD`, which
    /// tells about OTTY and not about the program, `PWD` when the folder
    /// can not be written as text, and a stale `ZDOTDIR` and
    /// `OTTY_ORIG_ZDOTDIR` OTTY inherited from an OTTY tab.
    pub fn removed_env(&self) -> &[String] {
        &self.removed
    }

    /// A command that runs the program in its folder with its variables,
    /// with no arguments yet.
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
    /// let start = env.direct_start(env.home(), env.home(), "node", &[]);
    ///
    /// let output = start.command().arg("--version").output();
    /// ```
    pub fn command(&self) -> std::process::Command {
        let mut command = std::process::Command::new(&self.program);
        command.current_dir(&self.folder).envs(
            self.env
                .iter()
                .map(|(name, value)| (name.as_str(), value.as_str())),
        );
        for name in &self.removed {
            command.env_remove(name);
        }

        command
    }
}

impl fmt::Debug for DirectStart {
    /// Names the program, the folder and the variables, never a value.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> =
            self.env.iter().map(|(name, _)| name.as_str()).collect();

        formatter
            .debug_struct("DirectStart")
            .field("program", &self.program)
            .field("folder", &self.folder)
            .field("env", &names)
            .field("removed", &self.removed)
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

    /// The environment of a made-up shell in `folder` whose start files
    /// give `PATH=/bin`, and whose ask is slow in the folder `slow` in it:
    /// there the made-up OTTY binary waits until a file `release` is in
    /// `folder` before it prints. The home folder is asked at once.
    fn env_slow_in(folder: &TempDir) -> LoginEnvironment {
        let vars =
            BTreeMap::from([(String::from("PATH"), String::from("/bin"))]);
        let shell = fake_shell(folder);
        let printing = fake_otty(folder, &marked_env(&vars));
        let release = folder.path().join("release");
        let body = format!(
            "case \"$(pwd)\" in\n\
             */slow) while [ ! -e '{}' ]; do sleep 0.01; done ;;\n\
             esac\n\
             exec '{}' \"$@\"",
            release.display(),
            printing.display()
        );
        let binary = executable_script(folder.path(), "slow-otty", &body);
        std::fs::create_dir_all(folder.path().join("slow"))
            .expect("the folder is made");

        LoginEnvironment::new(&shell, &binary, folder.path())
    }

    /// Wait, `limit` at most, until the [`fake_shell`] of `folder`
    /// was started `count` times; whether it was.
    fn wait_for_starts(
        folder: &TempDir,
        count: usize,
        limit: Duration,
    ) -> bool {
        let started = Instant::now();
        while starts(folder) < count {
            if started.elapsed() >= limit {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }

        true
    }

    /// A folder `name` in `folder` with a program `program` in it.
    fn bin_with(folder: &TempDir, name: &str, program: &str) -> PathBuf {
        let bin = folder.path().join(name);
        std::fs::create_dir_all(&bin).expect("the folder is made");

        executable_script(&bin, program, "exit 0")
    }

    /// Settings named another shell: its environment is asked anew, in
    /// the same home folder and with the same own folders; the same shell
    /// keeps the environment it has.
    #[test]
    fn another_shell_gives_a_new_environment_and_the_same_shell_none() {
        let folders = vec![PathBuf::from("/home/user/.config/otty")];
        let zsh = LoginEnvironment::new(
            "/bin/zsh",
            Path::new("/usr/bin/otty"),
            Path::new("/home/user"),
        )
        .with_otty_zdotdirs(folders.clone());

        let same = zsh.for_shell("/bin/zsh");
        let fish = zsh.for_shell("/usr/bin/fish").expect("another shell");

        assert!(same.is_none());
        assert_eq!(fish.shell(), "/usr/bin/fish");
        assert_eq!(fish.home(), Path::new("/home/user"));
        assert_eq!(fish.otty_zdotdirs(), folders);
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

    /// While the shell is slow to answer in a project folder, a lookup in
    /// the home folder, whose copy is kept, answers at once.
    #[test]
    fn a_kept_copy_does_not_wait_for_the_ask_of_another_folder() {
        let folder = TempDir::new("login-env-no-wait");
        let env = Arc::new(env_slow_in(&folder));
        let slow = folder.path().join("slow");
        let _ = env.variable(env.home(), "PATH");

        let asking = {
            let env = Arc::clone(&env);
            std::thread::spawn(move || env.variable(&slow, "PATH"))
        };
        assert!(wait_for_starts(&folder, 2, Duration::from_secs(5)));
        let (sender, answers) = std::sync::mpsc::channel();
        let reading = {
            let env = Arc::clone(&env);
            std::thread::spawn(move || {
                let _ = sender.send(env.variable(env.home(), "PATH"));
            })
        };
        let at_home = answers.recv_timeout(Duration::from_secs(5));

        std::fs::write(folder.path().join("release"), "")
            .expect("the file is made");
        let in_slow = asking.join().expect("the ask ends");
        reading.join().expect("the lookup ends");
        assert_eq!(at_home.ok().flatten().as_deref(), Some("/bin"));
        assert_eq!(in_slow.as_deref(), Some("/bin"));
        assert_eq!(starts(&folder), 2);
    }

    /// Two lookups of a new folder at once start the shell once: the
    /// second waits for the answer of the first.
    #[test]
    fn two_lookups_of_a_new_folder_at_once_ask_once() {
        let folder = TempDir::new("login-env-ask-once");
        let env = Arc::new(env_slow_in(&folder));
        let slow = folder.path().join("slow");
        let lookup = || {
            let env = Arc::clone(&env);
            let slow = slow.clone();
            std::thread::spawn(move || env.variable(&slow, "PATH"))
        };

        let first = lookup();
        assert!(wait_for_starts(&folder, 1, Duration::from_secs(5)));
        let second = lookup();
        // A second shell started meanwhile would show here.
        let _ = wait_for_starts(&folder, 2, Duration::from_millis(200));

        std::fs::write(folder.path().join("release"), "")
            .expect("the file is made");
        let answers =
            [first, second].map(|lookup| lookup.join().ok().flatten());
        assert_eq!(
            answers,
            [Some(String::from("/bin")), Some(String::from("/bin"))]
        );
        assert_eq!(starts(&folder), 1);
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

        let start = env.direct_start(env.home(), env.home(), "coder", &own);
        let missing =
            env.direct_start(env.home(), env.home(), "no-such-coder", &[]);

        assert_eq!(start.program(), coder.display().to_string());
        assert!(
            start
                .env()
                .contains(&(String::from("CODER_HOME"), String::from("/own")))
        );
        assert!(start.env().contains(&(String::from("PATH"), path)));
        assert_eq!(missing.program(), "no-such-coder");
    }

    /// The program gets `PWD` naming the folder it starts in, also over
    /// a `PWD` of the command's own, and `OLDPWD` is to be removed.
    #[test]
    fn a_direct_start_names_its_folder_in_pwd() {
        let folder = TempDir::new("login-env-pwd");
        let work = folder.path().join("work");
        let env = env_of(&folder, "/bin", &[]);
        let own = [(String::from("PWD"), String::from("/own"))];

        let start = env.direct_start(env.home(), &work, "sh", &own);

        assert_eq!(start.folder(), work);
        assert!(
            start
                .env()
                .contains(&(String::from("PWD"), work.display().to_string()))
        );
        assert!(!start.env().iter().any(|(_, value)| value == "/own"));
        assert_eq!(start.removed_env(), ["OLDPWD", "OTTY_ORIG_ZDOTDIR"]);
    }

    /// A folder given relative to the one OTTY runs in is named in full.
    #[test]
    fn a_relative_folder_is_named_in_full() {
        let folder = TempDir::new("login-env-relative");
        let env = env_of(&folder, "/bin", &[]);
        let here = std::env::current_dir().expect("the test runs in a folder");

        let start = env.direct_start(env.home(), Path::new("work"), "sh", &[]);

        assert_eq!(start.folder(), here.join("work"));
    }

    /// The command of a direct start runs in its folder, and the program
    /// sees `PWD` naming it and no `OLDPWD`, also when one is given.
    #[test]
    fn the_command_runs_in_its_folder_with_pwd_and_no_oldpwd() {
        let folder = TempDir::new("login-env-command");
        let work = folder.path().join("work");
        std::fs::create_dir_all(&work).expect("the folder is made");
        let env = env_of(&folder, "/usr/bin:/bin", &[]);
        let own =
            [(String::from("OLDPWD"), folder.path().display().to_string())];
        let start = env.direct_start(env.home(), &work, "printenv", &own);

        let pwd = start.command().arg("PWD").output().expect("printenv runs");
        let oldpwd = start
            .command()
            .arg("OLDPWD")
            .output()
            .expect("printenv runs");

        let work_line = format!("{}\n", work.display());
        assert_eq!(String::from_utf8_lossy(&pwd.stdout), work_line);
        assert_eq!(String::from_utf8_lossy(&oldpwd.stdout), "");
    }

    /// A program started directly by an OTTY that inherited a stale
    /// `ZDOTDIR`, OTTY's old config folder, does not get it; one started
    /// by an OTTY with the user's own `ZDOTDIR` keeps it.
    #[test]
    fn a_direct_start_does_not_get_a_stale_zdotdir() {
        let folder = TempDir::new("login-env-zdotdir");
        let otty_folders = ["/home/user/.config/otty"];
        let stale = env_of(&folder, "/usr/bin:/bin", &[]).with_zdotdirs(
            Zdotdirs::inherited(
                Some("/home/user/.config/otty"),
                None,
                &otty_folders,
            ),
        );
        let own = env_of(&folder, "/usr/bin:/bin", &[]).with_zdotdirs(
            Zdotdirs::inherited(
                Some("/home/user/.config/zsh"),
                None,
                &otty_folders,
            ),
        );

        let from_stale =
            stale.direct_start(stale.home(), stale.home(), "sh", &[]);
        let from_own = own.direct_start(own.home(), own.home(), "sh", &[]);

        assert!(from_stale.removed_env().contains(&String::from("ZDOTDIR")));
        let command = from_stale.command();
        let zdotdir = command
            .get_envs()
            .find(|(name, _)| *name == "ZDOTDIR")
            .map(|(_, value)| value);
        assert_eq!(zdotdir, Some(None), "the command removes ZDOTDIR");
        assert!(!from_own.removed_env().contains(&String::from("ZDOTDIR")));
    }

    #[test]
    fn the_debug_text_shows_no_value() {
        let folder = TempDir::new("login-env-debug");
        let env = env_of(&folder, "/bin", &[("SECRET_KEY", "made-up-secret")]);
        let start = env.direct_start(env.home(), env.home(), "sh", &[]);

        assert!(!format!("{env:?} {start:?}").contains("made-up-secret"));
    }
}
