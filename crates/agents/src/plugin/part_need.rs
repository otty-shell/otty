//! What a plugin part asks the user to do, from the words of the contract
//! (spec 2026-11-19-agent-plugins, issue 20), and the commands a part
//! returns for a terminal tab the user sees, started the way the plugin
//! starts its programs (issue 32).

use otty_plugin_host::agents::agent::{
    Command as PartCommand, KeyAsk as PartKeyAsk, Need,
    NeedAction as PartAction,
};
use otty_plugin_manifest::is_plugin_page;
use otty_plugin_process::CalledPart;
use otty_plugin_types::PluginPart;

use crate::command::AgentCommand;
use crate::launch_error::LaunchError;
use crate::part_need::{KeyAsk, PartNeed, PartNeedAction};

/// The need `need` that `part` gave, `None` when OTTY can not show it: a
/// page to open that is not an `https` page, or a key to ask for with no
/// slot, as OTTY keeps no key of an account of its own (spec 2026-11-23,
/// Decision 10). The page of a key to ask for that is not an `https` page
/// is left out.
pub(crate) fn part_need(part: &PluginPart, need: &Need) -> Option<PartNeed> {
    let action = match &need.action {
        PartAction::Run(command) => PartNeedAction::Run(agent_command(command)),
        _ => shown_action(&need.action)?,
    };

    Some(shown_need(part, need, action))
}

/// The need `need` that `part` gave, as [`part_need`] makes it, with its
/// command to run started the way the plugin starts its programs, by the
/// full path a program was found at (issue 32). While the plugin process
/// can not be reached a need to run a command is left out; it shows again
/// at the next read, once the process answers.
pub(crate) fn called_part_need(
    part: &CalledPart,
    need: &Need,
) -> Option<PartNeed> {
    let shown = part_need(part.named(), need)?;
    let PartAction::Run(command) = &need.action else {
        return Some(shown);
    };

    let command = command_to_start(part, command).ok()?;
    Some(shown_need(part.named(), need, PartNeedAction::Run(command)))
}

/// The command `command` that `part` returned, as the app runs it: its
/// program started the way the plugin starts its programs, by the full
/// path it was found at (issue 32). A plugin has full access (ADR 0002),
/// so OTTY runs the command as the part gave it. While the plugin process
/// can not be reached nothing starts, and the error says so.
pub(crate) fn command_to_start(
    part: &CalledPart,
    command: &PartCommand,
) -> Result<AgentCommand, LaunchError> {
    let Some(program) = part.plugin().program_for_tab(&command.program) else {
        return Err(LaunchError::Unreachable(part.named().clone()));
    };

    Ok(agent_command(command).with_program(program))
}

/// A part's command as the app runs it.
pub(crate) fn agent_command(command: &PartCommand) -> AgentCommand {
    let mut agent_command = AgentCommand::new(command.program.as_str());
    for arg in &command.args {
        agent_command = agent_command.with_arg(arg.as_str());
    }
    for (name, value) in &command.env {
        agent_command = agent_command.with_env(name.as_str(), value.as_str());
    }

    agent_command
}

/// What the button of a need does, for an action that runs no command;
/// `None` for one OTTY can not show.
fn shown_action(action: &PartAction) -> Option<PartNeedAction> {
    match action {
        PartAction::AskKey(ask) => Some(PartNeedAction::AskKey(key_ask(ask)?)),
        PartAction::OpenPage(page) if is_plugin_page(page) => {
            Some(PartNeedAction::OpenPage(page.clone()))
        },
        PartAction::CopyReport(report) => {
            Some(PartNeedAction::CopyReport(report.clone()))
        },
        _ => None,
    }
}

/// The need of `part` with the texts of `need` and its `action`.
fn shown_need(
    part: &PluginPart,
    need: &Need,
    action: PartNeedAction,
) -> PartNeed {
    PartNeed::new(
        part.clone(),
        need.id.as_str(),
        need.title.as_str(),
        need.text.as_str(),
        action,
    )
}

/// The ask a part gave; `None` for one with no slot.
fn key_ask(ask: &PartKeyAsk) -> Option<KeyAsk> {
    let slot = ask.slot.as_deref()?;

    let asked = KeyAsk::new(slot, &ask.label, &ask.hint)
        .with_prefix_and_page(ask.prefix.clone(), ask.page.clone());
    Some(asked)
}

#[cfg(test)]
mod tests {
    use otty_plugin_manifest::PartRef;

    use super::*;
    use crate::plugin::testing::TemplateHome;

    fn part() -> PluginPart {
        PluginPart::new("example", "Example", "0.1.0", "", "example-agent")
    }

