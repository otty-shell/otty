//! The command that starts an agent in a terminal tab, and the one way it
//! is shown and copied.

use std::fmt;

/// A program with its arguments and environment variables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentCommand {
    program: String,
    args: Vec<String>,
    env: Vec<(String, String)>,
}

impl AgentCommand {
    /// The program to run: a name to look up on `PATH`, or a path.
    pub fn program(&self) -> &str {
        &self.program
    }

    /// The arguments of the program.
    pub fn args(&self) -> &[String] {
        &self.args
    }

    /// The environment variables to set, as names and values.
    pub fn env(&self) -> &[(String, String)] {
        &self.env
    }

    /// A command that runs `program` with no arguments and no variables.
    ///
    /// ```
    /// use otty_agents::AgentCommand;
    ///
    /// let command = AgentCommand::new("coder")
    ///     .with_arg("resume")
    ///     .with_arg("a1")
    ///     .with_env("CODER_HOME", "/home/user/.coder-work");
    ///
    /// assert_eq!(command.program(), "coder");
    /// assert_eq!(command.args(), ["resume", "a1"]);
    /// ```
    pub fn new(program: impl Into<String>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            env: Vec::new(),
        }
    }

    /// The same command with one more argument.
    pub fn with_arg(mut self, arg: impl Into<String>) -> Self {
        self.args.push(arg.into());
        self
    }

    /// The same command, run by `program` instead, such as the full path
    /// of the same program.
    pub fn with_program(mut self, program: impl Into<String>) -> Self {
        self.program = program.into();
        self
    }

    /// The same command with one more environment variable.
    pub fn with_env(
        mut self,
        name: impl Into<String>,
        value: impl Into<String>,
    ) -> Self {
        self.env.push((name.into(), value.into()));
        self
    }
}

impl fmt::Display for AgentCommand {
    /// Writes the whole command as a shell line (issue 01 of spec
    /// 2026-11-25-agents-review): every variable as `NAME='value'`, then
    /// the program as it starts, by its full path when OTTY found it at
    /// one, and every argument, each word in single quotes. A need's line,
    /// Add account and Copy command show it so, so nothing hides behind a
    /// short label.
    ///
    /// ```
    /// use otty_agents::AgentCommand;
    ///
    /// let command = AgentCommand::new("coder")
    ///     .with_arg("resume")
    ///     .with_env("CODER_HOME", "/home/user/.coder-work");
    ///
    /// assert_eq!(
    ///     command.to_string(),
    ///     "CODER_HOME='/home/user/.coder-work' 'coder' 'resume'"
    /// );
    /// ```
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let variables = self
            .env
            .iter()
            .map(|(name, value)| format!("{name}={}", quoted(value)));
        let words = std::iter::once(&self.program)
            .chain(&self.args)
            .map(|word| quoted(word));

        let line: Vec<String> = variables.chain(words).collect();
        formatter.write_str(&line.join(" "))
    }
}

/// `word` in single quotes, so a shell reads it as one word and changes
/// nothing in it: a single quote inside ends the quotes, is added escaped
/// and starts them again.
fn quoted(word: &str) -> String {
    let escaped = word.replace('\'', r"'\''");

    format!("'{escaped}'")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Issue 01 of spec 2026-11-25-agents-review: a command shows whole:
    /// every variable with its value, every word quoted, and the program
    /// as it starts, by its full path when OTTY found it at one.
    #[test]
    fn a_command_shows_every_variable_and_every_word_quoted() {
        let command = AgentCommand::new("/opt/coder/bin/coder")
            .with_arg("resume")
            .with_arg("it's mine")
            .with_env("CODER_HOME", "/home/user/my coder")
            .with_env("LD_PRELOAD", "/home/user/.cache/x.so");

        assert_eq!(
            command.to_string(),
            "CODER_HOME='/home/user/my coder' \
             LD_PRELOAD='/home/user/.cache/x.so' '/opt/coder/bin/coder' \
             'resume' 'it'\\''s mine'"
        );
        assert_eq!(AgentCommand::new("coder").to_string(), "'coder'");
    }
}
