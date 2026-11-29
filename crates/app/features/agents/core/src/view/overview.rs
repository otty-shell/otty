//! The All accounts and All profiles pages in the main area (spec
//! 2026-11-19, Decisions 6 and 7): one column like the profile page, its
//! header with the icon, the title, Refresh and "⋯", a table as tall as its
//! rows, whose row opens the account or the profile and whose right press
//! opens its menu, and the "Needs you" to-do list. The table is a kit card
//! titled Accounts or Profiles, the needs a warning card (issue 24 of spec
//! 2026-11-23-accounts-apart-from-profiles).

use std::rc::Rc;

use iced::Element;
use iced::widget::{Column, svg};
use otty_agents::{Account, Profile};
use otty_app_i18n::{self as i18n, Key};
use otty_app_theme::icons;
use otty_ui_kit::components::card::Card;
use otty_ui_kit::components::data_table::{ColumnAlign, DataTable, TableCell};
use otty_ui_kit::components::details_page::DetailsPage;
use otty_ui_kit::components::session_row::SessionTone;
use otty_ui_kit::components::status_badge::StatusTone;
use otty_ui_kit::palette::UiPalette;

use super::page_header::header;
use super::{blocks, needs};
use crate::event::AgentsIntent;
use crate::model::{
    AccountTableRowViewModel, AllAccountsViewModel, AllProfilesViewModel,
    EntryIcon, NeedViewModel, ProfileTableRowViewModel,
};

/// Render the All accounts page.
pub(crate) fn all_accounts<'a>(
    vm: AllAccountsViewModel<'a>,
    palette: &UiPalette,
) -> Element<'a, AgentsIntent> {
    let header = header(
        EntryIcon::Svg(svg::Handle::from_memory(icons::ALL_ACCOUNTS)),
        i18n::t(Key::AgentsAllAccounts),
        AgentsIntent::OpenAllAccountsMenu,
        palette,
    );
    let table = accounts_table(vm.rows, palette);
    let table =
        Card::new(table, palette).title(i18n::t(Key::AgentsSectionAccounts));

    page(header, table.into(), vm.needs, palette)
}

/// Render the All profiles page.
pub(crate) fn all_profiles<'a>(
    vm: AllProfilesViewModel<'a>,
    palette: &UiPalette,
) -> Element<'a, AgentsIntent> {
    let header = header(
        EntryIcon::Svg(svg::Handle::from_memory(icons::ALL_PROFILES)),
        i18n::t(Key::AgentsAllProfiles),
        AgentsIntent::OpenAllProfilesMenu,
        palette,
    );
    let table = profiles_table(vm.rows, palette);
    let table =
        Card::new(table, palette).title(i18n::t(Key::AgentsSectionProfiles));

    page(header, table.into(), vm.needs, palette)
}

/// The page: the header over the card of the table and the warning card
/// of the needs, as wide as the room and at most a form's width, centred
/// across the main area and starting at its top.
fn page<'a>(
    header: Element<'a, AgentsIntent>,
    table: Element<'a, AgentsIntent>,
    needs: Vec<NeedViewModel>,
    palette: &UiPalette,
) -> Element<'a, AgentsIntent> {
    let mut body = Column::new().spacing(blocks::BLOCK_GAP).push(table);
    if !needs.is_empty() {
        body = body.push(needs::card(
            i18n::t(Key::AgentsNeedsYou),
            needs,
            AgentsIntent::FixNeed,
            palette,
        ));
    }

    DetailsPage::new(header, body).into()
}

/// The accounts: Account, Provider and Now. A press on a row or on the
/// name opens the account; a right press opens its menu.
fn accounts_table<'a>(
    rows: Vec<AccountTableRowViewModel<'a>>,
    palette: &UiPalette,
) -> Element<'a, AgentsIntent> {
    let columns = vec![
        blocks::plain_column(Key::AgentsFieldAccount, 3, 150),
        blocks::plain_column(Key::AgentsColumnProvider, 2, 90),
        blocks::plain_column(Key::AgentsColumnNow, 2, 110)
            .align(ColumnAlign::End),
    ];
    let count = rows.len();

    let mut table = DataTable::new(columns, palette);
    let mut accounts = Vec::with_capacity(count);
    for row in rows {
        let now = number_cell(row.now.text(), row.now.tone(), row.is_hidden);
        table = table.row_without_menu(vec![
            TableCell::link(row.name),
            TableCell::plain(row.provider),
            now,
        ]);
        accounts.push(row.account);
    }

    // The three presses share the accounts of the rows.
    let accounts: Rc<[&Account]> = accounts.into();
    let linked = Rc::clone(&accounts);
    let with_menu = Rc::clone(&accounts);
    let table = table
        .on_row_press(move |index| select_account(&accounts, index))
        .on_link_press(move |index, _, _| select_account(&linked, index))
        .on_row_right_press(move |index, _| account_menu(&with_menu, index));

    blocks::rows_tall(table, count)
}

