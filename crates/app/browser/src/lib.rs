//! Opening a web page in the user's browser (issue 06 of spec
//! 2026-11-25-agents-review), such as the usage page of an account, the
//! repository of a plugin or the page of a port a container publishes.
//!
//! [`open`] takes only a [`WebPage`], an `http` or `https` address with a
//! host, so the opener never gets a `file:` path, another program's address
//! or one of its own arguments.

use std::process::{Command, Stdio};

use otty_app_domain::web_page::{PageOpenError, WebPage};

/// Open `page` in the user's browser with the system's opener: `xdg-open`
/// on Linux, `open` on macOS. The error is why the opener could not be
/// started; it is logged too. An opener that starts but then fails is only
/// logged, from a helper thread that waits for it so it does not stay a
/// zombie.
pub fn open(page: &WebPage) -> Result<(), PageOpenError> {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };

    let spawned = Command::new(program)
        .arg(page.address())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let mut child = spawned.map_err(|err| {
        log::warn!("opening {page} failed: cannot run {program}: {err}");
        PageOpenError::NotStarted {
            program: program.to_string(),
            reason: err.to_string(),
        }
    })?;

    std::thread::spawn(move || match child.wait() {
        Ok(status) if !status.success() => {
            log::warn!("{program} failed to open a page: {status}");
        },
        Ok(_) => {},
        Err(err) => log::warn!("{program} wait failed: {err}"),
    });

    Ok(())
}
