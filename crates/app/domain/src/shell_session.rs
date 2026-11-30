//! The name of the shell new terminal tabs start, and a command written as
//! one line for that shell, to show it and to copy it (Copy command, the
//! line of a need, Add account): every variable as `NAME='value'`, then the
//! program as it starts, by its full path when OTTY found it at one, and
//! every argument, each word quoted.
//!
//! fish reads `\'` and `\\` inside single quotes as escapes, so a line
//! for fish is quoted the fish way; every other shell gets POSIX quoting.
//!
//! The session itself (`ShellSession` and its launch options) is built from
//! the terminal widget's settings types, which come with iced, so it lives
//! in `otty-app-shell`.

use std::path::Path;

use otty_plugin_manifest::is_variable_name;

/// Why a command can not be written as a line: the name of one of its
/// variables is not `[A-Za-z_][A-Za-z0-9_]*`, so a shell would read the
/// line some other way.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the variable name {0:?} can not be written in a shell line")]
pub struct BadVariableName(String);

impl BadVariableName {
    /// The name that was refused.
    pub fn name(&self) -> &str {
        &self.0
    }
}

/// How the words of a line are quoted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Quoting {
    /// sh, bash, zsh and every other shell: inside single quotes nothing
    /// is changed; a single quote ends them, is added escaped and starts
    /// them again.
    Posix,
    /// fish: inside single quotes `\'` is a quote and `\\` a backslash.
    Fish,
}

/// Return the shell's name from its path, such as `zsh` for `/bin/zsh`.
///
/// # Examples
///
/// ```
/// use otty_app_domain::shell_session::shell_name;
///
/// assert_eq!(shell_name("/bin/zsh"), "zsh");
/// ```
pub fn shell_name(shell_path: &str) -> String {
    Path::new(shell_path)
        .file_name()
        .and_then(|name| name.to_str())
        .map(ToString::to_string)
        .unwrap_or_else(|| shell_path.to_string())
}

/// Return the command that runs `program` with `args` and the variables
/// `env` as one line for the user's shell at `shell`, such as
/// `/usr/bin/fish` or `/bin/zsh`: fish quoting for fish, POSIX quoting for
/// every other shell. A variable whose name is not a variable name is
/// refused.
///
/// # Example
///
/// ```
/// use otty_app_domain::shell_session::command_line;
///
/// let args = [String::from("it's")];
/// let env = [(
///     String::from("CODER_HOME"),
///     String::from("/home/user/.coder-work"),
/// )];
///
/// assert_eq!(
///     command_line("/bin/zsh", "coder", &args, &env),
///     Ok(String::from(
///         r"CODER_HOME='/home/user/.coder-work' 'coder' 'it'\''s'"
///     ))
/// );
/// assert_eq!(
///     command_line("/usr/bin/fish", "coder", &args, &env),
///     Ok(String::from(
///         r"CODER_HOME='/home/user/.coder-work' 'coder' 'it\'s'"
///     ))
/// );
/// ```
pub fn command_line(
    shell: &str,
    program: &str,
    args: &[String],
    env: &[(String, String)],
) -> Result<String, BadVariableName> {
    let quoting = if shell_name(shell) == "fish" {
        Quoting::Fish
    } else {
        Quoting::Posix
    };

    let mut words = Vec::new();
    for (name, value) in env {
        if !is_variable_name(name) {
            return Err(BadVariableName(name.clone()));
        }
        words.push(format!("{name}={}", quoted(value, quoting)));
    }
    let program_and_args =
        std::iter::once(program).chain(args.iter().map(String::as_str));
    for word in program_and_args {
        words.push(quoted(word, quoting));
    }

    Ok(words.join(" "))
}

