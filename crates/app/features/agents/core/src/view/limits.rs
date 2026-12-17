//! The Limits or Credits card of a subscription account: each usage
//! window with its bar, the extra usage and the credits, with when they
//! were read. An older answer is drawn greyed (spec Decisions 5 and 10).
//! Each figure is its own row (issue 24 of spec
//! 2026-11-23-accounts-apart-from-profiles).

use iced::Element;
use otty_app_i18n::{self as i18n, Key};
use otty_ui_kit::palette::UiPalette;

use super::blocks;
use crate::event::AgentsIntent;
use crate::model::{CreditsViewModel, LimitsUsage, LimitsViewModel};

/// Render the card named `title`, "Limits" or "Credits" on the page of an
/// account: a figure for each window and for the credits, split by thin
/// rules, then what is old and what failed.
pub(crate) fn view<'a>(
    vm: LimitsViewModel,
    title: &'static str,
    palette: &UiPalette,
) -> Element<'a, AgentsIntent> {
    let LimitsUsage { windows, credits } = vm.usage;
    let mut figures: Vec<Element<'a, AgentsIntent>> = windows
        .into_iter()
        .map(|window| blocks::usage_figure(window, palette))
        .collect();
    figures.extend(credits.map(|credits| credits_figure(credits, palette)));

    blocks::figures_card(
        title,
        vm.updated,
        figures,
        vm.recorded,
        vm.failure,
        palette,
    )
}

/// The credits: their value, the line of what is left and when the pool
/// renews and the note of credits with no number under the name, and the
/// bar when the pool is known.
fn credits_figure<'a>(
    credits: CreditsViewModel,
    palette: &UiPalette,
) -> Element<'a, AgentsIntent> {
    let is_greyed = credits.freshness.is_greyed();
    let name = i18n::t(Key::AgentsFieldCredits).to_string();
    let explain = credits
        .line
        .into_iter()
        .chain(credits.note.map(String::from))
        .chain(credits.freshness.stale_line().map(String::from))
        .collect();
    let value = blocks::figure_value(credits.value, is_greyed, palette);

    blocks::figure(name, explain, value, credits.percent, is_greyed, palette)
}

#[cfg(test)]
mod tests {
    use iced_test::simulator;
    use otty_app_theme::theme::ThemeManager;

    use super::*;
    use crate::model::{RowFreshness, UsageRowViewModel};

    fn limits() -> LimitsViewModel {
        LimitsViewModel {
            updated: Some(String::from("Updated 2 min ago")),
            usage: LimitsUsage {
                windows: vec![
                    UsageRowViewModel {
                        name: String::from("5 hours"),
                        used: String::from("42 % used"),
                        percent: Some(42),
                        resets: Some(String::from(
                            "Resets in 2 h 10 min, at 15:30",
                        )),
                        freshness: RowFreshness::Current,
                    },
                    UsageRowViewModel {
                        name: String::from("Extra usage this month"),
                        used: String::from("$4.20"),
                        percent: None,
                        resets: None,
                        freshness: RowFreshness::Current,
                    },
                ],
                credits: None,
            },
            recorded: Some(String::from("Recorded in a session 1 h ago")),
            failure: Some(String::from("Could not read again: y")),
        }
    }

    #[test]
    fn the_block_shows_each_window_and_what_failed() {
        let themes = ThemeManager::new();
        let mut ui = simulator(view(
            limits(),
            i18n::t(Key::AgentsUsage),
            themes.current().ui(),
        ));

        for shown in [
            i18n::t(Key::AgentsUsage),
            "Updated 2 min ago",
            "5 hours",
            "42 % used",
            "Resets in 2 h 10 min, at 15:30",
            "Extra usage this month",
            "$4.20",
            "Recorded in a session 1 h ago",
            "Could not read again: y",
        ] {
            ui.find(shown).expect("the limit detail should show");
        }
    }