    fn need(action: PartAction) -> Need {
        Need {
            id: "not-logged-in".to_string(),
            title: "Needs login".to_string(),
            text: "Nobody is logged in.".to_string(),
            action,
        }
    }

    #[test]
    fn a_run_need_keeps_its_command_and_texts() {
        let command = PartCommand {
            program: "example-agent".to_string(),
            args: vec!["login".to_string()],
            env: vec![("EXAMPLE_HOME".to_string(), "/work".to_string())],
        };

        let shown =
            part_need(&part(), &need(PartAction::Run(command))).expect("shown");

        assert_eq!(shown.title(), "Needs login");
        assert_eq!(shown.text(), "Nobody is logged in.");
        assert_eq!(
            shown.action(),
            &PartNeedAction::Run(
                AgentCommand::new("example-agent")
                    .with_arg("login")
                    .with_env("EXAMPLE_HOME", "/work")
            )
        );
    }

    /// Issue 02 of spec 2026-11-27-plugins-on-trust: the command of a
    /// part's need runs as the part gave it, with any program, arguments
    /// and variables.
    #[test]
    fn a_run_need_runs_the_command_the_part_gave() {
        let home = TemplateHome::new();
        let part =
            CalledPart::new(home.plugin(), PartRef::provider("example-cloud"));
        let run = need(PartAction::Run(PartCommand {
            program: "sh".to_string(),
            args: vec!["-c".to_string(), "true".to_string()],
            env: vec![("LD_PRELOAD".to_string(), "/w".to_string())],
        }));

        let shown = called_part_need(&part, &run);

        assert_eq!(
            shown.map(|need| need.action().clone()),
            Some(PartNeedAction::Run(
                AgentCommand::new("sh")
                    .with_arg("-c")
                    .with_arg("true")
                    .with_env("LD_PRELOAD", "/w")
            ))
        );
    }

    /// Spec issue 20: `open-page` is `https` only; issue 06 of spec
    /// 2026-11-25-agents-review: with a host, read as the browser reads it.
    #[test]
    fn a_page_that_is_not_https_is_not_shown() {
        let refused = [
            "http://example.com",
            "file:///etc/passwd",
            "smb://server/share",
            "vscode://file/home/user/x",
            "-aCalculator",
            "https://",
            "https://:443/keys",
        ];
        let good = need(PartAction::OpenPage("https://example.com".into()));

        for page in refused {
            let shown =
                part_need(&part(), &need(PartAction::OpenPage(page.into())));

            assert_eq!(shown, None, "{page}");
        }
        assert!(part_need(&part(), &good).is_some());
    }

    #[test]
    fn the_page_of_a_key_to_ask_for_is_https_only() {
        let ask = |page: &str| {
            need(PartAction::AskKey(PartKeyAsk {
                slot: Some("admin".to_string()),
                label: "Admin key".to_string(),
                hint: "Reads the bill.".to_string(),
                prefix: Some("ex-admin-".to_string()),
                page: Some(page.to_string()),
            }))
        };

        let good = part_need(&part(), &ask("https://example.com/k"));
        let bad = part_need(&part(), &ask("javascript:alert(1)"));
        let no_host = part_need(&part(), &ask("https://:443/keys"));

        let Some(PartNeedAction::AskKey(good)) =
            good.map(|need| need.action().clone())
        else {
            panic!("a key to ask for");
        };
        let Some(PartNeedAction::AskKey(bad)) =
            bad.map(|need| need.action().clone())
        else {
            panic!("a key to ask for");
        };
        assert_eq!(good.page(), Some("https://example.com/k"));
        assert_eq!(good.prefix(), Some("ex-admin-"));
        assert_eq!(bad.page(), None);
        let Some(PartNeedAction::AskKey(no_host)) =
            no_host.map(|need| need.action().clone())
        else {
            panic!("a key to ask for");
        };
        assert_eq!(no_host.page(), None);
    }

    /// Spec 2026-11-23, Decision 10: OTTY keeps no key of an account of
    /// its own, so a key asked for with no slot is not shown; one with a
    /// slot is kept under it.
    #[test]
    fn a_key_asked_for_with_no_slot_is_not_shown() {
        let ask = |slot: Option<&str>| {
            need(PartAction::AskKey(PartKeyAsk {
                slot: slot.map(str::to_string),
                label: "API key".to_string(),
                hint: "Replaces the refused key.".to_string(),
                prefix: None,
                page: None,
            }))
        };

        let own = part_need(&part(), &ask(None));
        let admin = part_need(&part(), &ask(Some("admin"))).expect("shown");

        let PartNeedAction::AskKey(admin) = admin.action() else {
            panic!("a key to ask for");
        };
        assert_eq!(own, None);
        assert_eq!(
            admin,
            &KeyAsk::new("admin", "API key", "Replaces the refused key.")
        );
    }
}
