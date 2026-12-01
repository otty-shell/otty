//! The I/O of Plugins mode: the installed plugins, kept in OTTY's state
//! database, the catalog of the registry, and everything that changes
//! them, through `otty-plugin-releases`.
//!
//! [`SharedInstaller::open`] opens the installed plugins and the kept
//! catalog at start and [`SharedInstaller::plugins`] lists them for the
//! mode, a plugin whose version the kept catalog blocks marked so. Every
//! other function runs on a thread of its own, since it may reach the
//! registry, copy files or compile a plugin, and answers with a
//! [`PluginsIntent`](otty_app_plugins::PluginsIntent): [`read_catalog`]
//! reads the catalog at once and [`refresh_catalog`] at most once an
//! hour; [`find_in_catalog`] and
//! [`find_local`] find a plugin for the install dialog; [`install`],
//! [`set_part_on`] and [`remove`] change the installed plugins; [`check_update`] and [`check_updates_if_due`] check for newer
//! versions; [`reload`] reads the folder of a local plugin again and
//! [`reinstall`] installs the source of a broken plugin again. Before its
//! answer, each sends the steps the installer reaches as
//! [`PluginsIntent::Progressed`](otty_app_plugins::PluginsIntent::Progressed);
//! the daily update check sends none. OTTY installs no plugin by itself.
//! [`open_page`] opens the repository of a plugin in the user's browser.
//! [`PluginsWatch`] keeps the logs and the health of the running plugins
//! and of the plugin process, which change in the background: it gives the
//! mode a [`PluginsSnapshot`](otty_app_plugins::PluginsSnapshot) of them
//! when they changed, and Try again starts a paused part through it.
//! The binary only calls them and wraps the intent into its message.

mod browser;
mod installed;
#[cfg(test)]
mod testing;
mod watch;
mod work;

pub use browser::open_page;
pub use installed::{SharedInstaller, plugins_folder};
pub use watch::PluginsWatch;
pub use work::{
    check_update, check_updates_if_due, find_in_catalog, find_local, install,
    read_catalog, refresh_catalog, reinstall, reload, remove, set_part_on,
};
