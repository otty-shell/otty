//! The hidden terminals of the running call: programs a part starts in a
//! terminal nobody sees to read their screen. Each is kept to 60 s, and
//! stopped when the call that started it ends (spec "Host operations").

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::agents::program_paths::ProgramPaths;
use crate::call_programs::{
    RUNNING_CAP, command_of, free_slot, operation_error,
};
use crate::operations::OperationError;
use crate::programs::ProgramError;
use crate::terminal::{RunningTerminal, ScreenOutput, StartTerminal};

/// The longest a hidden terminal may run, from its start.
pub(crate) const TERMINAL_TIME: Duration = Duration::from_secs(60);
/// The widest hidden terminal, in columns.
const MAX_COLS: u16 = 500;
/// The tallest hidden terminal, in rows.
const MAX_ROWS: u16 = 200;

/// The host side of a `hidden-terminal` resource: which terminal of which
/// call of the batch. A handle kept past its call finds nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalHandle {
    call: u64,
    slot: usize,
}

/// The hidden terminals of the running call of one batch.
pub(crate) struct CallTerminals {
    starter: Option<Arc<dyn StartTerminal>>,
    paths: Arc<ProgramPaths>,
    call: u64,
    terminals: Vec<Option<Terminal>>,
    has_started: bool,
}

impl CallTerminals {
    /// Whether the running call has started a hidden terminal.
    pub(crate) fn has_started(&self) -> bool {
        self.has_started
    }

    /// The hidden terminals of the calls of a part, started by `starter`,
    /// the programs found at a program place by their full path in
    /// `paths`; with no starter, every terminal is refused.
    pub(crate) fn new(
        starter: Option<Arc<dyn StartTerminal>>,
        paths: Arc<ProgramPaths>,
    ) -> Self {
        Self {
            starter,
            paths,
            call: 0,
            terminals: Vec::new(),
            has_started: false,
        }
    }

    /// A call begins: nothing has started in it yet.
    pub(crate) fn start_call(&mut self) {
        self.has_started = false;
    }

    /// The call ended: every terminal it started is stopped, and the
    /// handles it gave find nothing any more.
    pub(crate) fn end_call(&mut self) {
        self.stop_all();
        self.call += 1;
    }

    /// Starts `program` with `args` and the variables `env` in a hidden
    /// terminal of `cols` by `rows`, for at most 60 s.
    pub(crate) fn start(
        &mut self,
        program: &str,
        args: &[String],
        env: &[(String, String)],
        cols: u16,
        rows: u16,
    ) -> Result<TerminalHandle, OperationError> {
        let command = command_of(&self.paths, program, args, env);
        if !(1..=MAX_COLS).contains(&cols) || !(1..=MAX_ROWS).contains(&rows) {
            return Err(OperationError::TooBig(format!(
                "a hidden terminal is 1 to {MAX_COLS} columns by 1 to \
                 {MAX_ROWS} rows, not {cols} by {rows}"
            )));
        }
        if self.terminals.iter().flatten().count() >= RUNNING_CAP {
            return Err(OperationError::Failed(format!(
                "a call may keep at most {RUNNING_CAP} hidden terminals at \
                 once"
            )));
        }
        let starter = self.starter.clone().ok_or_else(no_starter)?;

        self.has_started = true;
        let running = starter
            .start(&command, cols, rows)
            .map_err(|error| operation_error(program, &error))?;

        let terminal = Terminal {
            name: program.to_string(),
            program: running,
            screen: String::new(),
            deadline: Instant::now() + TERMINAL_TIME,
        };
        let slot = free_slot(&mut self.terminals);
        self.terminals[slot] = Some(terminal);

        Ok(TerminalHandle {
            call: self.call,
            slot,
        })
    }

    /// The working folder every hidden terminal starts in: as the app
    /// names it and, when links lead elsewhere, as the system resolves
    /// it.
    pub(crate) fn working_folders(
        &self,
    ) -> Result<Vec<String>, OperationError> {
        let starter = self.starter.as_ref().ok_or_else(no_starter)?;

        let folder = starter.working_folder();
        let mut folders = vec![folder.display().to_string()];
        if let Ok(real) = std::fs::canonicalize(&folder)
            && real != folder
        {
            folders.push(real.display().to_string());
        }

        Ok(folders)
    }

