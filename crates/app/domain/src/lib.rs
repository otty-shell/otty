//! The types the OTTY app crates share: the modes, the saved launches, the
//! app commands, the shortcut names with their labels, and what one feature
//! hands to another, such as the machine of a tab, the parts of plugins
//! that are off, the parts to load with the manifest Plugins mode read or
//! the page a notification leads to; and how a folder is
//! written: short, as a terminal prompt writes it, by its name, and with `~`
//! for the home folder; and the order of text in a table, A to Z whatever
//! the case; and the web page OTTY may open in the browser, and why it
//! could not open; and a command written as one line for the user's shell.
//!
//! This crate has no iced, no I/O and no tokio, so the binary, every feature
//! and every helper crate may depend on it. Of the plugin crates it uses
//! only the plain values of `otty-plugin-types` and the manifest, which
//! have no engine.

pub mod commands;
pub mod exit_behavior;
pub mod folder_path;
pub mod keys;
pub mod mode;
pub mod place;
pub mod plugin_load;
pub mod plugins;
pub mod quick_launch;
pub mod shell_session;
pub mod shortcuts;
pub mod tab;
pub mod text_order;
pub mod web_page;
