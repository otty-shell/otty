//! `programs`: a program run once, and a program talked to line by line,
//! served to the called part by its [`CallPrograms`].
//!
//! [`CallPrograms`]: crate::call_programs::CallPrograms

use std::time::Duration;

use wasmtime::component::Resource;

use crate::call_programs::{RUN_TIME_CAP, TALK_TIME, TalkHandle};
use crate::calls::CallState;
use crate::operations::v1::otty::host::programs::{self, Output};
use crate::operations::{OperationError, table_error};

impl programs::Host for CallState {
    fn run(
        &mut self,
        program: String,
        args: Vec<String>,
        env: Vec<(String, String)>,
        timeout_ms: u32,
    ) -> Result<Output, OperationError> {
        let timeout = Duration::from_millis(u64::from(timeout_ms));

        let output = self.wait_up_to(timeout.min(RUN_TIME_CAP), |state| {
            state.programs_mut().run(&program, &args, &env, timeout)
        });

        let (status, stdout, stderr) = output?.into_parts();
        Ok(Output {
            status,
            stdout,
            stderr,
        })
    }
}

impl programs::HostTalk for CallState {
    fn start(
        &mut self,
        program: String,
        args: Vec<String>,
        env: Vec<(String, String)>,
    ) -> Result<Resource<TalkHandle>, OperationError> {
        let talk = self.wait_up_to(RUN_TIME_CAP, |state| {
            state.programs_mut().start_talk(&program, &args, &env)
        });

        self.keep_started(talk?, |state, talk| {
            state.programs_mut().drop_talk(talk);
        })
    }

    fn send_line(
        &mut self,
        talk: Resource<TalkHandle>,
        line: String,
    ) -> Result<(), OperationError> {
        let talk = self.talk_handle(&talk)?;

        self.programs_mut().send_line(talk, &line)
    }

    fn next_line(
        &mut self,
        talk: Resource<TalkHandle>,
        timeout_ms: u32,
    ) -> Result<Option<String>, OperationError> {
        let talk = self.talk_handle(&talk)?;
        let timeout = Duration::from_millis(u64::from(timeout_ms));

        self.wait_up_to(timeout.min(TALK_TIME), |state| {
            state.programs_mut().next_line(talk, timeout)
        })
    }

    fn drop(&mut self, talk: Resource<TalkHandle>) -> wasmtime::Result<()> {
        let talk = self.table().delete(talk)?;
        self.programs_mut().drop_talk(talk);

        Ok(())
    }
}

impl CallState {
    /// The talk the plugin's resource `talk` stands for.
    fn talk_handle(
        &mut self,
        talk: &Resource<TalkHandle>,
    ) -> Result<TalkHandle, OperationError> {
        Ok(*self.table().get(talk).map_err(table_error)?)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use otty_plugin_manifest::PartRef;

    use crate::engine::PluginEngine;
    use crate::programs::{
        LineOutput, MockRunningProgram, MockStartProgram, RunOutput,
    };
    use crate::testing::{
        TempDir, assert_same, load_programs_plugin, plan_of, read_by_way,
        reading_by_way,
    };

    /// The folder of the profile the account of the tests was found in.
    const FOLDER: &str = "/home/test-user/.test-agent";

    /// Issue 29: a provider part reads the usage of an account by
    /// running the agent's program.
    #[test]
    fn what_a_program_wrote_reaches_the_plugin() {
        let cache = TempDir::new();
        let mut starter = MockStartProgram::new();
        starter
            .expect_run()
            .withf(|command, _, _| {
                command.program() == "stand-in"
                    && command.args() == ["--version"]
                    && command.env()
                        == [("STAND_IN_HOME".to_string(), FOLDER.to_string())]
            })
            .times(1)
            .returning(|_, _, _| {
                Ok(RunOutput::new(Some(0), b"stand-in 1.2.3".to_vec(), vec![]))
            });
        let engine = PluginEngine::new(cache.path().to_path_buf())
            .expect("engine")
            .with_programs(Arc::new(starter));
        let plugin = load_programs_plugin(&engine);
        let mut batch = plugin
            .start_calls(&PartRef::provider("test-provider"))
            .expect("a listed part");

        let usage = read_by_way(&mut batch, FOLDER, "run");

        assert_same(plan_of(usage), Ok("stand-in 1.2.3".to_string()));
    }

    #[test]
    fn a_talk_the_plugin_keeps_ends_with_the_call() {
        let cache = TempDir::new();
        let stopped = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&stopped);
        let mut program = MockRunningProgram::new();
        program
            .expect_send_line()
            .withf(|line| line == "ping")
            .returning(|_| Ok(()));
        program
            .expect_next_line()
            .times(1)
            .returning(|_| LineOutput::Line("pong".to_string()));
        program
            .expect_stop()
            .times(1)
            .returning(move || stop.store(true, Ordering::SeqCst));
        let mut starter = MockStartProgram::new();
        starter
            .expect_start()
            .times(1)
            .return_once(move |_| Ok(Box::new(program)));
        let engine = PluginEngine::new(cache.path().to_path_buf())
            .expect("engine")
            .with_programs(Arc::new(starter));
        let plugin = load_programs_plugin(&engine);
        let mut batch = plugin
            .start_calls(&PartRef::provider("test-provider"))
            .expect("a listed part");

        let talked = read_by_way(&mut batch, FOLDER, "talk");
        let stopped_with_the_call = stopped.load(Ordering::SeqCst);
        let used_later = read_by_way(
            &mut batch,
            "/home/test-user/.test-agent-work",
            "used-talk",
        );

        assert_same(plan_of(talked), Ok("pong".to_string()));
        assert!(stopped_with_the_call);
        assert_same(
            plan_of(used_later),
            Err(
                "ReadError::Host(HostError::Failed(\"the talk ended with the \
                 call that started it\"))"
                    .to_string(),
            ),
        );
    }

    /// Each reading runs its program anew: OTTY keeps no answer of an
    /// earlier one. A reading the host gave a starter is refused nothing.
    #[test]
    fn each_reading_runs_its_program_and_is_refused_nothing() {
        let cache = TempDir::new();
        let mut starter = MockStartProgram::new();
        starter.expect_run().times(2).returning(|command, _, _| {
            let folder = command.env()[0].1.clone();
            Ok(RunOutput::new(Some(0), folder.into_bytes(), Vec::new()))
        });
        let engine = PluginEngine::new(cache.path().to_path_buf())
            .expect("engine")
            .with_programs(Arc::new(starter));
        let plugin = load_programs_plugin(&engine);
        let read = |folder: &str, way: &str| {
            let mut batch = plugin
                .start_calls(&PartRef::provider("test-provider"))
                .expect("a listed part");
            let reading = reading_by_way(&mut batch, folder, way);

            (
                reading.was_start_refused(),
                plan_of(reading.into_answer()).ok(),
            )
        };
        let work = "/home/test-user/.test-agent-work";
        let quick = "/home/test-user/.test-agent-quick";

        let first = read(work, "run");
        let second = read(work, "run");
        let no_program = read(quick, "none");

        assert_eq!(first, (false, Some(work.to_string())));
        assert_eq!(second, first);
        assert_eq!(no_program, (false, Some("no program".to_string())));
    }
}