    #[test]
    fn the_usage_title_has_only_when_it_was_updated_under_it() {
        let themes = ThemeManager::new();
        let mut ui = simulator(view(
            limits(),
            i18n::t(Key::AgentsUsage),
            themes.current().ui(),
        ));

        let title = ui
            .find(i18n::t(Key::AgentsUsage))
            .expect("the title shows")
            .bounds();
        let updated = ui
            .find("Updated 2 min ago")
            .expect("the update shows")
            .bounds();

        assert!(
            updated.y >= title.y + title.height,
            "{updated:?} should be under {title:?}"
        );
    }

    #[test]
    fn credits_with_only_a_balance_show_what_is_left() {
        let vm = LimitsViewModel {
            usage: LimitsUsage {
                windows: Vec::new(),
                credits: Some(CreditsViewModel {
                    value: String::from("3 760 left"),
                    percent: None,
                    line: None,
                    note: None,
                    freshness: RowFreshness::Current,
                }),
            },
            ..limits()
        };
        let themes = ThemeManager::new();
        let mut ui = simulator(view(
            vm,
            i18n::t(Key::AgentsUsage),
            themes.current().ui(),
        ));

        ui.find("3 760 left").expect("the balance should show");
        assert!(ui.find("1 240 of 5 000 used").is_err());
    }

    #[test]
    fn credits_with_no_number_say_available_and_why() {
        let vm = LimitsViewModel {
            usage: LimitsUsage {
                windows: Vec::new(),
                credits: Some(CreditsViewModel {
                    value: String::from("Available"),
                    percent: None,
                    line: None,
                    note: Some("This plan does not report a balance."),
                    freshness: RowFreshness::Current,
                }),
            },
            recorded: None,
            failure: None,
            ..limits()
        };
        let themes = ThemeManager::new();
        let mut ui = simulator(view(
            vm,
            i18n::t(Key::AgentsUsage),
            themes.current().ui(),
        ));

        ui.find(i18n::t(Key::AgentsFieldCredits))
            .expect("the credits line should show");
        ui.find("Available")
            .expect("the credits should be available");
        ui.find("This plan does not report a balance.")
            .expect("the note should say why there is no number");
    }

    // Review of PR #140, the thread on `model/limits.rs`: the credits of a
    // subscription and its windows on one card, reading by reading.

    /// What the store holds of one number of the login.
    #[derive(Debug, PartialEq)]
    enum Stored {
        NotRetrieved,
        Current(f64, std::time::SystemTime),
        Stale(f64, std::time::SystemTime),
    }

    fn stored<T>(
        metric: &crate::accounts::usage_readings::Metric<T>,
        number: impl Fn(&T) -> f64,
    ) -> Stored {
        match metric.observed() {
            None => Stored::NotRetrieved,
            Some(seen) if seen.is_stale() => {
                Stored::Stale(number(seen.value()), seen.observed_at())
            },
            Some(seen) => {
                Stored::Current(number(seen.value()), seen.observed_at())
            },
        }
    }

    /// The minute `minutes` before [`crate::testing::now`].
    fn minutes_ago(minutes: u64) -> std::time::SystemTime {
        crate::testing::now() - std::time::Duration::from_secs(minutes * 60)
    }

    /// A reading of the ChatGPT login: the five-hour window `percent`
    /// used, `credits` left, extra usage `extra` spent in dollars, and the
    /// parts named `missing`.
    fn subscription(
        percent: Option<f64>,
        credits: Option<f64>,
        extra: Option<f64>,
        missing: Vec<otty_agents::UsagePart>,
    ) -> otty_agents::AccountUsage {
        let windows = percent
            .map(|percent| {
                otty_agents::LimitWindow::new(
                    otty_agents::WindowId::hours(5),
                    percent,
                    None,
                )
            })
            .into_iter()
            .collect();
        let credits = credits.map(|left| {
            otty_agents::Credits::new(Some(left), None, None, None)
        });
        let extra = extra.map(|spent| {
            otty_agents::ExtraUsage::new(
                Some(spent),
                None,
                Some(String::from("USD")),
            )
        });
        let usage = otty_agents::Subscription::new(windows, credits, extra);

        crate::testing::limits_usage(
            otty_agents::Limits::new(
                otty_agents::Billing::Subscription(usage),
                None,
            )
            .with_missing(missing),
        )
    }

