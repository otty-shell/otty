//! The commands a part may return for OTTY to start in a terminal tab the
//! user sees (issue 01 of spec 2026-11-25-agents-review): a new session, a
//! session to continue, a login. OTTY is a platform: any program and any
//! variable may be declared, and OTTY starts only what is.

use globset::Glob;

use crate::manifest::ManifestError;
use crate::manifest::raw::RawStart;
use crate::part::PartRef;
use crate::path_glob::is_variable_name;

/// One `starts` rule of a part: a program, the patterns of its arguments
/// and the variables the command may set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartRule {
    program: String,
    args: Vec<String>,
    env: Vec<String>,
}

impl StartRule {
    /// The program: the rule's own, or the part's `program` when the rule
    /// names none; a name the login shell finds, or a path.
    pub fn program(&self) -> &str {
        &self.program
    }

    /// One pattern per argument, as in a `run` rule: the text itself,
    /// where `*` stands for any one word.
    pub fn args(&self) -> &[String] {
        &self.args
    }

    /// The names of the variables the command may set; their values are
    /// the part's.
    pub fn env(&self) -> &[String] {
        &self.env
    }

    /// The rule `raw` of `part`, whose own program is `part_program`.
    fn of_raw(
        raw: &RawStart,
        part_program: Option<&str>,
        part: &PartRef,
    ) -> Result<Self, ManifestError> {
        let bad_part = |reason: String| ManifestError::BadPart {
            part: part.clone(),
            reason,
        };

        let Some(program) = raw.program.as_deref().or(part_program) else {
            return Err(bad_part(
                "has a `starts` rule with no program, and the part names no \
                 `program`"
                    .to_string(),
            ));
        };
        if program.trim().is_empty() {
            return Err(bad_part(
                "starts a program with no name in a tab".to_string(),
            ));
        }
        for arg in &raw.args {
            if Glob::new(arg).is_err() {
                return Err(bad_part(format!(
                    "starts `{program}` with the argument pattern `{arg}`, \
                     which is not valid"
                )));
            }
        }
        for name in &raw.env {
            if !is_variable_name(name) {
                return Err(bad_part(format!(
                    "lets `{program}` set `{name}`, which is not a variable \
                     name"
                )));
            }
        }

        Ok(Self {
            program: program.to_string(),
            args: raw.args.clone(),
            env: raw.env.clone(),
        })
    }
}

/// Why a command a part returned matches no `starts` rule of the part, in
/// plain words for the log and a report.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StartRefusal {
    /// No rule names this program.
    #[error("the manifest declares no command of the program `{0}`")]
    Program(String),
    /// Rules name this program, but none with these arguments.
    #[error("the manifest declares no command of `{0}` with these arguments")]
    Arguments(String),
    /// The rules with this program and these arguments do not list this
    /// variable.
    #[error("the manifest does not let this command set `{0}`")]
    Variable(String),
}

/// The `starts` rules `raw` of `part`, whose own program is
/// `part_program`.
pub(crate) fn start_rules(
    raw: &[RawStart],
    part_program: Option<&str>,
    part: &PartRef,
) -> Result<Vec<StartRule>, ManifestError> {
    raw.iter()
        .map(|rule| StartRule::of_raw(rule, part_program, part))
        .collect()
}

/// The command line of `program` with the argument patterns `args`, a
/// pattern `*` as `<any word>`, such as `claude --resume <any word>`.
pub(crate) fn start_line(program: &str, args: &[String]) -> String {
    let words = args.iter().map(|arg| match arg.as_str() {
        "*" => "<any word>",
        _ => arg.as_str(),
    });

    std::iter::once(program)
        .chain(words)
        .collect::<Vec<_>>()
        .join(" ")
}