/// The profiles: Profile, Agent, Version and Today. A press on a row or
/// on the name opens the profile's page; a right press opens its menu.
fn profiles_table<'a>(
    rows: Vec<ProfileTableRowViewModel<'a>>,
    palette: &UiPalette,
) -> Element<'a, AgentsIntent> {
    let columns = vec![
        blocks::plain_column(Key::AgentsProfile, 3, 120),
        blocks::plain_column(Key::AgentsAgent, 2, 90),
        blocks::plain_column(Key::AgentsColumnVersion, 2, 80),
        blocks::plain_column(Key::AgentsToday, 2, 120).align(ColumnAlign::End),
    ];
    let count = rows.len();

    let mut table = DataTable::new(columns, palette);
    let mut profiles = Vec::with_capacity(count);
    for row in rows {
        table = table.row_without_menu(vec![
            TableCell::link(row.name),
            TableCell::plain(row.agent),
            TableCell::muted_mono(row.version),
            number_cell(row.today, row.tone, row.is_hidden),
        ]);
        profiles.push(row.profile);
    }

    // The three presses share the profiles of the rows.
    let profiles: Rc<[&Profile]> = profiles.into();
    let linked = Rc::clone(&profiles);
    let with_menu = Rc::clone(&profiles);
    let table = table
        .on_row_press(move |index| select_profile(&profiles, index))
        .on_link_press(move |index, _, _| select_profile(&linked, index))
        .on_row_right_press(move |index, _| profile_menu(&with_menu, index));

    blocks::rows_tall(table, count)
}

/// A number with its word, a state that needs the user as a badge, or
/// "hidden" as a plain badge.
fn number_cell(
    number: String,
    tone: SessionTone,
    is_hidden: bool,
) -> TableCell {
    if is_hidden {
        return TableCell::badge(number, StatusTone::Neutral);
    }

    match tone {
        SessionTone::Failed => TableCell::badge(number, StatusTone::Warn),
        _ => TableCell::number(number),
    }
}

/// Open the account of the row at `index`; the page itself stays when
/// there is no such row.
fn select_account(accounts: &[&Account], index: usize) -> AgentsIntent {
    accounts
        .get(index)
        .map(|&row| row.clone())
        .map_or(AgentsIntent::SelectAllAccounts, AgentsIntent::SelectAccount)
}

/// Open the menu of the account of the row at `index`; nothing opens
/// when there is no such row.
fn account_menu(accounts: &[&Account], index: usize) -> AgentsIntent {
    accounts
        .get(index)
        .map(|&row| row.clone())
        .map_or(AgentsIntent::CloseMenu, AgentsIntent::OpenAccountMenu)
}

/// Open the menu of the profile of the row at `index`; nothing opens
/// when there is no such row.
fn profile_menu(profiles: &[&Profile], index: usize) -> AgentsIntent {
    profiles
        .get(index)
        .map(|&row| row.clone())
        .map_or(AgentsIntent::CloseMenu, AgentsIntent::OpenProfileMenu)
}

