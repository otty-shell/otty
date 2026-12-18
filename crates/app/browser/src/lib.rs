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
/// on Linux, `open` on macOS, `rundll32 url.dll,FileProtocolHandler` on
/// Windows. The error is why the opener could not be started; it is logged
/// too. An opener that starts but then fails is only logged, from a helper
/// thread that waits for it so it does not stay a zombie.
pub fn open(page: &WebPage) -> Result<(), PageOpenError> {
    let (program, args) = opener_for(std::env::consts::OS, page.address());

    let spawned = Command::new(program)
        .args(args)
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

/// Choose the system opener program and arguments for `os` and `address`.
/// On Windows `rundll32` passes the URL directly without `cmd.exe` parsing
/// characters such as `&`.
fn opener_for<'a>(os: &str, address: &'a str) -> (&'static str, Vec<&'a str>) {
    match os {
        "macos" => ("open", vec![address]),
        "windows" => ("rundll32", vec!["url.dll,FileProtocolHandler", address]),
        _ => ("xdg-open", vec![address]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_system_opener_for_each_supported_os() {
        let url = "https://example.com/?a=1&b=2";

        assert_eq!(opener_for("macos", url), ("open", vec![url]));
        assert_eq!(opener_for("linux", url), ("xdg-open", vec![url]));
        assert_eq!(
            opener_for("windows", url),
            ("rundll32", vec!["url.dll,FileProtocolHandler", url])
        );
    }
}