/// `word` in single quotes, so the shell reads it as one word and changes
/// nothing in it.
fn quoted(word: &str, quoting: Quoting) -> String {
    let escaped = match quoting {
        Quoting::Posix => word.replace('\'', r"'\''"),
        Quoting::Fish => word.replace('\\', r"\\").replace('\'', r"\'"),
    };

    format!("'{escaped}'")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| word.to_string()).collect()
    }

    fn variable(name: &str, value: &str) -> Vec<(String, String)> {
        vec![(name.to_string(), value.to_string())]
    }

    /// The line of a command with a quote, a backslash, a space and `$`
    /// in its words, for the shell at `shell`.
    fn tricky_line(shell: &str) -> Result<String, BadVariableName> {
        command_line(
            shell,
            "/opt/coder/bin/coder",
            &words(&[r"a\' ; touch /tmp/p ; #", "two words $HOME"]),
            &variable("CODER_HOME", r"C:\it's"),
        )
    }

    #[test]
    fn given_shell_path_when_named_then_name_is_the_file_name() {
        assert_eq!(shell_name("/bin/sh"), "sh");
        assert_eq!(shell_name("/usr/bin/bash"), "bash");
    }

    #[test]
    fn given_bare_program_when_named_then_name_is_the_program() {
        assert_eq!(shell_name("fish"), "fish");
    }

    #[test]
    fn given_path_without_file_name_when_named_then_name_is_the_path() {
        assert_eq!(shell_name("/"), "/");
    }

    #[test]
    fn a_posix_line_quotes_every_word_and_variable() {
        let line = tricky_line("/bin/zsh");

        assert_eq!(
            line.as_deref(),
            Ok(
                r"CODER_HOME='C:\it'\''s' '/opt/coder/bin/coder' 'a\'\'' ; touch /tmp/p ; #' 'two words $HOME'"
            )
        );
        assert_eq!(
            command_line("/bin/sh", "coder", &[], &[]).as_deref(),
            Ok("'coder'")
        );
    }

    /// fish reads `\'` inside single quotes as a quote, so the quote and
    /// the backslash are escaped the fish way and the argument stays one
    /// word.
    #[test]
    fn a_fish_line_escapes_quotes_and_backslashes() {
        let line = tricky_line("/usr/bin/fish");

        assert_eq!(
            line.as_deref(),
            Ok(
                r"CODER_HOME='C:\\it\'s' '/opt/coder/bin/coder' 'a\\\' ; touch /tmp/p ; #' 'two words $HOME'"
            )
        );
    }

    /// The other shells that are not POSIX get POSIX quoting too.
    #[test]
    fn a_shell_other_than_fish_gets_posix_quoting() {
        for shell in ["/usr/bin/nu", "bash", "/bin/tcsh", ""] {
            assert_eq!(
                command_line(shell, "it's", &[], &[]).as_deref(),
                Ok(r"'it'\''s'"),
                "{shell}"
            );
        }
    }

    #[test]
    fn a_bad_variable_name_is_refused() {
        for name in ["KEY; touch /tmp/p", "1KEY", "", "KÉY"] {
            let line =
                command_line("/bin/zsh", "coder", &[], &variable(name, "x"));

            assert_eq!(
                line.map_err(|refused| refused.name().to_string()),
                Err(name.to_string())
            );
        }
        assert!(
            command_line("/bin/zsh", "coder", &[], &variable("_KEY_2", "x"))
                .is_ok()
        );
    }

    /// A POSIX shell reads every word of the line back as it was.
    #[cfg(unix)]
    #[test]
    #[allow(
        clippy::disallowed_methods,
        reason = "the test runs the line in a real shell"
    )]
    fn sh_reads_the_posix_line_back_unchanged() {
        let args =
            words(&["%s|", r"a\' ; echo injected ; #", "two words $HOME"]);
        let line =
            command_line("/bin/sh", "printf", &args, &[]).expect("a line");

        let output = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(&line)
            .output()
            .expect("sh runs");

        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            r"a\' ; echo injected ; #|two words $HOME|"
        );
    }
}
