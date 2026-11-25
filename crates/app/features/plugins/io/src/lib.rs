//! The I/O of Plugins mode: the installed plugins in `plugins.json`
//! and everything that changes them, through `otty-plugin-releases`.
//!
//! [`SharedInstaller::open`] opens the installed plugins at start and
//! [`SharedInstaller::plugins`] lists them for the mode. Every other
//! function runs on a thread of its own, since it may reach GitHub, copy
//! files or compile a plugin, and answers with a
//! [`PluginsIntent`](otty_app_plugins::PluginsIntent): [`find_release`]
//! and [`find_local`] find a plugin for the install dialog; [`install`],
//! [`set_part_on`], [`remove`] and [`apply_update`] change the installed
//! plugins; [`check_update`] and [`check_updates_if_due`] check for newer
//! versions; [`reload`] reads the folder of a local plugin again and
//! [`reinstall`] installs the source of a broken plugin again. Before its
//! answer, each sends the steps the installer reaches as
//! [`PluginsIntent::Progressed`](otty_app_plugins::PluginsIntent::Progressed);
//! the daily update check sends none. OTTY installs no plugin by itself.
//! The binary only calls them and wraps the intent into its message.

mod installed;
mod work;

pub use installed::{SharedInstaller, places};
pub use work::{
    apply_update, check_update, check_updates_if_due, find_local, find_release,
    install, reinstall, reload, remove, set_part_on,
};