    /// Agents mode on screen with the ChatGPT login found in Codex.
    fn on_screen() -> crate::state::AgentsState {
        crate::testing::with_accounts(
            &[(
                crate::testing::codex(),
                crate::testing::connected(),
                vec![crate::testing::chatgpt_login()],
            )],
            crate::AgentsSetup::default(),
        )
    }

    /// Read the login on screen with `usage` at `read_at`: the
    /// notifications told.
    fn read(
        state: &mut crate::state::AgentsState,
        usage: otty_agents::AccountUsage,
        read_at: std::time::SystemTime,
    ) -> Vec<crate::event::AgentsOutcome> {
        let login = crate::testing::chatgpt_login();
        let _ = crate::reads::load_account_usage(
            state,
            crate::freshness::Which::Every,
        );

        crate::testing::reduce(
            state,
            crate::testing::usage_loaded(&login, Ok(usage), read_at),
        )
        .into_iter()
        .filter(|outcome| {
            matches!(
                outcome,
                crate::event::AgentsOutcome::Failed(_)
                    | crate::event::AgentsOutcome::FailedWithPlace { .. }
            )
        })
        .collect()
    }

    /// The five-hour window and the credits the store holds.
    fn stored_numbers(
        state: &crate::state::AgentsState,
    ) -> (Stored, Option<Stored>) {
        let login = crate::testing::chatgpt_login();
        let readings = state
            .accounts()
            .reads()
            .of(&login)
            .expect("the login was read")
            .readings();
        let five_hours = readings
            .windows()
            .iter()
            .find(|window| *window.id() == otty_agents::WindowId::hours(5))
            .map(|window| {
                stored(window.metric(), |value| {
                    value.window().percent_used().value()
                })
            })
            .expect("the five-hour row stays");
        let credits = readings.credits().map(|credits| {
            stored(credits, |credits| credits.left().unwrap_or_default())
        });

        (five_hours, credits)
    }

    /// The Limits card of the login as the page draws it.
    fn limits_card(state: &crate::state::AgentsState) -> LimitsViewModel {
        let card = crate::model::account_card(
            state,
            &crate::testing::chatgpt_login(),
            crate::testing::now(),
        );

        match card {
            crate::model::NumbersCard::Numbers(
                crate::model::AccountUsageViewModel::Limits(limits),
            ) => limits,
            card => panic!("the Limits card with numbers: {card:?}"),
        }
    }

    fn credits_left(left: f64) -> String {
        i18n::filled(
            Key::TplAgentsCreditsLeft,
            &[("amount", &i18n::rounded_number(left))],
        )
    }

    fn percent_used(percent: u64) -> String {
        i18n::with_count(Key::TplAgentsPercentUsed, percent)
    }

    fn last_observed(observed_at: std::time::SystemTime) -> String {
        i18n::filled(
            Key::TplAgentsLastObserved,
            &[(
                "time",
                &i18n::time_ago_since(crate::testing::now(), observed_at),
            )],
        )
    }

    /// The texts the card shows.
    fn shown(vm: LimitsViewModel, texts: &[&str], hidden: &[&str]) {
        let themes = ThemeManager::new();
        let mut ui = simulator(view(
            vm,
            i18n::t(Key::AgentsNumberLimits),
            themes.current().ui(),
        ));

        for text in texts {
            ui.find(*text)
                .unwrap_or_else(|_| panic!("{text} should show"));
        }
        for text in hidden {
            assert!(ui.find(*text).is_err(), "{text} should not show");
        }
    }

