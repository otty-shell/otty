//! The page of one account in the main area (spec 2026-11-19, Decisions 6
//! and 7): one column like the profile page, its header with the provider
//! icon, the name, Refresh and "⋯", then for a hidden account a line that
//! says so, "Needs from you" as a to-do list when there is anything, the
//! Limits, Credits or Money block, and "Account info" with the plugin that
//! reads the account. No profiles: nothing links an account to a profile
//! (spec 2026-11-23-accounts-apart-from-profiles, Decision 1). Each part
//! is a kit card, the needs a warning card (issue 24).

use iced::Element;
use iced::widget::Column;
use otty_app_i18n::{self as i18n, Key};
use otty_ui_kit::components::button::{Button, ButtonKind, ButtonSize};
use otty_ui_kit::components::card::Card;
use otty_ui_kit::components::details_page::DetailsPage;
use otty_ui_kit::palette::UiPalette;

use super::{blocks, limits, money, needs, page_header};
use crate::event::AgentsIntent;
use crate::model::{AccountPageViewModel, AccountUsageViewModel};

/// Render the page of an account: one column as wide as the room, at most
/// a form's width, centred across the main area and starting at its top.
pub(crate) fn view<'a>(
    vm: AccountPageViewModel,
    palette: &UiPalette,
) -> Element<'a, AgentsIntent> {
    let header = header(&vm, palette);
    let body = page_blocks(vm, palette);

    DetailsPage::new(header, body).into()
}

/// The header: the logo and the name, then Refresh and "⋯". OTTY's own
/// login has the mark "OTTY's own login" after the name and a small Log in
/// again before Refresh (issue 09 of spec
/// 2026-11-23-accounts-apart-from-profiles).
fn header<'a>(
    vm: &AccountPageViewModel,
    palette: &UiPalette,
) -> Element<'a, AgentsIntent> {
    let menu = AgentsIntent::OpenAccountMenu(vm.account.clone());
    if !vm.has_own_login {
        return page_header::header(
            vm.icon.clone(),
            vm.name.clone(),
            menu,
            palette,
        );
    }

    let mark = i18n::t(Key::AgentsSourceOwnLogin).to_string();
    let log_in_again = Button::new(i18n::t(Key::AgentsLogInAgain), palette)
        .kind(ButtonKind::Secondary)
        .size(ButtonSize::Small)
        .on_press(AgentsIntent::LogInAgain(vm.account.clone()));

    page_header::header_with(
        vm.icon.clone(),
        vm.name.clone(),
        Some(mark),
        Some(log_in_again.into()),
        menu,
        palette,
    )
}

/// The blocks under the header, in their order: the line of a hidden
/// account, the needs when there are any, the usage and its facts.
fn page_blocks<'a>(
    vm: AccountPageViewModel,
    palette: &UiPalette,
) -> Column<'a, AgentsIntent> {
    let mut body = Column::new().spacing(blocks::BLOCK_GAP);

    if vm.hidden_note.is_some() {
        body = body.push(blocks::notes(vm.hidden_note, None, palette));
    }
    if !vm.needs.is_empty() {
        body = body.push(needs::card(
            i18n::t(Key::AgentsNeedsFromYou),
            vm.needs,
            AgentsIntent::FixNeed,
            palette,
        ));
    }
    if let Some(usage) = vm.usage {
        let card = blocks::numbers_card(
            usage,
            |usage| usage_block(usage, palette),
            palette,
        );
        body = body.push(card);
    }
    let info = blocks::facts(vm.info, palette);
    body.push(Card::new(info, palette).title(i18n::t(Key::AgentsAccountInfo)))
}

/// The Limits, Credits or Money card, with the title the model gives it.
fn usage_block<'a>(
    usage: AccountUsageViewModel,
    palette: &UiPalette,
) -> Element<'a, AgentsIntent> {
    let title = usage.title();

    match usage {
        AccountUsageViewModel::Money(vm) => money::view(vm, title, palette),
        AccountUsageViewModel::Limits(vm)
        | AccountUsageViewModel::Credits(vm) => {
            limits::view(vm, title, palette)
        },
    }
}

#[cfg(test)]
mod tests {
    use iced::Rectangle;
    use iced::widget::container;
    use iced_test::simulator;
    use otty_app_i18n::{self as i18n, Key};
    use otty_app_theme::theme::ThemeManager;
    use otty_ui_kit::spacing;

