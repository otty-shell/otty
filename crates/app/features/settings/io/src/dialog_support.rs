//! Whether this Linux computer can show rfd's file dialog. rfd asks the
//! desktop portal's file chooser first and runs `zenity` when the portal
//! fails, and it answers "no file" both when the user gave up and when
//! neither could show a dialog. So OTTY looks before it asks: the portal's
//! file chooser on the session bus, and a `zenity` on the `PATH` that rfd
//! starts it with, OTTY's own.

use std::path::Path;
use std::time::Duration;

use iced::futures::FutureExt;
use iced::futures::channel::oneshot;
use iced::futures::future::{self, Either};
use otty_app_login_shell::find_on_path;

/// How long the portal may take to answer whether it has a file chooser.
/// A bus that does not answer in time counts as no file chooser.
const PORTAL_CHECK_TIMEOUT: Duration = Duration::from_secs(2);

/// The service of the desktop portal on the session bus.
const PORTAL_SERVICE: &str = "org.freedesktop.portal.Desktop";
/// The object of the desktop portal.
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
/// The interface of the portal's file chooser, which rfd calls.
const FILE_CHOOSER: &str = "org.freedesktop.portal.FileChooser";

/// Whether the desktop portal offers its file chooser. The portal offers
/// the interface only when a backend of the desktop implements it, so
/// reading its `version` fails without one. A bus that fails or does not
/// answer within [`PORTAL_CHECK_TIMEOUT`] counts as no file chooser.
pub(crate) async fn has_portal_file_chooser() -> bool {
    let asked = ask_portal().boxed();
    let timed_out = timer(PORTAL_CHECK_TIMEOUT).boxed();

    match future::select(asked, timed_out).await {
        Either::Left((has_it, _)) => has_it,
        _ => {
            log::warn!("the desktop portal did not answer in time");
            false
        },
    }
}

/// Whether `zenity`, rfd's fallback, can be run from OTTY's own `PATH`,
/// which rfd starts it with from OTTY's own folder.
pub(crate) fn has_zenity() -> bool {
    let path = std::env::var_os("PATH");

    find_on_path(path.as_deref(), Path::new("."), "zenity").is_some()
}

/// Ask the portal for the `version` of its file chooser.
async fn ask_portal() -> bool {
    let connection = match zbus::connection::Builder::session() {
        Ok(builder) => {
            builder.method_timeout(PORTAL_CHECK_TIMEOUT).build().await
        },
        Err(error) => Err(error),
    };
    let connection = match connection {
        Ok(connection) => connection,
        Err(error) => {
            log::warn!("no session bus for the file dialog: {error}");
            return false;
        },
    };

    let answer = connection
        .call_method(
            Some(PORTAL_SERVICE),
            PORTAL_PATH,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(FILE_CHOOSER, "version"),
        )
        .await;
    if let Err(error) = &answer {
        log::warn!("the desktop portal has no file chooser: {error}");
    }
    answer.is_ok()
}

/// A future that ends after `duration`, on a thread of its own, so the
/// check needs no timer of an async runtime.
async fn timer(duration: Duration) {
    let (done, wait) = oneshot::channel::<()>();

    std::thread::spawn(move || {
        std::thread::sleep(duration);
        let _ = done.send(());
    });

    let _ = wait.await;
}
