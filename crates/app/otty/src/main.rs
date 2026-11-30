//! `otty`: the window frame of the OTTY app and everything that links
//! the features together.
//!
//! The frame is the header and the side panels around the main area. The
//! features (modes, tabs, terminal, containers, ...) fill its places; the
//! active mode decides which feature fills each one. Each feature is wired
//! here.

mod app;
mod dispatch;
mod frame;
mod guards;
mod keys;
mod language;
mod layout;
mod message;
mod screens;
mod startup;
mod subscription;
mod terminal_settings;
#[cfg(test)]
mod testing;
mod update;
mod view;

use std::sync::{Arc, OnceLock};

use env_logger::Env;
use iced::{Size, window};
use image::ImageFormat;
use otty_app_login_shell::PRINT_ENV_FLAG;
use otty_app_plugin_host::PLUGIN_HOST_FLAG;
use otty_app_state::Store;
use otty_app_theme::icons::APP_ICON_DATA;

use crate::app::{App, MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH};

/// Id of the app on Linux: the name of its `.desktop` and AppStream files
/// in `assets/packages/linux`. The desktop matches the window to the
/// `.desktop` file by this id, to show the OTTY name and icon in the taskbar.
#[cfg(target_os = "linux")]
const LINUX_APP_ID: &str = "run.otty.Otty";

fn main() -> iced::Result {
    // `otty --print-env` is run by the user's login shell, which OTTY asks
    // for the environment it gives its programs: it prints this process's
    // environment and ends, with no window and no log.
    if std::env::args().nth(1).as_deref() == Some(PRINT_ENV_FLAG) {
        std::process::exit(otty_app_login_shell::print_env());
    }

    env_logger::Builder::from_env(Env::default().default_filter_or("info"))
        .format_timestamp_millis()
        .init();

    // `otty --plugin-host` is the plugin process: it serves the window over
    // its stdin and stdout and never starts a window of its own.
    if std::env::args().nth(1).as_deref() == Some(PLUGIN_HOST_FLAG) {
        match otty_app_plugin_host::run() {
            Ok(code) => std::process::exit(code),
            Err(reason) => {
                log::error!("the plugin process stopped: {reason}");
                std::process::exit(1);
            },
        }
    }

    // The state store the window opened, kept for the copy at a clean
    // exit, which comes after the window is gone.
    let opened_store: Arc<OnceLock<Arc<Store>>> = Arc::default();
    let boot = {
        let opened_store = Arc::clone(&opened_store);
        move || {
            let (app, task) = App::new();
            opened_store.get_or_init(|| Arc::clone(&app.store));
            (app, task)
        }
    };

    let app = iced::application(boot, App::update, App::view)
        .title(App::title)
        .theme(App::theme)
        .antialiasing(true)
        .window(window::Settings {
            decorations: false,
            min_size: Some(Size {
                width: MIN_WINDOW_WIDTH,
                height: MIN_WINDOW_HEIGHT,
            }),
            icon: window::icon::from_file_data(
                APP_ICON_DATA,
                Some(ImageFormat::Png),
            )
            .ok(),
            #[cfg(target_os = "linux")]
            platform_specific: window::settings::PlatformSpecific {
                application_id: LINUX_APP_ID.to_owned(),
                ..Default::default()
            },
            ..window::Settings::default()
        })
        .resizable(true)
        .subscription(App::subscription);

    otty_ui_kit::fonts::register_variable_cjk_faces();

    let ran = otty_ui_kit::fonts::all_bytes()
        .into_iter()
        .fold(app, |app, bytes| app.font(bytes))
        .run();

    keep_state_backup(&opened_store);
    ran
}

/// Keep a copy of OTTY's state next to it at a clean exit, so a database
/// found damaged at a later start comes back from it. A copy that fails
/// keeps the one before and is only logged.
fn keep_state_backup(opened_store: &OnceLock<Arc<Store>>) {
    let Some(store) = opened_store.get() else {
        return;
    };

    if let Err(error) = store.keep_backup() {
        log::warn!("the copy of OTTY's state was not kept: {error}");
    }
}