    use super::*;
    use crate::model::{
        AccountUsageViewModel, FactViewModel, LimitsViewModel, MoneyViewModel,
        NeedFixViewModel, NeedViewModel, NumbersCard,
        OrganizationBillViewModel, RowFreshness, UsageRowViewModel,
    };
    use crate::need::NeedAction;
    use crate::testing::text_at;

    /// Width of the main area in the tests.
    const WIDTH: f32 = 1000.0;

    fn page() -> AccountPageViewModel {
        AccountPageViewModel {
            account: crate::testing::chatgpt_login(),
            name: String::from("OpenAI (you@example.com)"),
            icon: crate::testing::provider_icon("openai"),
            needs: Vec::new(),
            usage: Some(NumbersCard::Numbers(AccountUsageViewModel::Limits(
                LimitsViewModel {
                    updated: Some(String::from("Updated 2 min ago")),
                    usage: crate::model::LimitsUsage {
                        windows: vec![UsageRowViewModel {
                            name: String::from("5 hours"),
                            used: String::from("42 % used"),
                            percent: Some(42),
                            resets: None,
                            freshness: RowFreshness::Current,
                        }],
                        credits: None,
                    },
                    recorded: None,
                    failure: None,
                },
            ))),
            info: vec![
                FactViewModel::new(
                    i18n::t(Key::AgentsColumnProvider),
                    String::from("OpenAI"),
                ),
                FactViewModel::new(
                    i18n::t(Key::AgentsColumnFoundIn),
                    String::from("~/.codex"),
                ),
            ],
            hidden_note: None,
            has_own_login: false,
        }
    }

    fn expired() -> NeedViewModel {
        NeedViewModel {
            place: String::from("OpenAI (you@example.com)"),
            plugin: None,
            title: String::from("The login expired"),
            line: String::from("Open Codex to log in again."),
            fix: Some(NeedFixViewModel {
                label: String::from("Open Codex"),
                action: Some(NeedAction::Run {
                    title: String::from("Codex"),
                    command: otty_agents::AgentCommand::new("codex"),
                }),
            }),
            extra: None,
        }
    }

    fn sent(vm: AccountPageViewModel, label: &str) -> Vec<AgentsIntent> {
        let themes = ThemeManager::new();
        let page = container(view(vm, themes.current().ui())).width(WIDTH);
        let mut ui = simulator(page);

        ui.click(label).expect("the text should show");

        ui.into_messages().collect()
    }

    #[test]
    fn the_page_shows_its_blocks_and_no_needs_when_there_are_none() {
        let themes = ThemeManager::new();
        let page = container(view(page(), themes.current().ui())).width(WIDTH);
        let mut ui = simulator(page);

        for shown in [
            "OpenAI (you@example.com)",
            i18n::t(Key::AgentsNumberLimits),
            "Updated 2 min ago",
            "42 % used",
            i18n::t(Key::AgentsAccountInfo),
            "~/.codex",
        ] {
            ui.find(shown).expect("the part of the page should show");
        }
        assert!(ui.find(i18n::t(Key::AgentsNeedsFromYou)).is_err());
        assert!(ui.find(i18n::t(Key::AgentsUsage)).is_err());
    }

    /// Owner, 2026-12-02: while the numbers are read the card stays, with
    /// its title, a spinner and a line that says so.
    #[test]
    fn a_card_being_read_shows_the_spinner() {
        let vm = AccountPageViewModel {
            usage: Some(NumbersCard::Loading {
                title: i18n::t(Key::AgentsNumberLimits),
            }),
            ..page()
        };
        let themes = ThemeManager::new();
        let mut ui =
            simulator(container(view(vm, themes.current().ui())).width(WIDTH));

        ui.find(iced::widget::Id::new(blocks::NUMBERS_SPINNER_ID))
            .expect("the spinner shows");
        ui.find(i18n::t(Key::AgentsNumberLimits))
            .expect("the title shows");
        ui.find(i18n::t(Key::AgentsReadingNumbers))
            .expect("the line shows");
        assert!(ui.find(i18n::t(Key::AgentsNumbersNotFound)).is_err());
    }

    /// Owner, 2026-12-02: a read that found no numbers leaves the card
    /// with its title and "Numbers not found".
    #[test]
    fn a_card_with_no_numbers_says_so() {
        let vm = AccountPageViewModel {
            usage: Some(NumbersCard::NotFound {
                title: i18n::t(Key::AgentsNumberMoney),
            }),
            ..page()
        };
        let themes = ThemeManager::new();
        let mut ui =
            simulator(container(view(vm, themes.current().ui())).width(WIDTH));

        ui.find(i18n::t(Key::AgentsNumberMoney))
            .expect("the title shows");
        ui.find(i18n::t(Key::AgentsNumbersNotFound))
            .expect("the line shows");
        assert!(
            ui.find(iced::widget::Id::new(blocks::NUMBERS_SPINNER_ID))
                .is_err()
        );
    }