    /// Types `keys` into the program of `terminal`.
    pub(crate) fn send_keys(
        &mut self,
        terminal: TerminalHandle,
        keys: &str,
    ) -> Result<(), OperationError> {
        self.expire_past(terminal, Instant::now())?;

        let terminal = self.terminal(terminal)?;
        terminal
            .program
            .send_keys(keys)
            .map_err(|error| operation_error(&terminal.name, &error))
    }

    /// The visible text of the screen of `terminal`, as it was when it
    /// last changed; empty before the first change.
    pub(crate) fn screen(
        &mut self,
        terminal: TerminalHandle,
    ) -> Result<String, OperationError> {
        let terminal = self.terminal(terminal)?;

        Ok(terminal.screen.clone())
    }

    /// Whether the screen of `terminal` changed within `timeout` and the
    /// rest of the terminal's 60 s. A program that ended fails, so a
    /// plugin does not wait for a screen that never comes; its last screen
    /// stays readable.
    pub(crate) fn wait_for_change(
        &mut self,
        terminal: TerminalHandle,
        timeout: Duration,
    ) -> Result<bool, OperationError> {
        let now = Instant::now();
        self.expire_past(terminal, now)?;

        let terminal = self.terminal(terminal)?;
        let until = (now + timeout).min(terminal.deadline);
        match terminal.program.next_screen(until) {
            ScreenOutput::Screen(screen) => {
                terminal.screen = screen;
                Ok(true)
            },
            ScreenOutput::Unchanged => Ok(false),
            ScreenOutput::Ended => {
                Err(operation_error(&terminal.name, &ProgramError::Ended))
            },
        }
    }

    /// The plugin dropped `terminal`: its program is stopped.
    pub(crate) fn drop_terminal(&mut self, terminal: TerminalHandle) {
        if terminal.call != self.call {
            return;
        }

        let running =
            self.terminals.get_mut(terminal.slot).and_then(Option::take);
        if let Some(mut running) = running {
            running.program.stop();
        }
    }

    /// The running terminal of `handle`, if its call still runs.
    fn terminal(
        &mut self,
        handle: TerminalHandle,
    ) -> Result<&mut Terminal, OperationError> {
        let terminal = (handle.call == self.call)
            .then(|| self.terminals.get_mut(handle.slot))
            .flatten()
            .and_then(Option::as_mut);

        terminal.ok_or_else(|| {
            OperationError::Failed(
                "the hidden terminal ended with the call that started it"
                    .to_string(),
            )
        })
    }

    /// Stops the terminal of `handle` once its 60 s have passed at `now`.
    fn expire_past(
        &mut self,
        handle: TerminalHandle,
        now: Instant,
    ) -> Result<(), OperationError> {
        let terminal = self.terminal(handle)?;
        if now < terminal.deadline {
            return Ok(());
        }

        let name = terminal.name.clone();
        self.drop_terminal(handle);

        Err(OperationError::TimedOut(format!(
            "the hidden terminal of {name} ran past {} s and was stopped",
            TERMINAL_TIME.as_secs()
        )))
    }

    fn stop_all(&mut self) {
        for mut terminal in self.terminals.drain(..).flatten() {
            terminal.program.stop();
        }
    }
}

impl Drop for CallTerminals {
    fn drop(&mut self) {
        self.stop_all();
    }
}

/// A program the running call started in a hidden terminal, and the
/// screen it showed last.
struct Terminal {
    name: String,
    program: Box<dyn RunningTerminal>,
    screen: String,
    deadline: Instant,
}

