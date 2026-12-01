//! The long-lived threads of the plugin process and of OTTY's side of it,
//! such as the one that reads what the process sends: each is named, so a
//! list of threads shows what it does.

use std::thread;

/// Starts `work` on a thread named `name`. A thread that can not start is
/// logged as "no thread `does`", since what it would do is missing then.
pub(crate) fn spawn_or_warn(
    name: &str,
    does: &str,
    work: impl FnOnce() + Send + 'static,
) {
    let started = thread::Builder::new().name(name.to_string()).spawn(work);

    if let Err(error) = started {
        log::warn!("no thread {does}: {error}");
    }
}