    #[test]
    fn the_button_of_a_need_opens_the_agent() {
        let vm = AccountPageViewModel {
            needs: vec![expired()],
            ..page()
        };
        let themes = ThemeManager::new();
        let mut ui = simulator(
            container(view(vm.clone(), themes.current().ui())).width(WIDTH),
        );
        ui.find(i18n::t(Key::AgentsNeedsFromYou))
            .expect("the needs show");

        let intents = sent(vm, "Open Codex");

        assert_eq!(
            intents,
            vec![AgentsIntent::FixNeed(NeedAction::Run {
                title: String::from("Codex"),
                command: otty_agents::AgentCommand::new("codex"),
            })]
        );
    }

    #[test]
    fn a_money_account_shows_the_money_block() {
        let vm = AccountPageViewModel {
            usage: Some(NumbersCard::Numbers(AccountUsageViewModel::Money(
                MoneyViewModel {
                    updated: None,
                    rows: Vec::new(),
                    spent: Some(String::from("$42.00")),
                    spent_at_api_prices: None,
                    organization_bill: None,
                    failure: None,
                    spent_freshness: RowFreshness::Current,
                },
            ))),
            ..page()
        };
        let themes = ThemeManager::new();
        let mut ui =
            simulator(container(view(vm, themes.current().ui())).width(WIDTH));

        ui.find(i18n::t(Key::AgentsNumberMoney))
            .expect("the block is named Money");
        ui.find(i18n::t(Key::AgentsSpentThisMonth))
            .expect("the row shows");
        ui.find("$42.00").expect("the bill shows");
        assert!(
            ui.find(i18n::t(Key::AgentsApiPricesMark)).is_err(),
            "the money of an account is as its provider told it"
        );
    }

    /// Issue 22 of spec 2026-11-23: what a key spent this month by its
    /// sessions shows as "Your spend this month", with the mark "at API
    /// prices" and where it was counted.
    #[test]
    fn a_key_shows_its_spend_at_api_prices_with_the_mark() {
        let vm = AccountPageViewModel {
            usage: Some(NumbersCard::Numbers(AccountUsageViewModel::Money(
                MoneyViewModel {
                    updated: None,
                    rows: Vec::new(),
                    spent: None,
                    spent_at_api_prices: Some(
                        crate::testing::spent_at_api_prices(),
                    ),
                    organization_bill: None,
                    failure: None,
                    spent_freshness: RowFreshness::Current,
                },
            ))),
            ..page()
        };
        let themes = ThemeManager::new();
        let mut ui =
            simulator(container(view(vm, themes.current().ui())).width(WIDTH));

        for shown in [
            i18n::t(Key::AgentsYourSpendThisMonth),
            "~$42.10",
            i18n::t(Key::AgentsApiPricesMark),
            "From your Claude Code sessions on this computer",
        ] {
            ui.find(shown).expect("the spend at API prices shows");
        }
        assert!(
            ui.find(i18n::t(Key::AgentsSpentThisMonth)).is_err(),
            "no exact money"
        );
    }

    /// Spec 2026-11-19, Decision 7: "⋯" ends the title line and opens the
    /// menu of the account.
    #[test]
    fn the_menu_button_opens_the_menu_of_the_account() {
        let themes = ThemeManager::new();
        let mut ui = simulator(
            container(view(page(), themes.current().ui())).width(WIDTH),
        );
        let title = ui
            .find("OpenAI (you@example.com)")
            .expect("the title should show")
            .bounds();
        let right_end = (WIDTH + otty_ui_kit::size::FORM) / 2.0;

        ui.point_at(iced::Point::new(
            right_end - otty_ui_kit::size::CONTROL_MD / 2.0,
            title.center_y(),
        ));
        let _ = ui.simulate(iced_test::simulator::click());

        let intents: Vec<AgentsIntent> = ui.into_messages().collect();
        assert_eq!(
            intents,
            vec![AgentsIntent::OpenAccountMenu(
                crate::testing::chatgpt_login()
            )]
        );
    }

