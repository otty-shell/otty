//! `terminal`: a program in a terminal nobody sees, served to the called
//! part by its [`CallTerminals`].
//!
//! [`CallTerminals`]: crate::call_terminals::CallTerminals

use std::time::Duration;

use wasmtime::component::Resource;

use crate::call_programs::RUN_TIME_CAP;
use crate::call_terminals::{TERMINAL_TIME, TerminalHandle};
use crate::calls::CallState;
use crate::operations::v1::otty::host::terminal;
use crate::operations::{OperationError, table_error};

impl terminal::Host for CallState {
    fn working_folders(&mut self) -> Result<Vec<String>, OperationError> {
        self.terminals_mut().working_folders()
    }
}

impl terminal::HostHiddenTerminal for CallState {
    fn start(
        &mut self,
        program: String,
        args: Vec<String>,
        env: Vec<(String, String)>,
        cols: u16,
        rows: u16,
    ) -> Result<Resource<TerminalHandle>, OperationError> {
        let terminal = self.wait_up_to(RUN_TIME_CAP, |state| {
            state
                .terminals_mut()
                .start(&program, &args, &env, cols, rows)
        });

        self.keep_started(terminal?, |state, terminal| {
            state.terminals_mut().drop_terminal(terminal);
        })
    }

    fn send_keys(
        &mut self,
        terminal: Resource<TerminalHandle>,
        keys: String,
    ) -> Result<(), OperationError> {
        let terminal = self.terminal_handle(&terminal)?;

        self.terminals_mut().send_keys(terminal, &keys)
    }

    fn screen(
        &mut self,
        terminal: Resource<TerminalHandle>,
    ) -> Result<String, OperationError> {
        let terminal = self.terminal_handle(&terminal)?;

        self.terminals_mut().screen(terminal)
    }

    fn wait_for_change(
        &mut self,
        terminal: Resource<TerminalHandle>,
        timeout_ms: u32,
    ) -> Result<bool, OperationError> {
        let terminal = self.terminal_handle(&terminal)?;
        let timeout = Duration::from_millis(u64::from(timeout_ms));

        self.wait_up_to(timeout.min(TERMINAL_TIME), |state| {
            state.terminals_mut().wait_for_change(terminal, timeout)
        })
    }

    fn drop(
        &mut self,
        terminal: Resource<TerminalHandle>,
    ) -> wasmtime::Result<()> {
        let terminal = self.table().delete(terminal)?;
        self.terminals_mut().drop_terminal(terminal);

        Ok(())
    }
}

impl CallState {
    /// The hidden terminal the plugin's resource `terminal` stands for.
    fn terminal_handle(
        &mut self,
        terminal: &Resource<TerminalHandle>,
    ) -> Result<TerminalHandle, OperationError> {
        Ok(*self.table().get(terminal).map_err(table_error)?)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use otty_plugin_manifest::PartRef;

    use crate::agents::agent::{HostError, ReadError};
    use crate::engine::PluginEngine;
    use crate::terminal::{
        MockRunningTerminal, MockStartTerminal, ScreenOutput,
    };
    use crate::testing::{
        TempDir, load_programs_plugin, plan_of, read_by_way, reading_by_way,
    };

    /// The folder of the profile the account of the tests was found in.
    const FOLDER: &str = "/home/test-user/.test-agent";

    /// Issue 29: a provider part reads the usage of an account from the
    /// screen of the agent's program in a hidden terminal.
    #[test]
    fn a_hidden_terminals_screen_text_and_folder_reach_the_plugin() {
        let cache = TempDir::new();
        let stopped = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&stopped);
        let mut terminal = MockRunningTerminal::new();
        terminal
            .expect_send_keys()
            .withf(|keys| keys == "/usage\r")
            .times(1)
            .returning(|_| Ok(()));
        terminal.expect_next_screen().times(1).returning(|_| {
            ScreenOutput::Screen("Current session 29% used".to_string())
        });
        terminal
            .expect_stop()
            .times(1)
            .returning(move || stop.store(true, Ordering::SeqCst));
        let mut starter = MockStartTerminal::new();
        starter
            .expect_working_folder()
            .return_const(PathBuf::from("/no/such/otty/agent-probe"));
        starter
            .expect_start()
            .withf(|command, cols, rows| {
                command.program() == "stand-in"
                    && command.args() == ["tui"]
                    && (*cols, *rows) == (100, 40)
            })
            .times(1)
            .return_once(move |_, _, _| Ok(Box::new(terminal)));
        let engine = PluginEngine::new(cache.path().to_path_buf())
            .expect("engine")
            .with_terminals(Arc::new(starter));
        let plugin = load_programs_plugin(&engine);
        let mut batch = plugin
            .start_calls(&PartRef::provider("test-provider"))
            .expect("a listed part");

        let usage = read_by_way(&mut batch, FOLDER, "terminal");

        assert_eq!(
            plan_of(usage).ok().as_deref(),
            Some("Current session 29% used in /no/such/otty/agent-probe")
        );
        assert!(stopped.load(Ordering::SeqCst), "stopped with the call");
    }

    /// Issue 13: while Agents mode is away a read starts no hidden
    /// terminal, and says the host refused it one, so the next read on
    /// screen starts it.
    #[test]
    fn a_batch_without_programs_starts_no_terminal_and_says_it_was_refused() {
        let cache = TempDir::new();
        let mut terminal = MockRunningTerminal::new();
        terminal.expect_send_keys().returning(|_| Ok(()));
        terminal.expect_next_screen().returning(|_| {
            ScreenOutput::Screen("Current session 29% used".to_string())
        });
        terminal.expect_stop().return_const(());
        let mut starter = MockStartTerminal::new();
        starter
            .expect_working_folder()
            .return_const(PathBuf::from("/no/such/otty/agent-probe"));
        starter
            .expect_start()
            .times(1)
            .return_once(move |_, _, _| Ok(Box::new(terminal)));
        let engine = PluginEngine::new(cache.path().to_path_buf())
            .expect("engine")
            .with_terminals(Arc::new(starter));
        let plugin = load_programs_plugin(&engine);
        let part = PartRef::provider("test-provider");

        let mut away = plugin
            .start_calls(&part)
            .expect("a listed part")
            .without_programs();
        let away = reading_by_way(&mut away, FOLDER, "terminal");
        let mut on_screen = plugin.start_calls(&part).expect("a listed part");
        let on_screen = reading_by_way(&mut on_screen, FOLDER, "terminal");

        assert!(
            matches!(
                away.answer(),
                Err(ReadError::Host(HostError::NotAllowed(_)))
            ),
            "{away:?}"
        );
        assert!(away.was_start_refused());
        assert!(on_screen.answer().is_ok(), "{on_screen:?}");
        assert!(!on_screen.was_start_refused());
    }
}
