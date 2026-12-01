mod account_page;
pub(crate) mod blocks;
mod entry_icon;
pub(crate) mod left_panel;
mod limits;
pub(crate) mod main_area;
pub(crate) mod menus;
mod money;
pub(crate) mod needs;
mod overview;
mod page_header;
mod profile_page;
pub(crate) mod project;
mod projects_section;
pub(crate) mod status_bar;
pub(crate) mod usage_block;

#[cfg(feature = "test-ids")]
pub(crate) use projects_section::NEW_SESSION_BUTTON_ID;
