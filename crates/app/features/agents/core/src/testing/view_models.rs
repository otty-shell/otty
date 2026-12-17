//! View models and menus the view tests draw.

use std::collections::HashMap;
use std::path::Path;

use otty_agents::{Account, FetchedPrices, Profile};
use otty_app_i18n::{self as i18n, Key};
use otty_ui_kit::components::context_menu::MenuPlace;

use crate::event::AgentsIntent;
use crate::menus::AgentsMenu;
use crate::model::usage_block::UsageSubject;
use crate::model::usage_groups::UsageSource;
use crate::model::{
    ApiPricesMarkViewModel, Breakdown, BreakdownLine, MoneyKind, PeriodPicker,
    SpentAtApiPricesViewModel, UsageBarViewModel, UsageBlockViewModel,
    UsageTableRowViewModel,
};
use crate::state::AgentsState;
use crate::testing::reduce;
use crate::usage::{UsagePeriod, UsageTab};

/// A usage block of `sources` in every project, in the home folder
/// "/home/user", with the tabs of a profile page, at `prices`, in UTC.
pub(crate) fn usage_subject<'a>(
    sources: &'a [UsageSource<'a>],
    prices: Option<&'a FetchedPrices>,
) -> UsageSubject<'a> {
    UsageSubject {
        sources,
        project: None,
        tabs: &UsageTab::PROFILE_PAGE,
        prices,
        home: Path::new("/home/user"),
        project_names: HashMap::new(),
        time_zone: None,
    }
}

/// The menu that is open, without where it opened.
pub(crate) fn open_menu(state: &AgentsState) -> Option<AgentsMenu> {
    state.menu().map(|open| open.menu().clone())
}

/// The pointer where the menus of the tests open.
pub(crate) fn menu_place() -> MenuPlace {
    MenuPlace::new(
        iced::Point::new(40.0, 200.0),
        iced::Size::new(1000.0, 700.0),
    )
}

/// The menu of `account` opened at [`menu_place`], as a right click on
/// its row or the "⋯" of its page opens it.
pub(crate) fn open_account_menu(state: &mut AgentsState, account: Account) {
    state.set_pointer(menu_place());
    let _ = reduce(state, AgentsIntent::OpenAccountMenu(account));
}

/// The menu of `profile` opened at [`menu_place`].
pub(crate) fn open_profile_menu(state: &mut AgentsState, profile: Profile) {
    state.set_pointer(menu_place());
    let _ = reduce(state, AgentsIntent::OpenProfileMenu(profile));
}

/// "{tokens} tokens, {money}", as a usage line shows the two.
pub(crate) fn tokens_and_money(tokens: &str, money: &str) -> String {
    i18n::filled(
        Key::TplAgentsTokensAndMoney,
        &[("tokens", tokens), ("money", money)],
    )
}

/// Where the text `label` shows in `ui`.
pub(crate) fn text_at(
    ui: &mut iced_test::Simulator<'_, AgentsIntent>,
    label: &str,
) -> iced::Rectangle {
    ui.find(label).expect("the text should show").bounds()
}

/// One line of a tooltip that lists what a number is made of: the kind
/// `key` and its `value`.
pub(crate) fn kind_line(key: Key, value: &str) -> BreakdownLine {
    BreakdownLine {
        name: i18n::t(key),
        value: String::from(value),
    }
}

/// What a key spent this month by its Claude Code sessions, as its page
/// shows it: $42.10 at API prices, $30 of input, $10 written to the cache
/// and $2.10 read from it (issue 22 of spec
/// 2026-11-23-accounts-apart-from-profiles).
pub(crate) fn spent_at_api_prices() -> SpentAtApiPricesViewModel {
    SpentAtApiPricesViewModel {
        amount: String::from("~$42.10"),
        kinds: vec![
            kind_line(Key::AgentsKindInput, "~$30.00"),
            kind_line(Key::AgentsKindCacheWritten, "~$10.00"),
            kind_line(Key::AgentsKindCached, "~$2.10"),
        ],
        mark: ApiPricesMarkViewModel {
            label: i18n::t(Key::AgentsApiPricesMark),
            tip: String::from("Tokens priced at the API list prices"),
        },
        source: Some(i18n::filled(
            Key::TplAgentsSpentFromSessions,
            &[("agent", "Claude Code")],
        )),
    }
}

/// What gpt-5.5-codex is made of in [`usage_block`]: 60 tokens in and 40
/// out, $1.00 and $0.25 of them at API prices.
pub(crate) fn codex_kinds() -> Breakdown {
    Breakdown {
        tokens: vec![
            kind_line(Key::AgentsKindInput, "60"),
            kind_line(Key::AgentsKindOutput, "40"),
        ],
        money: vec![
            kind_line(Key::AgentsKindInput, "~$1.00"),
            kind_line(Key::AgentsKindOutput, "~$0.25"),
        ],
    }
}

/// A usage block of 7 days by model with two models, one with a price
/// and one with none, as a page shows it.
pub(crate) fn usage_block() -> UsageBlockViewModel {
    UsageBlockViewModel {
        line: Some(String::from("191 tokens, $1.25 in 7 days")),
        breakdown: codex_kinds(),
        period: UsagePeriod::SevenDays,
        tab: UsageTab::ByModel,
        tabs: UsageTab::PROFILE_PAGE.to_vec(),
        bars: (10..=16)
            .map(|day| UsageBarViewModel {
                value: day,
                lit: None,
                tip: format!("Nov {day}: {day} tokens, $0.10"),
                breakdown: Breakdown::default(),
            })
            .collect(),
        current: Some(6),
        axis: Some((String::from("Nov 10"), String::from("Today"))),
        rows: vec![
            UsageTableRowViewModel {
                key: String::from("gpt-5.5-codex"),
                name: String::from("gpt-5.5-codex"),
                tokens: String::from("100"),
                money: String::from("$1.25"),
                share: String::from("52 %"),
                breakdown: codex_kinds(),
            },
            UsageTableRowViewModel {
                key: String::from("gpt-5.4"),
                name: String::from("gpt-5.4"),
                tokens: String::from("91"),
                money: String::from("—"),
                share: String::from("48 %"),
                breakdown: Breakdown {
                    tokens: vec![kind_line(Key::AgentsKindInput, "91")],
                    money: Vec::new(),
                },
            },
        ],
        picked: None,
        is_stale: false,
        money_kind: Some(MoneyKind::Exact),
        failure: None,
        period_picker: PeriodPicker::Menu,
    }
}

/// "40 % used", as a usage row says a window used `percent`.
pub(crate) fn percent_used_text(percent: u64) -> String {
    i18n::with_count(Key::TplAgentsPercentUsed, percent)
}

/// "Stale, last observed 12 min ago" of a value observed at `observed_at`,
/// as read at [`super::now`].
pub(crate) fn last_observed_text(observed_at: std::time::SystemTime) -> String {
    i18n::filled(
        Key::TplAgentsLastObserved,
        &[("time", &i18n::time_ago_since(super::now(), observed_at))],
    )
}

/// "12.5 left", as the credits row says `left` credits are left.
pub(crate) fn credits_left_text(left: f64) -> String {
    i18n::filled(
        Key::TplAgentsCreditsLeft,
        &[("amount", &i18n::rounded_number(left))],
    )
}
