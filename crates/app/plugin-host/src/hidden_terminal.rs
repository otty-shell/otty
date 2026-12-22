//! A program of a plugin started in a terminal no one sees, for a part
//! that reads its screen, such as a usage panel: directly, with the
//! environment of the user's login shell, the way the agent tab starts it,
//! in a pseudo-terminal of `otty-pty`, with its output fed to OTTY's own
//! terminal engine so the screen can be read as text.
//!
//! The program is never left running: [`RunningTerminal::stop`], called by
//! the host and again when the terminal is dropped, sends it `SIGHUP`, as
//! when a terminal window closes, and kills it when it does not end within
//! a second.

use std::path::{Path, PathBuf};
use std::sync::Arc;
#[cfg(unix)]
use std::time::{Duration, Instant};

use otty_app_login_shell::LoginEnvironment;
#[cfg(unix)]
use otty_libterm::surface::{Flags, SnapshotOwned, Surface, SurfaceConfig};
#[cfg(unix)]
use otty_libterm::{
    DefaultParser, TerminalEngine, TerminalEvent, TerminalEvents,
    TerminalHandle, TerminalOptions, TerminalRequest, TerminalSize, pty,
};
#[cfg(unix)]
use otty_plugin_host::ScreenOutput;
use otty_plugin_host::{
    ProgramCommand, ProgramError, RunningTerminal, StartTerminal,
};

#[cfg(unix)]
use crate::direct_start::can_not_run;

/// How long the screen must stay still after a change before it is given,
/// so a screen drawn in several writes is read whole.
#[cfg(unix)]
const SETTLE: Duration = Duration::from_millis(200);
/// How often the terminal looks for new output while it waits.
#[cfg(unix)]
const POLL: Duration = Duration::from_millis(20);
/// The variables that tell the program what terminal it runs in, the same
/// as in a terminal tab. They come over the login shell's own.
#[cfg(unix)]
const TERMINAL_VARIABLES: [(&str, &str); 2] =
    [("TERM", "xterm-256color"), ("COLORTERM", "truecolor")];

/// Starts agent programs in hidden terminals directly, with the
/// environment of the user's login shell taken in the home folder, in a
/// working folder of OTTY's own.
pub(crate) struct DirectTerminals {
    /// Read only where a hidden terminal can start, on Unix.
    #[cfg_attr(not(unix), allow(dead_code))]
    login_env: Arc<LoginEnvironment>,
    working_dir: PathBuf,
}

impl DirectTerminals {
    /// Terminals whose programs start with the environment `login_env`
    /// keeps, in `working_dir`, which is created when it is missing.
    pub(crate) fn new(
        login_env: Arc<LoginEnvironment>,
        working_dir: &Path,
    ) -> Self {
        Self {
            login_env,
            working_dir: working_dir.to_path_buf(),
        }
    }

    /// Checks what can be checked before anything starts: the working
    /// folder, created when it is missing.
    #[cfg(unix)]
    fn check_start(&self) -> Result<(), ProgramError> {
        std::fs::create_dir_all(&self.working_dir).map_err(|err| {
            ProgramError::NotStarted(format!(
                "can not create the folder {}: {err}",
                self.working_dir.display()
            ))
        })
    }

    /// Starts `command` directly in a pseudo-terminal of `columns` by
    /// `rows`: its program found on the `PATH` of the login shell, its
    /// arguments as they are, the terminal's variables and its own on top
    /// of the shell's.
    #[cfg(unix)]
    fn start_terminal(
        &self,
        command: &ProgramCommand,
        columns: u16,
        rows: u16,
    ) -> Result<PtyTerminal, ProgramError> {
        self.check_start()?;

        let mut own_env: Vec<(String, String)> = TERMINAL_VARIABLES
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect();
        own_env.extend_from_slice(command.env());
        let login_env = &self.login_env;
        let start = login_env.direct_start(
            login_env.home(),
            &self.working_dir,
            command.program(),
            &own_env,
        );
        let size = TerminalSize {
            cell_width: 1,
            cell_height: 1,
            cols: columns,
            rows,
        };
        let mut session = pty::local(start.program())
            .with_args(command.args())
            .with_cwd(start.folder())
            .with_size(size.into())
            .set_controling_tty_enable();
        for (name, value) in start.env() {
            session = session.with_env(name, value);
        }
        for name in start.removed_env() {
            session = session.with_env_remove(name);
        }

        let session = session
            .spawn()
            .map_err(|err| can_not_run(command.program(), &err))?;
        let surface = Surface::new(SurfaceConfig::default(), &size);
        let (mut engine, handle, events) = TerminalEngine::new(
            session,
            DefaultParser::default(),
            surface,
            TerminalOptions::default(),
        )
        .map_err(|err| {
            ProgramError::NotStarted(format!(
                "can not start the terminal: {err}"
            ))
        })?;
        let mut terminal = PtyTerminal {
            engine: None,
            handle,
            events,
            screen: String::new(),
            changed_at: None,
            has_ended: false,
        };
        let resized = engine.process_request(TerminalRequest::Resize(size));
        terminal.engine = Some(engine);

        match resized {
            Ok(()) => Ok(terminal),
            Err(err) => Err(ProgramError::NotStarted(format!(
                "can not start the terminal: {err}"
            ))),
        }
    }
}

