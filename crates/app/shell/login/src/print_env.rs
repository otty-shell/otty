//! `otty --print-env`: OTTY's own binary prints its environment and ends.
//!
//! The user's login shell runs it after reading its start files, so what
//! it prints is the environment that shell gives its programs. The
//! variables go out as JSON, which keeps a value with line ends whole,
//! between two marks, so whatever the start files print before or after
//! is skipped.

use std::collections::BTreeMap;
use std::io::Write;

/// The argument that makes OTTY's binary print its environment and end,
/// with no window.
pub const PRINT_ENV_FLAG: &str = "--print-env";

/// The mark printed right before the JSON of the environment.
const START_MARK: &str = "<<otty-environment-start>>";
/// The mark printed right after the JSON of the environment.
const END_MARK: &str = "<<otty-environment-end>>";

/// Print this process's environment on standard output, as
/// [`marked_env`] writes it, and give the exit code of the process: 0, or
/// 1 when standard output can not be written. A variable whose name or
/// value is not UTF-8 is left out.
///
/// ```no_run
/// std::process::exit(otty_app_login_shell::print_env());
/// ```
pub fn print_env() -> i32 {
    let vars: BTreeMap<String, String> = std::env::vars_os()
        .filter_map(|(name, value)| {
            Some((name.into_string().ok()?, value.into_string().ok()?))
        })
        .collect();
    let text = marked_env(&vars);

    let mut output = std::io::stdout().lock();
    match output
        .write_all(text.as_bytes())
        .and_then(|()| output.flush())
    {
        Ok(()) => 0,
        Err(_) => 1,
    }
}

/// Return `vars` as `otty --print-env` prints them: JSON between two
/// marks, then a line end.
///
/// # Example
///
/// ```
/// use std::collections::BTreeMap;
///
/// let vars = BTreeMap::from([(String::from("EDITOR"), String::from("vi"))]);
///
/// let text = otty_app_login_shell::marked_env(&vars);
///
/// assert!(text.contains(r#"{"EDITOR":"vi"}"#));
/// ```
pub fn marked_env(vars: &BTreeMap<String, String>) -> String {
    let json = serde_json::to_string(vars).unwrap_or_else(|err| {
        log::warn!("the environment could not be written as JSON: {err}");
        String::from("{}")
    });

    format!("{START_MARK}{json}{END_MARK}\n")
}

/// The variables between the marks of `printed`, which may have any text
/// before and after them; `None` when a mark is missing or the text
/// between them is not the JSON of variables.
pub(crate) fn env_in_marks(printed: &[u8]) -> Option<BTreeMap<String, String>> {
    let printed = String::from_utf8_lossy(printed);
    let (_, after_start) = printed.split_once(START_MARK)?;
    let (json, _) = after_start.split_once(END_MARK)?;

    serde_json::from_str(json).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect()
    }

    #[test]
    fn the_variables_are_read_back_from_between_the_marks() {
        let given = vars(&[("PATH", "/usr/bin:/bin"), ("EDITOR", "vi")]);

        let read = env_in_marks(marked_env(&given).as_bytes());

        assert_eq!(read, Some(given));
    }

    /// The start files of an interactive shell may print a greeting
    /// before and a line after: only what is between the marks is read.
    #[test]
    fn the_noise_of_the_start_files_is_skipped() {
        let given = vars(&[("PATH", "/opt/bin")]);
        let printed =
            format!("Welcome back!\n{}Bye\n", marked_env(&given).trim_end());

        assert_eq!(env_in_marks(printed.as_bytes()), Some(given));
    }

    #[test]
    fn a_value_with_line_ends_stays_whole() {
        let given = vars(&[("PROMPT_TEXT", "one\ntwo\n"), ("Q", "it's \"x\"")]);

        let read = env_in_marks(marked_env(&given).as_bytes());

        assert_eq!(read, Some(given));
    }

    #[test]
    fn a_missing_mark_gives_nothing() {
        let printed = marked_env(&vars(&[("PATH", "/bin")]));
        let without_end = printed.replace(END_MARK, "");
        let without_start = printed.replace(START_MARK, "");

        assert_eq!(env_in_marks(without_end.as_bytes()), None);
        assert_eq!(env_in_marks(without_start.as_bytes()), None);
        assert_eq!(env_in_marks(b"zsh: command not found: otty"), None);
    }
}
