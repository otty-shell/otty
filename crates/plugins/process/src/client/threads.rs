//! The threads that move the channel and watch the clock: one writes the
//! queued requests to the process, one reads what it sends, and one checks
//! the running requests against their deadlines. A write or a read that
//! fails ends the process at once, so no request waits for a process that
//! no longer hears it.

use std::io::{Read, Write};
use std::sync::Weak;
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};

use super::shared::Shared;
use crate::frame::{read_frame, write_frame};
use crate::message::{FromProcess, ToProcess};

/// How often the running requests are checked against their deadlines.
const WATCH_EVERY: Duration = Duration::from_millis(100);

/// Starts the thread that writes the queued requests to `writer`, in
/// order, until the queue is dropped with the process of `generation`. A
/// write that fails ends that process.
pub(super) fn write_requests(
    mut writer: Box<dyn Write + Send>,
    shared: Weak<Shared>,
    generation: u64,
) -> Sender<ToProcess> {
    let (queue, requests) = mpsc::channel::<ToProcess>();

    let started = thread::Builder::new()
        .name("otty-plugin-requests".to_string())
        .spawn(move || {
            for message in requests {
                let Err(error) = write_frame(&mut writer, &message) else {
                    continue;
                };
                if let Some(shared) = shared.upgrade() {
                    let reason =
                        format!("a request could not reach it: {error}");
                    shared.ended(generation, reason);
                }
                return;
            }
        });

    if let Err(error) = started {
        log::warn!("no thread writes to the plugin process: {error}");
    }
    queue
}

/// Starts the thread that reads what the process of `generation` sends,
/// until it ends.
pub(super) fn read_answers(
    shared: Weak<Shared>,
    generation: u64,
    mut reader: Box<dyn Read + Send>,
) {
    let started = thread::Builder::new()
        .name("otty-plugin-answers".to_string())
        .spawn(move || {
            loop {
                let message = read_frame::<FromProcess>(&mut reader);
                let Some(shared) = shared.upgrade() else {
                    return;
                };

                match message {
                    Ok(Some(message)) => shared.route(generation, message),
                    Ok(None) => {
                        shared.ended(generation, "it ended".to_string());
                        return;
                    },
                    Err(error) => {
                        shared.ended(generation, error.to_string());
                        return;
                    },
                }
            }
        });

    if let Err(error) = started {
        log::warn!("no thread reads the plugin process: {error}");
    }
}

/// Starts the thread that checks the running requests against their
/// deadlines while the process is used.
pub(super) fn watch_deadlines(shared: Weak<Shared>) {
    let started = thread::Builder::new()
        .name("otty-plugin-watch".to_string())
        .spawn(move || {
            loop {
                thread::sleep(WATCH_EVERY);
                let Some(shared) = shared.upgrade() else {
                    return;
                };

                shared.check_deadlines(Instant::now());
            }
        });

    if let Err(error) = started {
        log::warn!("no thread watches the plugin process: {error}");
    }
}