impl StartTerminal for DirectTerminals {
    fn working_folder(&self) -> PathBuf {
        self.working_dir.clone()
    }

    #[cfg(unix)]
    fn start(
        &self,
        command: &ProgramCommand,
        cols: u16,
        rows: u16,
    ) -> Result<Box<dyn RunningTerminal>, ProgramError> {
        let terminal = self.start_terminal(command, cols, rows)?;

        Ok(Box::new(terminal))
    }

    /// Without a pseudo-terminal there is no hidden terminal.
    #[cfg(not(unix))]
    fn start(
        &self,
        _command: &ProgramCommand,
        _cols: u16,
        _rows: u16,
    ) -> Result<Box<dyn RunningTerminal>, ProgramError> {
        Err(ProgramError::NotStarted(String::from(
            "a hidden terminal needs a Unix system",
        )))
    }
}

/// A program running in a pseudo-terminal, with its screen kept by OTTY's
/// terminal engine.
///
/// The engine is dropped when the program is stopped, so nothing of it is
/// left once the source is done.
#[cfg(unix)]
pub(crate) struct PtyTerminal {
    engine: Option<TerminalEngine<pty::LocalSession, DefaultParser, Surface>>,
    handle: TerminalHandle,
    events: TerminalEvents,
    screen: String,
    changed_at: Option<Instant>,
    has_ended: bool,
}

#[cfg(unix)]
impl PtyTerminal {
    /// Reads what the program wrote, answers the questions it asked the
    /// terminal (such as where the cursor is), notes whether it ended, and
    /// keeps the newest screen.
    fn read_output(&mut self) {
        let Some(engine) = self.engine.as_mut() else {
            self.has_ended = true;
            return;
        };

        if engine.on_readable().is_err() {
            self.has_ended = true;
        }
        let _ = engine.on_writable();

        while let Ok(event) = self.events.try_recv() {
            if matches!(event, TerminalEvent::ChildExit { .. }) {
                self.has_ended = true;
            }
        }

        if let Some(snapshot) = self.handle.take_snapshot() {
            let text = screen_text(&snapshot);
            if text != self.screen {
                self.screen = text;
                self.changed_at = Some(Instant::now());
            }
        }
    }
}

#[cfg(unix)]
impl RunningTerminal for PtyTerminal {
    fn send_keys(&mut self, keys: &str) -> Result<(), ProgramError> {
        let Some(engine) = self.engine.as_mut().filter(|_| !self.has_ended)
        else {
            return Err(ProgramError::Ended);
        };

        let bytes = keys.as_bytes().to_vec();
        engine
            .process_request(TerminalRequest::WriteBytes(bytes))
            .map_err(|err| ProgramError::NotWritten(err.to_string()))
    }

    /// A screen that keeps changing is given when `until` comes, so the
    /// time limit is kept.
    fn next_screen(&mut self, until: Instant) -> ScreenOutput {
        loop {
            self.read_output();
            let now = Instant::now();

            if let Some(changed_at) = self.changed_at {
                let is_settled = now >= changed_at + SETTLE;
                if is_settled || self.has_ended || now >= until {
                    self.changed_at = None;
                    return ScreenOutput::Screen(self.screen.clone());
                }
            }
            if self.has_ended {
                return ScreenOutput::Ended;
            }
            if now >= until {
                return ScreenOutput::Unchanged;
            }

            std::thread::sleep(POLL);
        }
    }

    fn stop(&mut self) {
        let Some(mut engine) = self.engine.take() else {
            return;
        };

        // Shutting down sends SIGHUP, waits a second, then kills.
        if let Err(err) = engine.process_request(TerminalRequest::Shutdown) {
            log::warn!("the hidden terminal did not shut down: {err}");
        }
    }
}

