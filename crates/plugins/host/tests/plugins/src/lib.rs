//! The test plugins of `otty-plugin-host`. Each build turns on one
//! feature and gives one component; `scripts/build-test-plugins.sh`
//! builds them all and copies them to `tests/fixtures/`.
//!
//! Every one exports the agent contract through `otty-plugin-sdk`:
//! `minimal` only that, `misbehave` also calls that never end or grab
//! memory, `read-files` reads a file with the standard library, so it
//! imports `wasi:filesystem`, and `programs` also exports the provider
//! contract, whose parts read the usage of an account by running,
//! talking to or starting in a hidden terminal the program `stand-in`, or
//! answer one of the kinds of reading of the contract the account's name
//! names, such as `reading-partial`.

// A `ReadError` may hold a need, a record the contract can not box.
#![allow(clippy::result_large_err)]

use otty_plugin_sdk::agents::{
    Agent, Spend, Place, PlaceItem, Profile, ProfilePlace, ProfileStatus,
    ReadError, Session,
};
use otty_plugin_sdk::{Command, Need, NeedAction};

/// The test plugin.
struct Plugin;

impl Agent for Plugin {
    fn profiles(_agent: &str) -> Vec<ProfilePlace> {
        Vec::new()
    }

    /// Never logged in; the need runs the agent's login, in the language
    /// the host names.
    fn detect(_profile: &Profile) -> ProfileStatus {
        let title = match otty_plugin_sdk::env::language().as_str() {
            "ru" => "Нужен вход",
            _ => "Needs login",
        };

        ProfileStatus::NotLoggedIn(Need {
            id: "not-logged-in".to_string(),
            title: title.to_string(),
            text: "Log in to the test agent.".to_string(),
            action: NeedAction::Run(command()),
        })
    }

    fn version(_profile: &Profile) -> Option<String> {
        version()
    }

    fn session_places(_profile: &Profile) -> Vec<Place> {
        Vec::new()
    }

    fn read_sessions(
        _profile: &Profile,
        _item: &PlaceItem,
    ) -> Result<Vec<Session>, ReadError> {
        Err(ReadError::NotSupported)
    }

    fn spend_places(_profile: &Profile) -> Vec<Place> {
        Vec::new()
    }

    fn read_spend(
        _profile: &Profile,
        _item: &PlaceItem,
    ) -> Result<Spend, ReadError> {
        Err(ReadError::NotSupported)
    }

    fn launch(_profile: &Profile, _session: Option<&str>) -> Command {
        command()
    }
}

#[cfg(not(feature = "programs"))]
otty_plugin_sdk::export!(Plugin with agents::agent);

#[cfg(feature = "programs")]
otty_plugin_sdk::export!(Plugin with agents::agent, agents::provider);

#[cfg(feature = "misbehave")]
mod misbehave {
    use crate::Plugin;
    use crate::misbehave::exports::otty::test::misbehave::Guest;

    wit_bindgen::generate!({ path: "wit", world: "misbehave-plugin" });

    impl Guest for Plugin {
        fn spin() -> u64 {
            let mut turns: u64 = 0;
            loop {
                turns = std::hint::black_box(turns.wrapping_add(1));
                if std::hint::black_box(false) {
                    return turns;
                }
            }
        }

        fn hold(mib: u32) -> u64 {
            let bytes = mib as usize * 1024 * 1024;
            let mut held = vec![0_u8; bytes];
            for page in held.chunks_mut(4096) {
                page[0] = 1;
            }

            std::hint::black_box(&held).len() as u64
        }
    }

    export!(Plugin);
}

#[cfg(not(feature = "read-files"))]
fn version() -> Option<String> {
    eprintln!("the test plugin was asked its version");

    Some("1.0.0".to_string())
}

#[cfg(feature = "read-files")]
fn version() -> Option<String> {
    std::fs::read_to_string("/etc/hostname").ok()
}

#[cfg(feature = "programs")]
impl otty_plugin_sdk::agents::Provider for Plugin {
    /// The usage read the way the account's name says, such as `run`, in
    /// the first folder the account was found in: the tests choose the
    /// way with the account they pass.
    fn read_usage(
        _provider: &str,
        account: &otty_plugin_sdk::agents::Account,
        _given: &[otty_plugin_sdk::GivenKey],
    ) -> Result<otty_plugin_sdk::agents::AccountUsage, ReadError> {
        use otty_plugin_sdk::agents::LoginFolder;

        if let Some(reading) = reading(&account.name) {
            return reading;
        }

        let folder = account
            .found_in
            .first()
            .map(|folder| match folder {
                LoginFolder::Profile((_, folder))
                | LoginFolder::OwnLogin((_, folder)) => folder.clone(),
            })
            .unwrap_or_default();

        let plan = programs_plan(&folder, &account.name)?;

        Ok(otty_plugin_sdk::agents::AccountUsage {
            windows: Vec::new(),
            credits: None,
            extra_usage: None,
            left: None,
            key_limit: None,
            spent_this_month: None,
            plan: Some(plan),
            recorded_at_ms: None,
            missing: Vec::new(),
        })
    }
}