    /// The acceptance sequence of the review: one subscription through six
    /// readings. Every step stays a card with numbers, and nothing is told.
    #[test]
    fn credits_and_windows_of_one_subscription_through_six_readings() {
        use otty_agents::UsagePart::{Credits, Window};

        let mut state = on_screen();
        let five_hours = Window { minutes: 300 };
        let credits_name = i18n::t(Key::AgentsFieldCredits);
        let not_retrieved = i18n::t(Key::AgentsCouldNotRetrieve);
        let (t1, t2, t3, t4, t5, t6) = (
            minutes_ago(50),
            minutes_ago(40),
            minutes_ago(30),
            minutes_ago(20),
            minutes_ago(10),
            minutes_ago(5),
        );
        let mut told = Vec::new();

        told.extend(read(
            &mut state,
            subscription(None, Some(12.5), None, vec![five_hours]),
            t1,
        ));
        assert_eq!(
            stored_numbers(&state),
            (Stored::NotRetrieved, Some(Stored::Current(12.5, t1)))
        );
        let vm = limits_card(&state);
        assert_eq!(vm.windows()[0].freshness, RowFreshness::NotRetrieved);
        assert_eq!(
            vm.credits().map(|credits| &credits.freshness),
            Some(&RowFreshness::Current)
        );
        assert!(vm.has_numbers());
        shown(vm, &[not_retrieved, credits_name, &credits_left(12.5)], &[]);

        told.extend(read(
            &mut state,
            subscription(Some(40.0), None, None, vec![Credits]),
            t2,
        ));
        assert_eq!(
            stored_numbers(&state),
            (Stored::Current(40.0, t2), Some(Stored::Stale(12.5, t1)))
        );
        let vm = limits_card(&state);
        assert_eq!(vm.windows()[0].freshness, RowFreshness::Current);
        assert!(
            vm.credits()
                .is_some_and(|credits| credits.freshness.is_greyed())
        );
        shown(
            vm,
            &[&percent_used(40), &credits_left(12.5), &last_observed(t1)],
            &[not_retrieved],
        );

        told.extend(read(
            &mut state,
            subscription(Some(45.0), Some(0.0), None, Vec::new()),
            t3,
        ));
        assert_eq!(
            stored_numbers(&state),
            (Stored::Current(45.0, t3), Some(Stored::Current(0.0, t3)))
        );
        shown(
            limits_card(&state),
            &[&percent_used(45), &credits_left(0.0)],
            &[&credits_left(12.5)],
        );

        told.extend(read(
            &mut state,
            subscription(None, Some(8.0), None, vec![five_hours]),
            t4,
        ));
        assert_eq!(
            stored_numbers(&state),
            (Stored::Stale(45.0, t3), Some(Stored::Current(8.0, t4)))
        );
        shown(
            limits_card(&state),
            &[&percent_used(45), &last_observed(t3), &credits_left(8.0)],
            &[],
        );

        told.extend(read(
            &mut state,
            subscription(Some(50.0), None, None, Vec::new()),
            t5,
        ));
        assert_eq!(stored_numbers(&state), (Stored::Current(50.0, t5), None));
        let vm = limits_card(&state);
        assert_eq!(vm.credits(), None);
        shown(
            vm,
            &[&percent_used(50)],
            &[credits_name, &credits_left(8.0)],
        );

        told.extend(read(
            &mut state,
            subscription(Some(55.0), None, None, vec![Credits]),
            t6,
        ));
        assert_eq!(
            stored_numbers(&state),
            (Stored::Current(55.0, t6), Some(Stored::NotRetrieved))
        );
        let vm = limits_card(&state);
        assert_eq!(
            vm.credits().map(|credits| &credits.freshness),
            Some(&RowFreshness::NotRetrieved)
        );
        shown(
            vm,
            &[&percent_used(55), credits_name, not_retrieved],
            &[&credits_left(8.0)],
        );

        assert!(told.is_empty(), "{told:?}");
    }