/// What a part that asks for a hidden terminal gets when the app gave the
/// host none.
fn no_starter() -> OperationError {
    OperationError::Failed(
        "this OTTY starts no hidden terminals for plugins".to_string(),
    )
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Mutex;

    use super::*;
    use crate::terminal::{MockRunningTerminal, MockStartTerminal};
    use crate::testing::{TempDir, assert_same, strings};

    fn terminals(starter: MockStartTerminal) -> CallTerminals {
        CallTerminals::new(
            Some(Arc::new(starter)),
            Arc::new(ProgramPaths::default()),
        )
    }

    /// Issue 32: a provider part starts the agent with the command of the
    /// profile it was told of, which names the full path OTTY found the
    /// agent's program at.
    #[test]
    fn a_program_found_at_a_place_starts_by_its_full_path() {
        const FOUND: &str = "/home/test-user/.stand-in/bin/stand-in";
        let paths = Arc::new(ProgramPaths::default());
        paths.set("stand-in", Some(PathBuf::from(FOUND)));
        let mut terminal = MockRunningTerminal::new();
        terminal.expect_stop().return_const(());
        let mut starter = MockStartTerminal::new();
        starter
            .expect_start()
            .withf(|command, _, _| command.program() == FOUND)
            .times(1)
            .return_once(move |_, _, _| Ok(Box::new(terminal)));
        let mut terminals = CallTerminals::new(Some(Arc::new(starter)), paths);

        let by_path = terminals.start(FOUND, &strings(&["tui"]), &[], 100, 40);

        assert!(by_path.is_ok(), "{by_path:?}");
    }

    /// A starter of one terminal that shows `screens` one after the other
    /// and is stopped once.
    fn showing(screens: &[&str]) -> MockStartTerminal {
        let screens = Mutex::new(strings(screens).into_iter());
        let mut terminal = MockRunningTerminal::new();
        terminal.expect_send_keys().returning(|_| Ok(()));
        terminal.expect_next_screen().returning(move |_| {
            let mut screens = screens.lock().expect("screens");
            screens
                .next()
                .map_or(ScreenOutput::Unchanged, ScreenOutput::Screen)
        });
        terminal.expect_stop().times(1).return_const(());

        let mut starter = MockStartTerminal::new();
        starter
            .expect_start()
            .withf(|command, cols, rows| {
                command.program() == "stand-in"
                    && command.args() == ["tui"]
                    && (*cols, *rows) == (100, 40)
            })
            .times(1)
            .return_once(move |_, _, _| Ok(Box::new(terminal)));
        starter
    }

    #[test]
    fn the_screen_text_reaches_the_plugin_after_each_change() {
        let mut terminals = terminals(showing(&["Loading", "Usage 29%"]));

        let terminal = terminals
            .start("stand-in", &strings(&["tui"]), &[], 100, 40)
            .expect("a terminal");
        let before = terminals.screen(terminal);
        let sent = terminals.send_keys(terminal, "/usage\r");
        let first = terminals.wait_for_change(terminal, Duration::from_secs(1));
        let loading = terminals.screen(terminal);
        let second =
            terminals.wait_for_change(terminal, Duration::from_secs(1));
        let usage = terminals.screen(terminal);
        let still = terminals.wait_for_change(terminal, Duration::from_secs(1));
        terminals.end_call();

        assert_same(before, Ok(String::new()));
        assert_same(sent, Ok(()));
        assert_same((first, second, still), (Ok(true), Ok(true), Ok(false)));
        assert_same(loading, Ok("Loading".to_string()));
        assert_same(usage, Ok("Usage 29%".to_string()));
        assert!(terminals.has_started());
    }

    #[test]
    fn a_terminal_of_no_size_or_a_huge_one_is_refused() {
        let mut starter = MockStartTerminal::new();
        starter.expect_start().never();
        let mut terminals = terminals(starter);
        let args = strings(&["tui"]);

        let empty = terminals.start("stand-in", &args, &[], 0, 40);
        let huge = terminals.start("stand-in", &args, &[], 100, u16::MAX);

        assert!(matches!(empty, Err(OperationError::TooBig(_))));
        assert!(matches!(huge, Err(OperationError::TooBig(_))));
    }

    #[test]
    fn a_terminal_ends_with_the_call() {
        let mut terminals = terminals(showing(&[]));
        terminals.start_call();
        let terminal = terminals
            .start("stand-in", &strings(&["tui"]), &[], 100, 40)
            .expect("a terminal");

        terminals.end_call();
        terminals.start_call();

        assert!(!terminals.has_started());
        assert_same(
            terminals.screen(terminal),
            Err(OperationError::Failed(
                "the hidden terminal ended with the call that started it"
                    .to_string(),
            )),
        );
    }

    #[test]
    fn a_wait_keeps_to_the_terminals_sixty_seconds() {
        let untils = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&untils);
        let mut terminal = MockRunningTerminal::new();
        terminal.expect_next_screen().returning(move |until| {
            seen.lock().expect("untils").push(until);
            ScreenOutput::Unchanged
        });
        terminal.expect_stop().times(1).return_const(());
        let mut starter = MockStartTerminal::new();
        starter
            .expect_start()
            .return_once(move |_, _, _| Ok(Box::new(terminal)));
        let mut terminals = terminals(starter);
        let started = Instant::now();

        let handle = terminals
            .start("stand-in", &strings(&["tui"]), &[], 100, 40)
            .expect("a terminal");
        let changed =
            terminals.wait_for_change(handle, Duration::from_secs(600));
        drop(terminals);

        let untils = untils.lock().expect("untils");
        assert_same(changed, Ok(false));
        assert!(untils[0] <= started + TERMINAL_TIME + Duration::from_secs(1));
        assert!(untils[0] > started + Duration::from_secs(59));
    }

    #[test]
    fn a_program_that_ended_fails_the_wait_and_keeps_its_last_screen() {
        let mut terminal = MockRunningTerminal::new();
        let mut outputs =
            vec![ScreenOutput::Ended, ScreenOutput::Screen("bye".to_string())];
        terminal
            .expect_next_screen()
            .returning(move |_| outputs.pop().unwrap_or(ScreenOutput::Ended));
        terminal.expect_stop().times(1).return_const(());
        let mut starter = MockStartTerminal::new();
        starter
            .expect_start()
            .return_once(move |_, _, _| Ok(Box::new(terminal)));
        let mut terminals = terminals(starter);

        let handle = terminals
            .start("stand-in", &strings(&["tui"]), &[], 100, 40)
            .expect("a terminal");
        let changed = terminals.wait_for_change(handle, Duration::from_secs(1));
        let ended = terminals.wait_for_change(handle, Duration::from_secs(1));
        let last = terminals.screen(handle);
        terminals.end_call();

        assert_same(changed, Ok(true));
        assert_same(
            ended,
            Err(OperationError::Failed("stand-in: it has ended".to_string())),
        );
        assert_same(last, Ok("bye".to_string()));
    }

    #[test]
    fn a_dropped_terminal_stops_its_program_at_once() {
        let mut terminals = terminals(showing(&[]));

        let terminal = terminals
            .start("stand-in", &strings(&["tui"]), &[], 100, 40)
            .expect("a terminal");
        terminals.drop_terminal(terminal);

        assert!(terminals.send_keys(terminal, "x").is_err());
    }

    /// Issue 13: a program names its records after the folder it ran in,
    /// so the part learns that folder, also as the system resolves it.
    #[cfg(unix)]
    #[test]
    fn the_working_folder_reaches_the_part() {
        let temp = TempDir::new();
        let real = temp.path().join("real-probe");
        std::fs::create_dir_all(&real).expect("the folder");
        let link = temp.path().join("agent-probe");
        std::os::unix::fs::symlink(&real, &link).expect("the link");
        let missing = temp.path().join("not-made-yet");
        let mut starter = MockStartTerminal::new();
        let mut folders = vec![missing.clone(), link.clone()].into_iter();
        starter
            .expect_working_folder()
            .times(2)
            .returning(move || folders.next().expect("a folder"));
        let terminals = terminals(starter);

        let not_made = terminals.working_folders();
        let linked = terminals.working_folders();

        let real = real.canonicalize().expect("the real folder");
        assert_same(not_made, Ok(vec![missing.display().to_string()]));
        assert_same(
            linked,
            Ok(vec![link.display().to_string(), real.display().to_string()]),
        );
    }

    #[test]
    fn no_starter_starts_no_terminal() {
        let mut terminals =
            CallTerminals::new(None, Arc::new(ProgramPaths::default()));

        let terminal =
            terminals.start("stand-in", &strings(&["tui"]), &[], 100, 40);

        assert!(matches!(terminal, Err(OperationError::Failed(_))));
    }
}