#[cfg(unix)]
impl Drop for PtyTerminal {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The screen of `snapshot` as text: one line for each row, with the
/// spaces at the end of each row and the empty rows at the end left out.
#[cfg(unix)]
fn screen_text(snapshot: &SnapshotOwned) -> String {
    let view = snapshot.view();
    let spacers = Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER;
    let mut rows = vec![String::new(); view.size.screen_lines];

    for indexed in view.cells {
        let row = usize::try_from(indexed.point.line.0)
            .ok()
            .and_then(|row| rows.get_mut(row));
        let Some(row) = row else {
            continue;
        };
        if indexed.cell.flags.intersects(spacers) {
            continue;
        }

        row.push(indexed.cell.c);
        if let Some(marks) = indexed.cell.zerowidth() {
            row.extend(marks);
        }
    }

    let rows: Vec<&str> = rows.iter().map(|row| row.trim_end()).collect();
    rows.join("\n").trim_end().to_string()
}

#[cfg(all(test, unix))]
mod tests {
    use otty_app_testing::temp_dir::TempDir;

    use super::*;
    use crate::testing::{
        WAIT_LIMIT, agent, is_running, login_env, named, soon, with,
    };

    fn terminals(folder: &TempDir) -> DirectTerminals {
        DirectTerminals::new(login_env(folder), &folder.path().join("probe"))
    }

    fn start(folder: &TempDir, command: &ProgramCommand) -> PtyTerminal {
        terminals(folder)
            .start_terminal(command, 100, 40)
            .unwrap_or_else(|reason| panic!("the program starts: {reason}"))
    }

    /// The screen once it shows `text`, or the last screen after
    /// [`WAIT_LIMIT`].
    fn screen_showing(
        terminal: &mut dyn RunningTerminal,
        text: &str,
    ) -> String {
        let deadline = Instant::now() + WAIT_LIMIT;
        let mut screen = String::new();

        while Instant::now() < deadline && !screen.contains(text) {
            match terminal.next_screen(deadline) {
                ScreenOutput::Screen(next) => screen = next,
                ScreenOutput::Ended => break,
                ScreenOutput::Unchanged => {},
            }
        }

        screen
    }

    /// The process id the program printed before "ready".
    fn printed_pid(screen: &str) -> String {
        screen
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_string()
    }

    #[test]
    fn the_program_runs_in_its_folder_and_screen_with_its_variables() {
        let folder = TempDir::new("terminal-start");
        // The program compares the folders itself: a long temporary path,
        // such as the one macOS gives, wraps on the 100 column screen.
        let root = folder.path().canonicalize().expect("test folder");
        let probe = root.join("probe");
        let probe_folder = probe.display().to_string();
        let command = with(
            &agent(
                &folder,
                "if [ \"$(pwd -P)\" = \"$PROBE_FOLDER\" ]; \
                 then echo \"folder: probe\"; else echo \"folder: other\"; fi\n\
                 echo \"size: $(stty size)\"\n\
                 echo \"term: $TERM\"\n\
                 echo \"config: $CLAUDE_CONFIG_DIR\"\n\
                 echo \"args: $*\"\n\
                 echo ready\n\
                 exec sleep 30",
            ),
            &["--allowed-tools", "", "--strict-mcp-config"],
            &[
                ("CLAUDE_CONFIG_DIR", "/made/up/.claude-work"),
                ("PROBE_FOLDER", &probe_folder),
            ],
        );
        let mut terminal = start(&folder, &command);

        let screen = screen_showing(&mut terminal, "ready");
        terminal.stop();

        assert!(screen.contains("folder: probe"), "{screen}");
        assert!(screen.contains("size: 40 100"), "{screen}");
        assert!(screen.contains("term: xterm-256color"), "{screen}");
        assert!(screen.contains("config: /made/up/.claude-work"), "{screen}");
        assert!(
            screen.contains("args: --allowed-tools  --strict-mcp-config"),
            "{screen}"
        );
    }

    /// The program sees `PWD` naming its folder, and no `OLDPWD`, also
    /// when the command gives one. `printenv` runs with no shell between:
    /// a shell would put a wrong `PWD` right itself.
    #[test]
    fn the_program_sees_pwd_of_its_folder_and_no_oldpwd() {
        let folder = TempDir::new("terminal-pwd");
        let probe = folder.path().join("probe").display().to_string();
        let old = folder.path().display().to_string();
        let pwd = named("printenv", &["PWD"]);
        let oldpwd = with(
            &agent(
                &folder,
                "echo \"old: [$(printenv OLDPWD)]\"\n\
                 echo ready\n\
                 exec sleep 30",
            ),
            &[],
            &[("OLDPWD", &old)],
        );
        let mut pwd = start(&folder, &pwd);
        let mut oldpwd = start(&folder, &oldpwd);

        // A long temporary path wraps on the 100 column screen.
        let pwd_screen = screen_showing(&mut pwd, "probe").replace('\n', "");
        let oldpwd_screen = screen_showing(&mut oldpwd, "ready");
        pwd.stop();
        oldpwd.stop();

        assert_eq!(pwd_screen, probe);
        assert!(oldpwd_screen.contains("old: []"), "{oldpwd_screen}");
    }