/// Open the profile of the row at `index`; the page itself stays when
/// there is no such row.
fn select_profile(profiles: &[&Profile], index: usize) -> AgentsIntent {
    profiles
        .get(index)
        .map(|&row| row.clone())
        .map_or(AgentsIntent::SelectAllProfiles, AgentsIntent::SelectProfile)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::LazyLock;

    use iced::widget::container;
    use iced_test::simulator;
    use otty_agents::AgentId;
    use otty_app_theme::theme::ThemeManager;
    use otty_ui_kit::{size, spacing};

    use super::*;
    use crate::model::{AccountNumber, NeedFixViewModel};
    use crate::need::NeedAction;

    /// The profile and the account of the rows, which the rows borrow.
    static CODEX: LazyLock<Profile> = LazyLock::new(codex);
    static CHATGPT: LazyLock<Account> =
        LazyLock::new(crate::testing::chatgpt_login);

    fn codex() -> Profile {
        Profile::default_for(
            AgentId::new("codex"),
            "Codex",
            PathBuf::from("/home/user/.codex"),
        )
    }

    fn log_in_need() -> NeedViewModel {
        NeedViewModel {
            place: String::from("Codex"),
            plugin: None,
            title: String::from("needs login"),
            line: String::from("Nobody is logged in."),
            fix: Some(NeedFixViewModel {
                label: String::from("Log in"),
                action: Some(NeedAction::OpenPage(crate::testing::web_page(
                    "https://example.com/login",
                ))),
            }),
            extra: None,
        }
    }

    fn accounts_page() -> AllAccountsViewModel<'static> {
        AllAccountsViewModel {
            rows: vec![AccountTableRowViewModel {
                account: &CHATGPT,
                name: String::from("OpenAI (you@example.com)"),
                provider: String::from("OpenAI"),
                now: AccountNumber::word(
                    String::from("42 % used"),
                    SessionTone::Muted,
                ),
                is_hidden: false,
            }],
            needs: Vec::new(),
        }
    }

    fn profiles_page() -> AllProfilesViewModel<'static> {
        AllProfilesViewModel {
            rows: vec![ProfileTableRowViewModel {
                profile: &CODEX,
                name: String::from("Codex"),
                agent: String::from("Codex"),
                version: String::from("0.169.0"),
                today: String::from("needs login"),
                tone: SessionTone::Failed,
                is_hidden: false,
            }],
            needs: vec![log_in_need()],
        }
    }

    #[test]
    fn all_accounts_shows_its_table_and_a_row_opens_the_account() {
        let themes = ThemeManager::new();
        let palette = themes.current().ui();
        let mut ui = simulator(all_accounts(accounts_page(), palette));

        ui.find(i18n::t(Key::AgentsAllAccounts))
            .expect("the title should show");
        ui.find(i18n::t(Key::AgentsColumnProvider))
            .expect("the ProviderRef column should show");
        ui.find("42 % used").expect("the number should show");
        assert!(
            ui.find(i18n::t(Key::AgentsNeedsYou)).is_err(),
            "with no needs there is no to-do list"
        );
        ui.click("OpenAI").expect("the provider should show");

        let intents: Vec<AgentsIntent> = ui.into_messages().collect();
        assert_eq!(
            intents,
            vec![AgentsIntent::SelectAccount(crate::testing::chatgpt_login())]
        );
    }

    #[test]
    fn all_profiles_shows_its_needs_and_their_buttons_act() {
        let themes = ThemeManager::new();
        let palette = themes.current().ui();
        let mut ui = simulator(all_profiles(profiles_page(), palette));

        ui.find(i18n::t(Key::AgentsAllProfiles))
            .expect("the title should show");
        ui.find("0.169.0").expect("the version should show");
        ui.find(i18n::t(Key::AgentsNeedsYou))
            .expect("the to-do list should show");
        ui.find("Codex, needs login").expect("the need should show");
        ui.click("Log in").expect("the need's button should show");

        let intents: Vec<AgentsIntent> = ui.into_messages().collect();
        assert_eq!(
            intents,
            vec![AgentsIntent::FixNeed(NeedAction::OpenPage(
                crate::testing::web_page("https://example.com/login")
            ))]
        );
    }

    /// Issue 24 of spec 2026-11-23: the table is a card titled Accounts,
    /// the table inside its padding, and the needs a card under it.
    #[test]
    fn all_accounts_draws_its_table_and_its_needs_as_cards() {
        const WIDTH: f32 = 1000.0;
        let themes = ThemeManager::new();
        let palette = themes.current().ui();
        let vm = AllAccountsViewModel {
            needs: vec![log_in_need()],
            ..accounts_page()
        };
        let mut ui =
            simulator(container(all_accounts(vm, palette)).width(WIDTH));
        let left = (WIDTH - size::FORM) / 2.0;
        let right = (WIDTH + size::FORM) / 2.0;
        let at = |ui: &mut iced_test::Simulator<'_, AgentsIntent>,
                  label: &str| {
            ui.find(label).expect("the text should show").bounds()
        };

        let title = at(&mut ui, i18n::t(Key::AgentsSectionAccounts));
        let column = at(&mut ui, i18n::t(Key::AgentsFieldAccount));
        let now = at(&mut ui, "42 % used");
        let needs = at(&mut ui, i18n::t(Key::AgentsNeedsYou));
        let button = at(&mut ui, "Log in");

        assert!((title.x - (left + spacing::SPACE_5)).abs() < 0.5);
        assert!(column.x >= left + spacing::SPACE_5, "{column:?}");
        assert!(column.y >= title.y + title.height, "{column:?}");
        assert!(now.x + now.width <= right - spacing::SPACE_5, "{now:?}");
        assert!(
            now.y + now.height + spacing::SPACE_5 <= needs.y,
            "{now:?} over {needs:?}"
        );
        assert!(button.x + button.width <= right - spacing::SPACE_5);
    }

    #[test]
    fn a_profile_row_opens_its_dashboard() {
        let themes = ThemeManager::new();
        let palette = themes.current().ui();
        let mut ui = simulator(all_profiles(profiles_page(), palette));

        ui.click("0.169.0").expect("the version should show");

        let intents: Vec<AgentsIntent> = ui.into_messages().collect();
        assert_eq!(intents, vec![AgentsIntent::SelectProfile(codex())]);
    }

    /// What a press on the header button `from_end` places from the right
    /// end of the title line sends, on a page as wide as a form in the
    /// middle of a main area 1000 wide: 0 is "⋯", 1 Refresh.
    fn header_pressed(
        page: Element<'_, AgentsIntent>,
        title: &str,
        from_end: usize,
    ) -> Vec<AgentsIntent> {
        const WIDTH: f32 = 1000.0;
        let mut ui = simulator(container(page).width(WIDTH));
        let title = ui.find(title).expect("the title should show").bounds();
        let right_end = (WIDTH + size::FORM) / 2.0;
        let button = size::CONTROL_MD;
        let x = right_end
            - button / 2.0
            - from_end as f32
                * (button + super::super::page_header::BUTTON_GAP);

        ui.point_at(iced::Point::new(x, title.center_y()));
        let _ = ui.simulate(iced_test::simulator::click());

        ui.into_messages().collect()
    }

    /// "⋯" ends the line of the title, Refresh before it: "⋯" opens the
    /// menu of the page (Show hidden, Show Found by OTTY).
    #[test]
    fn the_header_ends_with_refresh_and_the_menu_of_the_page() {
        let themes = ThemeManager::new();
        let palette = themes.current().ui();
        let title = i18n::t(Key::AgentsAllAccounts);

        let menu =
            header_pressed(all_accounts(accounts_page(), palette), title, 0);
        let refresh =
            header_pressed(all_accounts(accounts_page(), palette), title, 1);
        let profiles = header_pressed(
            all_profiles(profiles_page(), palette),
            i18n::t(Key::AgentsAllProfiles),
            0,
        );

        assert_eq!(menu, vec![AgentsIntent::OpenAllAccountsMenu]);
        assert_eq!(refresh, vec![AgentsIntent::Refresh]);
        assert_eq!(profiles, vec![AgentsIntent::OpenAllProfilesMenu]);
    }

    /// Spec 2026-11-19, Decision 7: a right click on a row opens the menu
    /// of its account or profile.
    #[test]
    fn a_right_click_on_a_row_opens_its_menu() {
        let themes = ThemeManager::new();
        let palette = themes.current().ui();
        let right_click_on = |page: Element<'_, AgentsIntent>, label: &str| {
            let mut ui = simulator(page);
            let row = ui.find(label).expect("the row should show");
            ui.point_at(row.bounds().center());
            let _ = ui.simulate(crate::testing::right_click());
            ui.into_messages().collect::<Vec<_>>()
        };

        let account =
            right_click_on(all_accounts(accounts_page(), palette), "42 % used");
        let profile =
            right_click_on(all_profiles(profiles_page(), palette), "0.169.0");

        assert_eq!(
            account,
            vec![AgentsIntent::OpenAccountMenu(
                crate::testing::chatgpt_login()
            )]
        );
        assert_eq!(profile, vec![AgentsIntent::OpenProfileMenu(codex())]);
    }

    #[test]
    fn a_hidden_row_is_marked_hidden() {
        let themes = ThemeManager::new();
        let palette = themes.current().ui();
        let mut page = accounts_page();
        page.rows[0].now =
            AccountNumber::word(String::from("hidden"), SessionTone::Muted);
        page.rows[0].is_hidden = true;

        let mut ui = simulator(all_accounts(page, palette));

        ui.find("hidden").expect("the row should say it is hidden");
    }
}