    /// A first read of only missing markers: each row could not be
    /// retrieved, the card stays, and nothing is told.
    #[test]
    fn a_first_read_of_only_missing_markers_keeps_the_card() {
        use otty_agents::UsagePart::{Credits, Window};

        let mut state = on_screen();

        let told = read(
            &mut state,
            subscription(
                None,
                None,
                None,
                vec![Window { minutes: 300 }, Credits],
            ),
            minutes_ago(1),
        );

        let vm = limits_card(&state);
        assert!(told.is_empty(), "{told:?}");
        assert!(!vm.has_numbers());
        assert_eq!(vm.windows()[0].freshness, RowFreshness::NotRetrieved);
        assert_eq!(
            vm.credits().map(|credits| &credits.freshness),
            Some(&RowFreshness::NotRetrieved)
        );
    }

    /// An account that told only its credits keeps the Credits card.
    #[test]
    fn credits_alone_have_the_credits_card() {
        let mut state = on_screen();

        let _ = read(
            &mut state,
            subscription(None, Some(7.0), None, Vec::new()),
            minutes_ago(1),
        );

        let card = crate::model::account_card(
            &state,
            &crate::testing::chatgpt_login(),
            crate::testing::now(),
        );
        let crate::model::NumbersCard::Numbers(usage) = card else {
            panic!("the credits show: {card:?}");
        };
        assert_eq!(usage.title(), i18n::t(Key::AgentsFieldCredits));
    }

    /// The extra usage is a row beside the windows, and the credits beside
    /// both.
    #[test]
    fn the_extra_usage_shows_beside_the_windows_and_the_credits() {
        let mut state = on_screen();

        let _ = read(
            &mut state,
            subscription(Some(20.0), Some(3.0), Some(4.2), Vec::new()),
            minutes_ago(1),
        );

        let vm = limits_card(&state);
        assert_eq!(vm.windows().len(), 2, "the window and the extra usage");
        shown(
            vm,
            &[
                &percent_used(20),
                i18n::t(Key::AgentsExtraUsage),
                &credits_left(3.0),
            ],
            &[],
        );
    }

    /// Review of PR #147: a reading of only missing windows after one that
    /// had them keeps them on the card, stale with when they were observed;
    /// the card neither empties nor drops them.
    #[test]
    fn a_reading_of_only_missing_windows_keeps_the_windows_stale() {
        use otty_agents::UsagePart::Window;

        let mut state = on_screen();
        let windows = vec![
            otty_agents::LimitWindow::new(
                otty_agents::WindowId::hours(5),
                40.0,
                None,
            ),
            otty_agents::LimitWindow::new(
                otty_agents::WindowId::days(7),
                60.0,
                None,
            ),
        ];
        let first = otty_agents::Subscription::new(windows, None, None);
        let read_at = minutes_ago(20);
        let _ = read(
            &mut state,
            crate::testing::limits_usage(otty_agents::Limits::new(
                otty_agents::Billing::Subscription(first),
                None,
            )),
            read_at,
        );

        let told = read(
            &mut state,
            subscription(
                None,
                None,
                None,
                vec![Window { minutes: 300 }, Window { minutes: 10_080 }],
            ),
            minutes_ago(1),
        );

        let vm = limits_card(&state);
        let freshness: Vec<&RowFreshness> =
            vm.windows().iter().map(|row| &row.freshness).collect();
        assert!(told.is_empty(), "{told:?}");
        assert_eq!(
            freshness,
            [
                &RowFreshness::Stale(last_observed(read_at)),
                &RowFreshness::Stale(last_observed(read_at)),
            ]
        );
        shown(
            vm,
            &[
                &percent_used(40),
                &percent_used(60),
                &last_observed(read_at),
            ],
            &[i18n::t(Key::AgentsCouldNotRetrieve)],
        );
    }
}