    /// Issue 09 of spec 2026-11-23-accounts-apart-from-profiles: the
    /// header of an account with OTTY's own login has the mark "OTTY's own
    /// login" and a Log in again button; a found account has neither.
    #[test]
    fn the_header_of_an_own_login_has_its_mark_and_logs_in_again() {
        let vm = AccountPageViewModel {
            has_own_login: true,
            ..page()
        };
        let themes = ThemeManager::new();
        let mut found = simulator(
            container(view(page(), themes.current().ui())).width(WIDTH),
        );
        let mut own = simulator(
            container(view(vm.clone(), themes.current().ui())).width(WIDTH),
        );

        own.find(i18n::t(Key::AgentsSourceOwnLogin))
            .expect("the mark shows");
        assert!(found.find(i18n::t(Key::AgentsSourceOwnLogin)).is_err());
        assert!(found.find(i18n::t(Key::AgentsLogInAgain)).is_err());
        assert_eq!(
            sent(vm, i18n::t(Key::AgentsLogInAgain)),
            [AgentsIntent::LogInAgain(crate::testing::chatgpt_login())]
        );
    }

    #[test]
    fn a_hidden_account_says_so_under_its_title() {
        let vm = AccountPageViewModel {
            usage: None,
            hidden_note: Some(String::from("Hidden: OTTY does not read it.")),
            ..page()
        };
        let themes = ThemeManager::new();
        let mut ui =
            simulator(container(view(vm, themes.current().ui())).width(WIDTH));

        ui.find("Hidden: OTTY does not read it.")
            .expect("the note shows");
    }

    /// The left and the right edge of the column of the page in the main
    /// area [`WIDTH`] wide: a form's width in the middle.
    fn page_edges() -> (f32, f32) {
        let form = otty_ui_kit::size::FORM;

        ((WIDTH - form) / 2.0, (WIDTH + form) / 2.0)
    }

    /// Whether `part` lies inside a card that spans the column of the page
    /// from under its title `title` to over `next`, the title of the card
    /// after it, with the padding of a card around.
    fn inside_card(part: Rectangle, title: Rectangle, next: Rectangle) -> bool {
        let (left, right) = page_edges();
        let padding = spacing::SPACE_5;

        part.x >= left + padding - 0.5
            && part.x + part.width <= right - padding + 0.5
            && part.y >= title.y + title.height
            && part.y + part.height + padding <= next.y + 0.5
    }

    fn need_of(title: &str, buttons: &[&str]) -> NeedViewModel {
        let fix = |label: &str| NeedFixViewModel {
            label: label.to_string(),
            action: Some(NeedAction::OpenPage(crate::testing::web_page(
                "https://example.com",
            ))),
        };

        NeedViewModel {
            place: String::from("Example Org"),
            plugin: Some(String::from("Anthropic plugin")),
            title: title.to_string(),
            line: String::from(
                "OTTY shows no money until it has an admin key.",
            ),
            fix: buttons.last().map(|label| fix(label)),
            extra: (buttons.len() > 1).then(|| fix(buttons[0])),
        }
    }

    /// The page of an organization with no admin key: two needs and the
    /// money of its sessions, its bill waiting.
    fn organization_page() -> AccountPageViewModel {
        AccountPageViewModel {
            account: crate::testing::organization(),
            name: String::from("Example Org"),
            needs: vec![
                need_of("the real bill needs an admin key", &["Admin key…"]),
                need_of("the login expired", &["Log in again", "Later"]),
            ],
            usage: Some(NumbersCard::Numbers(AccountUsageViewModel::Money(
                MoneyViewModel {
                    updated: Some(String::from("Updated 2 min ago")),
                    rows: Vec::new(),
                    spent: None,
                    spent_at_api_prices: Some(
                        crate::testing::spent_at_api_prices(),
                    ),
                    organization_bill: Some(
                        OrganizationBillViewModel::WaitsForAdminKey,
                    ),
                    failure: None,
                    spent_freshness: RowFreshness::Current,
                },
            ))),
            ..page()
        }
    }

    /// Issue 24 of spec 2026-11-23: every need, its label and its buttons
    /// lie inside the Needs card.
    #[test]
    fn the_need_rows_and_their_buttons_lie_inside_the_needs_card() {
        let themes = ThemeManager::new();
        let page = view(organization_page(), themes.current().ui());
        let mut ui = simulator(container(page).width(WIDTH));
        let title = text_at(&mut ui, i18n::t(Key::AgentsNeedsFromYou));
        let next = text_at(&mut ui, i18n::t(Key::AgentsNumberMoney));
        let heading = i18n::filled(
            Key::TplAgentsNeedHeading,
            &[("place", "Example Org"), ("title", "the login expired")],
        );

        for part in [
            heading.as_str(),
            "Anthropic plugin",
            "Admin key…",
            "Log in again",
            "Later",
        ] {
            let bounds = text_at(&mut ui, part);
            assert!(
                inside_card(bounds, title, next),
                "{part} at {bounds:?} inside the card from {title:?} to {next:?}"
            );
        }
    }