/// The kind of reading `way` names, as the provider contract has them
/// (spec 2026-11-16-agents-mode, Decision 19): a partial reading, one of
/// only missing parts, the genuine empty success, and a failed read.
/// `None` for a way that reads with `stand-in`.
#[cfg(feature = "programs")]
fn reading(
    way: &str,
) -> Option<Result<otty_plugin_sdk::agents::AccountUsage, ReadError>> {
    use otty_plugin_sdk::agents::{AccountUsage, LimitWindow, UsagePart};

    let window = |minutes: u32, model: Option<&str>, percent_used: f64| {
        LimitWindow {
            length_minutes: Some(minutes),
            model: model.map(String::from),
            percent_used,
            resets_at_ms: None,
            reset_text: None,
        }
    };
    let nothing = AccountUsage {
        windows: Vec::new(),
        credits: None,
        extra_usage: None,
        left: None,
        key_limit: None,
        spent_this_month: None,
        plan: None,
        recorded_at_ms: None,
        missing: Vec::new(),
    };

    let reading = match way {
        "reading-partial" => Ok(AccountUsage {
            windows: vec![
                LimitWindow {
                    reset_text: Some("Resets 5pm".to_string()),
                    ..window(300, None, 0.0)
                },
                window(1440, None, 20.0),
                window(10080, None, 30.0),
                window(10080, Some("Opus"), 40.0),
                window(10080, Some("Sonnet"), 50.0),
            ],
            missing: vec![
                UsagePart::ModelWindows(10080),
                UsagePart::ResetTimes,
                UsagePart::ExtraUsage,
            ],
            ..nothing
        }),
        "reading-missing-only" => Ok(AccountUsage {
            missing: vec![UsagePart::MoneyLeft, UsagePart::SpentThisMonth],
            ..nothing
        }),
        "reading-empty" => Ok(nothing),
        "reading-failed" => Err(ReadError::NeedsUser(Need {
            id: "log-in-again".to_string(),
            title: "Log in again".to_string(),
            text: "The provider refused the login.".to_string(),
            action: NeedAction::Run(command()),
        })),
        _ => return None,
    };
    Some(reading)
}

/// What `stand-in` answered in the profile in `folder`: its output for the
/// way `run`, its first line for `talk`, its screen after `/usage` and
/// the working folder of hidden terminals for `terminal`. The talk and
/// the terminal are kept, never dropped, so the host must stop them when
/// the call ends; the way `keep-talk` only starts a talk and keeps it.
#[cfg(feature = "programs")]
fn programs_plan(folder: &str, way: &str) -> Result<String, ReadError> {
    use std::cell::RefCell;

    use otty_plugin_sdk::programs::{self, Talk};
    use otty_plugin_sdk::terminal::HiddenTerminal;

    thread_local! {
        static KEPT_TALKS: RefCell<Vec<Talk>> = const { RefCell::new(Vec::new()) };
        static KEPT_TERMINALS: RefCell<Vec<HiddenTerminal>> =
            const { RefCell::new(Vec::new()) };
    }

    let env = vec![("STAND_IN_HOME".to_string(), folder.to_string())];
    let serve = ["serve", "--profile", "work"].map(String::from);

    let plan = match way {
        "run" => {
            let output = programs::run(
                "stand-in",
                &["--version".to_string()],
                &env,
                5000,
            )
            .map_err(ReadError::Host)?;
            String::from_utf8_lossy(&output.stdout).into_owned()
        },
        "talk" => {
            let talk = Talk::start("stand-in", &serve, &env)
                .map_err(ReadError::Host)?;
            talk.send_line("ping").map_err(ReadError::Host)?;
            let line = talk.next_line(1000).map_err(ReadError::Host)?;
            KEPT_TALKS.with_borrow_mut(|kept| kept.push(talk));
            line.unwrap_or_default()
        },
        "keep-talk" => {
            let talk = Talk::start("stand-in", &serve, &env)
                .map_err(ReadError::Host)?;
            KEPT_TALKS.with_borrow_mut(|kept| kept.push(talk));
            String::new()
        },
        "terminal" => {
            let terminal = HiddenTerminal::start(
                "stand-in",
                &["tui".to_string()],
                &env,
                100,
                40,
            )
            .map_err(ReadError::Host)?;
            terminal.send_keys("/usage\r").map_err(ReadError::Host)?;
            terminal.wait_for_change(1000).map_err(ReadError::Host)?;
            let screen = terminal.screen().map_err(ReadError::Host)?;
            let folders = otty_plugin_sdk::terminal::working_folders()
                .map_err(ReadError::Host)?;
            KEPT_TERMINALS.with_borrow_mut(|kept| kept.push(terminal));
            format!("{screen} in {}", folders.join(", "))
        },
        "used-talk" => {
            // A talk kept by an earlier call: its program was stopped.
            let line = KEPT_TALKS.with_borrow(|kept| {
                kept.first().map(|talk| talk.next_line(1000))
            });
            match line {
                Some(line) => {
                    line.map_err(ReadError::Host)?.unwrap_or_default()
                },
                None => String::new(),
            }
        },
        _ => "no program".to_string(),
    };

    Ok(plan)
}

fn command() -> Command {
    Command {
        program: "test-agent".to_string(),
        args: Vec::new(),
        env: Vec::new(),
    }
}