    #[test]
    fn keys_reach_the_program_and_its_answer_shows_on_the_screen() {
        let folder = TempDir::new("terminal-keys");
        let command = agent(
            &folder,
            "echo ready\n\
             read line\n\
             echo \"got: $line\"\n\
             exec sleep 30",
        );
        let mut terminal = start(&folder, &command);
        let _ = screen_showing(&mut terminal, "ready");

        let sent = terminal.send_keys("/usage\r");
        let screen = screen_showing(&mut terminal, "got: /usage");
        terminal.stop();

        assert_eq!(sent, Ok(()));
        assert!(screen.contains("got: /usage"), "{screen}");
    }

    #[test]
    fn a_program_that_ends_shows_its_last_screen_and_then_ended() {
        let folder = TempDir::new("terminal-end");
        let command = agent(&folder, "echo bye");
        let mut terminal = start(&folder, &command);

        let screen = screen_showing(&mut terminal, "bye");
        let deadline = soon();
        let mut output = terminal.next_screen(deadline);
        while matches!(output, ScreenOutput::Screen(_)) {
            output = terminal.next_screen(deadline);
        }

        assert!(screen.contains("bye"), "{screen}");
        assert_eq!(output, ScreenOutput::Ended);
        assert!(terminal.send_keys("x").is_err());
        terminal.stop();
    }

    #[test]
    fn a_still_screen_is_unchanged_until_the_time_given() {
        let folder = TempDir::new("terminal-still");
        let command = agent(&folder, "echo ready\nexec sleep 30");
        let mut terminal = start(&folder, &command);
        let _ = screen_showing(&mut terminal, "ready");
        let started = Instant::now();

        let output =
            terminal.next_screen(Instant::now() + Duration::from_millis(100));
        terminal.stop();

        assert_eq!(output, ScreenOutput::Unchanged);
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_program_that_ignores_the_hangup_is_killed() {
        let folder = TempDir::new("terminal-kill");
        let command =
            agent(&folder, "trap '' HUP\necho \"$$ ready\"\nexec sleep 30");
        let mut terminal = start(&folder, &command);
        let pid = printed_pid(&screen_showing(&mut terminal, "ready"));
        assert!(is_running(&pid), "the program runs as {pid}");

        terminal.stop();

        assert!(!is_running(&pid));
    }

    #[test]
    fn a_dropped_terminal_stops_its_program() {
        let folder = TempDir::new("terminal-drop");
        let command = agent(&folder, "echo \"$$ ready\"\nexec sleep 30");
        let mut terminal = start(&folder, &command);
        let pid = printed_pid(&screen_showing(&mut terminal, "ready"));
        assert!(is_running(&pid), "the program runs as {pid}");

        drop(terminal);

        assert!(!is_running(&pid));
    }

    #[test]
    fn a_program_that_is_not_found_starts_nothing() {
        let folder = TempDir::new("terminal-missing");
        let terminals = terminals(&folder);

        let result =
            terminals.start_terminal(&named("otty-no-such-agent", &[]), 80, 24);

        assert!(
            matches!(
                result.err(),
                Some(ProgramError::NotStarted(reason))
                    if reason.starts_with("can not run the program otty-no-such-agent")
            ),
            "the program is not found"
        );
    }

    #[test]
    fn the_working_folder_is_created_and_given() {
        let folder = TempDir::new("terminal-folder");
        let terminals = terminals(&folder);
        let command = agent(&folder, "exit 0");

        let started = terminals.start_terminal(&command, 80, 24);

        assert!(started.is_ok());
        assert!(folder.path().join("probe").is_dir());
        assert_eq!(terminals.working_folder(), folder.path().join("probe"));
    }

    #[test]
    fn a_hidden_terminal_shows_its_screen_and_takes_keys() {
        let folder = TempDir::new("plugin-terminal");
        let terminals = terminals(&folder);
        let command = agent(
            &folder,
            "echo ready\nread line\necho \"got: $line\"\nexec sleep 30",
        );

        let mut terminal =
            terminals.start(&command, 80, 24).expect("a terminal");
        let ready = screen_showing(terminal.as_mut(), "ready");
        let sent = terminal.send_keys("/usage\r");
        let answered = screen_showing(terminal.as_mut(), "got: /usage");
        terminal.stop();

        assert!(ready.contains("ready"), "{ready}");
        assert_eq!(sent, Ok(()));
        assert!(answered.contains("got: /usage"), "{answered}");
    }
}
