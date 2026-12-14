pub(crate) mod account_page;
mod account_usage;
mod breakdown;
mod entry_icon;

mod left_panel;
mod limits;
mod main_area;
mod menus;
pub(crate) mod money;
pub(crate) mod needs;
mod numbers_card;
mod overview;
mod profile_page;
pub(crate) mod project;
mod projects_section;
mod read_by;
mod reset_time;
mod short_number;
pub(crate) mod source;
mod status_bar;
pub(crate) mod time_text;
mod tokens;
pub(crate) mod usage_block;
pub(crate) mod usage_groups;
mod user_need;
mod window_name;

pub(crate) use account_page::AccountPageViewModel;
pub(crate) use account_usage::AccountUsageViewModel;
pub(crate) use breakdown::{Breakdown, BreakdownLine};
pub(crate) use entry_icon::EntryIcon;
pub(crate) use left_panel::{
    AccountRowViewModel, AccountsSectionViewModel, AllRowViewModel,
    LeftPanelViewModel, ProfileRowViewModel, ProfilesSectionViewModel,
};
pub(crate) use limits::{
    CreditsViewModel, LimitsUsage, LimitsViewModel, RowFreshness,
    UsageRowViewModel,
};
pub(crate) use main_area::MainAreaViewModel;
pub(crate) use menus::{
    AccountMenuViewModel, FilterMenuViewModel, HiddenListMenuViewModel,
    MenuKind, MenuViewModel, NewSessionMenuViewModel, ProfileMenuViewModel,
    SessionMenuViewModel, UsagePeriodMenuViewModel,
};
#[cfg(test)]
pub(crate) use money::ApiPricesMarkViewModel;
pub(crate) use money::{
    MoneyKind, MoneyViewModel, OrganizationBillViewModel,
    SpentAtApiPricesViewModel,
};
#[cfg(test)]
pub(crate) use needs::{NeedFixViewModel, account_needs, profile_needs};
pub(crate) use needs::{NeedViewModel, open_page_label};
pub(crate) use numbers_card::{NumbersCard, account_card};
pub(crate) use overview::{
    AccountTableRowViewModel, AllAccountsViewModel, AllProfilesViewModel,
    ProfileTableRowViewModel,
};
pub(crate) use profile_page::ProfilePageViewModel;
#[cfg(test)]
pub(crate) use project::session_columns;
pub(crate) use project::{
    ProjectInfoViewModel, ProjectProfileViewModel, ProjectViewModel,
};
#[cfg(test)]
pub(crate) use projects_section::FilterChipViewModel;
pub(crate) use projects_section::{
    ProjectRowViewModel, ProjectSearchViewModel, ProjectsSectionViewModel,
};
pub(crate) use short_number::ShortNumber;
pub(crate) use status_bar::StatusBarViewModel;
pub(crate) use usage_block::{
    PeriodPicker, UsageBarViewModel, UsageBlockViewModel,
    UsageTableRowViewModel,
};

/// What stands for a number, a time or an amount that is not known.
pub(crate) const UNKNOWN: &str = "—";

/// What stands for money while the list prices it is counted at are not
/// read yet.
pub(crate) const NOT_READ_YET: &str = "…";

/// One fact of a list, such as the Profile facts of a profile page or the
/// facts of a session: its label and its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FactViewModel {
    /// What the fact is, such as "Plan".
    pub(crate) label: String,
    /// Its value, such as "Max".
    pub(crate) value: String,
    /// The plugin its value links to in Plugins mode, as "Read by"
    /// does.
    pub(crate) plugin: Option<String>,
}

impl FactViewModel {
    /// The fact `label` with its `value`.
    pub(crate) fn new(label: &str, value: String) -> Self {
        Self {
            label: label.to_string(),
            value,
            plugin: None,
        }
    }

    /// The fact `label` with its `value`, which opens the row of the
    /// plugin `plugin` in Plugins mode.
    pub(crate) fn linked(label: &str, value: String, plugin: String) -> Self {
        Self {
            label: label.to_string(),
            value,
            plugin: Some(plugin),
        }
    }
}
