#[cfg(unix)]
use std::thread;
#[cfg(unix)]
use std::time::Duration;

#[cfg(unix)]
use otty_libterm::{
    TerminalBuilder, TerminalEvent, TerminalRequest, TerminalSize, pty,
};

#[cfg(not(unix))]
fn main() -> otty_libterm::Result<()> {
    eprintln!("This example is only supported on Unix platforms.");
    Ok(())
}

#[cfg(unix)]
fn main() -> otty_libterm::Result<()> {
    // 1. Spawn an interactive /bin/sh attached to a PTY.
    let size = TerminalSize {
        rows: 24,
        cols: 80,
        cell_width: 0,
        cell_height: 0,
    };

    let unix_builder = pty::local("/bin/sh")
        .with_arg("-i")
        .set_controling_tty_enable();

    let (mut terminal, handle, events) = TerminalBuilder::from(unix_builder)
        .with_size(size)
        .build()?;

    // 4. Send an echo first so we can render a snapshot before exiting.
    handle
        .send(TerminalRequest::WriteBytes(
            b"echo 'hello from otty-libterm'\n".to_vec(),
        ))
        .expect("request channel open");

    // 5. Drive the engine manually until the child process exits.
    loop {
        terminal.on_readable()?;

        if terminal.has_pending_output() {
            terminal.on_writable()?;
        }

        terminal.tick()?;

        while let Ok(event) = events.try_recv() {
            match event {
                TerminalEvent::SnapshotReady => {
                    // The event only tells that the screen changed; the
                    // newest snapshot is taken from the handle.
                    let Some(snapshot) = handle.take_snapshot() else {
                        continue;
                    };
                    let view = snapshot.view();
                    println!(
                        "snapshot updated: {}x{} ({} cells)",
                        view.size.columns,
                        view.size.screen_lines,
                        view.visible_cell_count
                    );

                    handle
                        .send(TerminalRequest::WriteBytes(b"exit\n".to_vec()))
                        .expect("request channel open");
                },
                TerminalEvent::ChildExit { status } => {
                    println!("Child process exited with: {status}");
                    return Ok(());
                },
                _ => {},
            }
        }

        thread::sleep(Duration::from_millis(10));
    }
}