    /// Issue 24: Money of an organization has a row for the spend of its
    /// sessions, its source under its name and the mark next to the
    /// amount, and a row for its bill, which waits for an admin key; all
    /// inside the Money card.
    #[test]
    fn the_spend_and_the_bill_of_an_organization_lie_inside_the_money_card() {
        let themes = ThemeManager::new();
        let page = view(organization_page(), themes.current().ui());
        let mut ui = simulator(container(page).width(WIDTH));
        let (left, right) = page_edges();
        let title = text_at(&mut ui, i18n::t(Key::AgentsNumberMoney));
        let next = text_at(&mut ui, i18n::t(Key::AgentsAccountInfo));
        let source = "From your Claude Code sessions on this computer";

        let spend = text_at(&mut ui, i18n::t(Key::AgentsYourSpendThisMonth));
        let amount = text_at(&mut ui, "~$42.10");
        let mark = text_at(&mut ui, i18n::t(Key::AgentsApiPricesMark));
        let from = text_at(&mut ui, source);
        let bill = text_at(&mut ui, i18n::t(Key::AgentsOrganizationBill));
        let dash = text_at(&mut ui, "—");
        let waits = text_at(&mut ui, i18n::t(Key::AgentsOrganizationBillWaits));

        for part in [spend, amount, mark, from, bill, dash, waits] {
            assert!(inside_card(part, title, next), "{part:?} inside");
        }
        assert!((spend.x - (left + spacing::SPACE_5)).abs() < 0.5);
        assert!(
            (amount.x + amount.width - (right - spacing::SPACE_5)).abs() < 0.5
        );
        assert!(
            mark.x + mark.width <= amount.x,
            "{mark:?} before {amount:?}"
        );
        assert!((mark.center_y() - amount.center_y()).abs() < 1.0);
        assert_eq!(from.x, spend.x, "the source under its name");
        assert!(from.y >= spend.y + spend.height);
        assert!(bill.y >= from.y + from.height, "{bill:?} under {from:?}");
        assert!((dash.x + dash.width - (right - spacing::SPACE_5)).abs() < 0.5);
        assert_eq!(waits.x, bill.x);
        assert!(waits.y >= bill.y + bill.height);
    }

    /// Issue 24: the credits of an account paid for by credits are the
    /// Credits card, each figure a row with its value at the right and its
    /// line under its name.
    #[test]
    fn credits_are_a_card_with_a_row_per_figure() {
        let vm = AccountPageViewModel {
            usage: Some(NumbersCard::Numbers(AccountUsageViewModel::Credits(
                LimitsViewModel {
                    updated: Some(String::from("Updated just now")),
                    usage: crate::model::LimitsUsage {
                        windows: Vec::new(),
                        credits: Some(crate::model::CreditsViewModel {
                            value: String::from("1 240 of 5 000 used"),
                            percent: Some(25),
                            line: Some(String::from("3 760 left")),
                            note: None,
                            freshness: RowFreshness::Current,
                        }),
                    },
                    recorded: None,
                    failure: None,
                },
            ))),
            ..page()
        };
        let themes = ThemeManager::new();
        let mut ui =
            simulator(container(view(vm, themes.current().ui())).width(WIDTH));
        let (left, right) = page_edges();

        let credits = text_at(&mut ui, i18n::t(Key::AgentsFieldCredits));
        let info = text_at(&mut ui, i18n::t(Key::AgentsAccountInfo));
        let pool = text_at(&mut ui, "1 240 of 5 000 used");
        let left_line = text_at(&mut ui, "3 760 left");

        assert!(ui.find(i18n::t(Key::AgentsNumberLimits)).is_err());
        for part in [pool, left_line] {
            assert!(inside_card(part, credits, info), "{part:?} in Credits");
        }
        assert!((left_line.x - (left + spacing::SPACE_5)).abs() < 0.5);
        assert!((pool.x + pool.width - (right - spacing::SPACE_5)).abs() < 0.5);
        assert!(left_line.y > pool.y, "the line under the name");
    }
}
