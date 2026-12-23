pub mod builder;
pub mod channel;
mod latest_snapshot;
pub mod options;
pub mod size;
pub mod surface_actor;

use std::collections::VecDeque;
use std::io::ErrorKind;
use std::process::ExitStatus;
use std::time::{Duration, Instant};

use cursor_icon::CursorIcon;
use flume::{Receiver, Sender, TrySendError};
use log::debug;
use options::TerminalOptions;

use crate::Result;
use crate::escape::{
    Action, CursorShape, CursorStyle, EscapeParser, Hyperlink,
};
use crate::pty::{Pollable, Session, SessionError};
use crate::surface::{
    BlockKey, Point, Scroll, SelectionType, Side, SurfaceActor, SurfaceModel,
};
use crate::terminal::channel::{TerminalEvents, TerminalHandle};
use crate::terminal::latest_snapshot::LatestSnapshot;
use crate::terminal::size::TerminalSize;
use crate::terminal::surface_actor::TerminalSurfaceActor;

const DEFAULT_READ_BUFFER_CAPACITY: usize = 1024;

const MAX_SYNC_ACTIONS: usize = 10_000;

const SYNC_TIMEOUT: Duration = Duration::from_millis(10);

const IDLE_TICK: Duration = Duration::from_millis(10);

/// Events emitted by terminal implementations to interested clients.
pub enum TerminalEvent {
    /// The in-memory surface contents have changed.
    ///
    /// The event carries no snapshot: a snapshot is a full screen copy, and
    /// only the newest one is kept. Take it with
    /// [`TerminalHandle::take_snapshot`].
    SnapshotReady,
    /// The child process attached to the PTY has exited.
    ChildExit { status: ExitStatus },
    /// The terminal's window or tab title has changed.
    TitleChanged { title: String },
    /// Reset the terminal's window or tab title to its default value.
    ResetTitle,
    /// An audible bell was requested by the remote application.
    Bell,
    /// The visual shape of the cursor has changed.
    CursorShapeChanged { shape: CursorShape },
    /// The cursor style (e.g. blinking mode) has changed.
    CursorStyleChanged { style: Option<CursorStyle> },
    /// The pointing device cursor/icon has changed.
    CursorIconChanged { icon: CursorIcon },
    /// The currently active hyperlink under the cursor has changed.
    Hyperlink { link: Option<Hyperlink> },
}

/// Commands that the runtime understands for mutating the terminal state.
#[derive(Debug, Clone)]
pub enum TerminalRequest {
    /// Write raw bytes into the PTY.
    WriteBytes(Vec<u8>),
    /// Resize the PTY/session.
    Resize(TerminalSize),
    /// Scroll the display viewport.
    ScrollDisplay(Scroll),
    /// Initialize the selection range on the surface.
    StartSelection {
        ty: SelectionType,
        point: Point,
        direction: Side,
    },
    /// Update the active selection range on the surface.
    UpdateSelection { point: Point, direction: Side },
    /// Fold the block with this key, or unfold it when it is folded.
    ToggleBlockFold { block_key: BlockKey },
    /// Close the session and terminate the event loop.
    Shutdown,
}

pub(crate) struct SyncState {
    active: bool,
    buffer: Vec<Action>,
    deadline: Option<Instant>,
}

impl SyncState {
    /// Create a new sync state with a fresh deadline.
    fn new() -> Self {
        let mut state = Self {
            active: false,
            buffer: Vec::with_capacity(MAX_SYNC_ACTIONS),
            deadline: None,
        };
        state.refresh_deadline();
        state
    }

    /// Enter synchronized-update mode, buffering subsequent actions.
    fn begin(&mut self) {
        self.active = true;
        self.buffer.clear();
        self.refresh_deadline();
    }

    /// End synchronized-update mode and drain buffered actions.
    fn end(&mut self) -> Vec<Action> {
        self.active = false;
        self.refresh_deadline();
        std::mem::take(&mut self.buffer)
    }

    /// Cancel synchronized-update mode and drain buffered actions.
    fn cancel(&mut self) -> Vec<Action> {
        self.active = false;
        self.refresh_deadline();
        std::mem::take(&mut self.buffer)
    }

    /// Try to push a new action into the sync buffer.
    ///
    /// Returns the action back on overflow so that callers can fall back to
    /// immediate processing.
    #[allow(clippy::result_large_err)]
    fn push(&mut self, action: Action) -> std::result::Result<(), Action> {
        if self.buffer.len() >= MAX_SYNC_ACTIONS {
            return Err(action);
        }

        self.buffer.push(action);
        self.refresh_deadline();
        Ok(())
    }

    /// Check whether synchronized-update mode is currently active.
    fn is_active(&self) -> bool {
        self.active
    }

    /// Check whether the current deadline has expired.
    fn is_expired(&self) -> bool {
        self.deadline
            .is_some_and(|deadline| Instant::now() > deadline)
    }

    /// Refresh the internal deadline based on the current mode.
    fn refresh_deadline(&mut self) {
        let timeout = if self.active { SYNC_TIMEOUT } else { IDLE_TICK };
        self.deadline = Some(Instant::now() + timeout);
    }
}

/// High level engine that connects a PTY session with the escape parser and
/// in-memory surface model.
pub struct TerminalEngine<P, E, S> {
    session: P,
    parser: E,
    surface: S,
    size: TerminalSize,
    read_buffer: Vec<u8>,
    exit_status: Option<ExitStatus>,
    event_tx: Sender<TerminalEvent>,
    request_rx: Receiver<TerminalRequest>,
    pending_input: VecDeque<u8>,
    pending_requests: VecDeque<TerminalRequest>,
    events: VecDeque<TerminalEvent>,
    latest_snapshot: LatestSnapshot,
    sync_state: SyncState,
    /// The session was closed by a `Shutdown` request, so later requests
    /// are dropped.
    closed: bool,
}

impl<P, E, S> TerminalEngine<P, E, S>
where
    P: Session,
    E: EscapeParser,
    S: SurfaceActor + SurfaceModel,
{
    pub fn new(
        session: P,
        parser: E,
        surface: S,
        options: TerminalOptions,
    ) -> Result<(Self, TerminalHandle, TerminalEvents)> {
        let (event_tx, event_rx, request_tx, request_rx) =
            channel::build_channels(&options.channel_config);

        let handle = TerminalHandle::new(request_tx);
        let latest_snapshot = handle.latest_snapshot();
        let events = TerminalEvents::new(event_rx);

        let mut read_buffer = vec![
            0u8;
            options
                .read_buffer_capacity
                .max(DEFAULT_READ_BUFFER_CAPACITY)
        ];
        if read_buffer.is_empty() {
            read_buffer.resize(DEFAULT_READ_BUFFER_CAPACITY, 0);
        }

        Ok((
            Self {
                session,
                parser,
                surface,
                read_buffer,
                size: TerminalSize::default(),
                exit_status: None,
                event_tx,
                request_rx,
                pending_input: VecDeque::new(),
                pending_requests: VecDeque::new(),
                events: VecDeque::new(),
                latest_snapshot,
                sync_state: SyncState::new(),
                closed: false,
            },
            handle,
            events,
        ))
    }

    /// Push a request into the engine for processing.
    pub fn queue_request(&mut self, request: TerminalRequest) -> Result<()> {
        self.pending_requests.push_back(request);
        Ok(())
    }

    /// Process readable PTY data and emit any resulting events.
    pub fn on_readable(&mut self) -> Result<bool> {
        self.process_pending_requests()?;

        let mut updated = false;

        loop {
            match self.session.read(self.read_buffer.as_mut_slice()) {
                Ok(0) => break,
                Ok(count) => {
                    let chunk = &self.read_buffer[..count];
                    let parser = &mut self.parser;
                    let surface = &mut self.surface;
                    {
                        let mut actor = TerminalSurfaceActor {
                            surface,
                            events: &mut self.events,
                            pending_input: &mut self.pending_input,
                            sync_state: &mut self.sync_state,
                        };
                        parser.advance(chunk, &mut actor);
                        let _ = actor.flush_sync_timeout();
                    }
                    updated = true;
                },
                Err(SessionError::IO(err))
                    if err.kind() == ErrorKind::Interrupted =>
                {
                    continue;
                },
                Err(SessionError::IO(err))
                    if err.kind() == ErrorKind::WouldBlock =>
                {
                    break;
                },
                Err(SessionError::IO(ref err))
                    if is_session_closed_error(err) =>
                {
                    self.capture_exit()?;
                    break;
                },
                Err(err) => return Err(err.into()),
            }
        }

        if updated {
            self.emit_snapshot()?;
        }

        self.capture_exit()?;

        self.flush_event_queue()?;

        Ok(updated)
    }

    /// Flush any buffered PTY output.
    pub fn on_writable(&mut self) -> Result<bool> {
        self.process_pending_requests()?;
        self.flush_pending_input()?;
        self.flush_event_queue()?;
        Ok(!self.pending_input.is_empty())
    }

    /// Handle periodic maintenance ticks (e.g. sync-mode timeouts).
    pub fn tick(&mut self) -> Result<()> {
        self.process_pending_requests()?;

        let flushed = {
            let mut actor = TerminalSurfaceActor {
                surface: &mut self.surface,
                events: &mut self.events,
                pending_input: &mut self.pending_input,
                sync_state: &mut self.sync_state,
            };
            actor.flush_sync_timeout()
        };

        if flushed {
            self.emit_snapshot()?;
        }

        self.capture_exit()?;

        self.flush_event_queue()?;

        Ok(())
    }

    /// Return whether there is buffered output waiting to be written.
    pub fn has_pending_output(&self) -> bool {
        !self.pending_input.is_empty()
            || self
                .pending_requests
                .iter()
                .any(|req| matches!(req, TerminalRequest::WriteBytes(_)))
    }

    /// Inspect the active terminal geometry.
    pub fn size(&self) -> TerminalSize {
        self.size
    }

    /// Deadline for the next maintenance tick, based on sync mode.
    pub fn next_deadline(&self) -> Option<Instant> {
        self.sync_state.deadline
    }

    pub fn check_child_exit(&mut self) -> Result<Option<ExitStatus>> {
        self.capture_exit()
    }

    fn process_pending_requests(&mut self) -> Result<()> {
        while let Ok(request) = self.request_rx.try_recv() {
            self.pending_requests.push_back(request);
        }

        while let Some(request) = self.pending_requests.pop_front() {
            self.process_request(request)?;
        }
        Ok(())
    }

    pub fn process_request(&mut self, request: TerminalRequest) -> Result<()> {
        use TerminalRequest::*;

        // A closed session can take nothing more, such as the resize of a
        // tab that is being closed.
        if self.closed {
            return Ok(());
        }

        match request {
            WriteBytes(bytes) => {
                debug!(
                    "terminal request write {} bytes: {:02X?} (utf8={})",
                    bytes.len(),
                    bytes,
                    String::from_utf8_lossy(&bytes)
                );
                self.enqueue_input(bytes);
                self.flush_pending_input()?;
            },
            Resize(size) => self.resize(size)?,
            ScrollDisplay(direction) => {
                self.surface.scroll_display(direction);
                self.emit_snapshot()?;
            },
            StartSelection {
                ty,
                point,
                direction,
            } => {
                self.surface.start_selection(ty, point, direction);
                self.emit_snapshot()?;
            },
            UpdateSelection { point, direction } => {
                self.surface.update_selection(point, direction);
                self.emit_snapshot()?;
            },
            ToggleBlockFold { block_key } => {
                self.surface.toggle_block_fold(block_key);
                self.emit_snapshot()?;
            },
            Shutdown => {
                let _ = self.close();
                self.closed = true;
            },
        }

        Ok(())
    }

    /// Flush buffered output into the PTY session.
    fn flush_pending_input(&mut self) -> Result<()> {
        while !self.pending_input.is_empty() {
            let chunk = {
                let slice = self.pending_input.make_contiguous();
                slice.to_vec()
            };

            if chunk.is_empty() {
                break;
            }

            let total = chunk.len();
            let written = self.write(&chunk)?;

            if written == 0 {
                break;
            }

            self.pending_input
                .drain(0..written.min(self.pending_input.len()));

            if written < total {
                break;
            }
        }

        Ok(())
    }

    /// Write a chunk of bytes to the PTY session.
    fn write(&mut self, bytes: &[u8]) -> Result<usize> {
        let mut written = 0usize;
        let total = bytes.len();
        debug!(
            "session write attempt {} bytes: {:02X?} (utf8={})",
            total,
            bytes,
            String::from_utf8_lossy(bytes)
        );

        while written < bytes.len() {
            match self.session.write(&bytes[written..]) {
                Ok(0) => break,
                Ok(count) => written += count,
                Err(SessionError::IO(err))
                    if err.kind() == ErrorKind::Interrupted =>
                {
                    continue;
                },
                Err(SessionError::IO(err))
                    if err.kind() == ErrorKind::WouldBlock =>
                {
                    break;
                },
                Err(err) => return Err(err.into()),
            }
        }

        debug!("session write completed {written}/{total} bytes");
        Ok(written)
    }

    /// Request a PTY resize and mirror the new geometry in the surface model.
    fn resize(&mut self, size: TerminalSize) -> Result<()> {
        self.session.resize(size.into())?;
        self.surface.resize(size);
        self.size = size;
        self.emit_snapshot()
    }

    /// Terminate the session and return the reported exit status code.
    fn close(&mut self) -> Result<i32> {
        let code = self.session.close()?;
        let status = to_exit_status(code);
        self.emit_child_exit(status)?;
        self.exit_status = Some(status);
        Ok(code)
    }

    fn capture_exit(&mut self) -> Result<Option<ExitStatus>> {
        match self.session.try_get_child_exit_status() {
            Ok(Some(status)) => {
                self.exit_status = Some(status);
                self.emit_child_exit(status)?;
                Ok(self.exit_status)
            },
            Ok(None) => Ok(None),
            Err(SessionError::IO(err))
                if err.kind() == ErrorKind::WouldBlock =>
            {
                Ok(None)
            },
            Err(SessionError::IO(err))
                if err.kind() == ErrorKind::Interrupted =>
            {
                Ok(None)
            },
            Err(err) => Err(err.into()),
        }
    }

    fn enqueue_input(&mut self, data: Vec<u8>) {
        if data.is_empty() {
            return;
        }
        self.pending_input.extend(data);
    }

    /// Publish the current surface as the newest snapshot.
    ///
    /// A snapshot is a full screen copy, so only the newest one is kept. The
    /// consumer is told about it once, until it takes the snapshot.
    fn emit_snapshot(&mut self) -> Result<()> {
        let snapshot = self.surface.snapshot_owned();
        self.surface.reset_damage();

        let consumer_has_to_be_told = self.latest_snapshot.publish(snapshot);
        if consumer_has_to_be_told {
            self.events.push_back(TerminalEvent::SnapshotReady);
        }

        Ok(())
    }

    fn emit_child_exit(&mut self, status: ExitStatus) -> Result<()> {
        self.events.push_back(TerminalEvent::ChildExit { status });
        Ok(())
    }

    fn flush_event_queue(&mut self) -> Result<()> {
        while let Some(event) = self.events.pop_front() {
            let Err(err) = self.event_tx.try_send(event) else {
                continue;
            };

            match err {
                TrySendError::Full(event) => {
                    // Keep the event so a later flush can send it.
                    self.events.push_front(event);
                    return Err(crate::Error::EventChannelFull);
                },
                _ => return Err(crate::Error::EventChannelClosed),
            }
        }

        Ok(())
    }
}

impl<P, E, S> TerminalEngine<P, E, S>
where
    P: Session + Pollable,
    E: EscapeParser,
    S: SurfaceActor + SurfaceModel,
{
    /// Register the underlying session with a mio registry.
    pub fn register_session(
        &mut self,
        registry: &mio::Registry,
        interest: mio::Interest,
        io_token: mio::Token,
        child_token: mio::Token,
    ) -> Result<()> {
        self.session
            .register(registry, interest, io_token, child_token)?;
        Ok(())
    }

    /// Update registered interest for the session handles.
    pub fn reregister_session(
        &mut self,
        registry: &mio::Registry,
        interest: mio::Interest,
        io_token: mio::Token,
        child_token: mio::Token,
    ) -> Result<()> {
        self.session
            .reregister(registry, interest, io_token, child_token)?;
        Ok(())
    }

    /// Deregister the session handles from the mio registry.
    pub fn deregister_session(
        &mut self,
        registry: &mio::Registry,
    ) -> Result<()> {
        self.session.deregister(registry)?;
        Ok(())
    }
}

/// Build the status of a child that exited on its own with `code`.
fn to_exit_status(code: i32) -> ExitStatus {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        // A raw wait status keeps the exit code in its second byte and the
        // signal that killed the child in its low bits, the same on Linux
        // and macOS. The low bits stay zero: the child was not killed.
        ExitStatusExt::from_raw((code & 0xff) << 8)
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::ExitStatusExt;
        ExitStatusExt::from_raw(code as u32)
    }
}

#[cfg(unix)]
fn is_session_closed_error(err: &std::io::Error) -> bool {
    const EIO_RAW: i32 = 5;
    err.kind() == ErrorKind::UnexpectedEof
        || err.raw_os_error() == Some(EIO_RAW)
}

#[cfg(not(unix))]
fn is_session_closed_error(err: &std::io::Error) -> bool {
    err.kind() == ErrorKind::UnexpectedEof
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surface::{SnapshotDamage, Surface, SurfaceConfig, SurfaceMode};
    use crate::terminal::channel::ChannelConfig;
    #[cfg(unix)]
    use crate::tests::EioSession;
    use crate::tests::{
        ClosingSession, FakeSession, PartialSession, StubParser,
        assert_snapshot, collect_events, exit_ok,
    };
    use crate::{DefaultParser, Error};

    #[test]
    fn partial_writes_keep_pending_output_until_drained() -> Result<()> {
        let session = PartialSession::with_behavior(4, true);
        let parser = StubParser::default();
        let surface =
            Surface::new(SurfaceConfig::default(), &TerminalSize::default());

        let (mut engine, _handle, _events) = TerminalEngine::new(
            session,
            parser,
            surface,
            TerminalOptions {
                channel_config: ChannelConfig::bounded(16),
                ..TerminalOptions::default()
            },
        )?;

        engine
            .queue_request(TerminalRequest::WriteBytes(b"abcdefgh".to_vec()))?;

        assert!(engine.has_pending_output());

        let pending_after_first = engine.on_writable()?;
        assert!(pending_after_first);
        assert_eq!(engine.session.writes.len(), 1);
        assert_eq!(engine.session.writes[0], b"abcd");
        assert_eq!(engine.pending_input.len(), 4);
        assert!(engine.has_pending_output());

        engine.session.blocked = false;
        let pending_after_second = engine.on_writable()?;
        assert!(!pending_after_second);
        assert_eq!(engine.session.writes.len(), 2);
        assert_eq!(engine.session.writes[1], b"efgh");
        assert!(engine.pending_input.is_empty());
        assert!(!engine.has_pending_output());

        Ok(())
    }

    #[test]
    fn has_pending_output_includes_queued_write_request() -> Result<()> {
        let session = PartialSession::with_behavior(4, true);
        let parser = StubParser::default();
        let surface =
            Surface::new(SurfaceConfig::default(), &TerminalSize::default());

        let (mut engine, handle, _events) = TerminalEngine::new(
            session,
            parser,
            surface,
            TerminalOptions::default(),
        )?;

        handle
            .send(TerminalRequest::WriteBytes(b"long-payload".to_vec()))
            .expect("request channel open");

        engine.process_pending_requests()?;
        assert!(engine.has_pending_output());

        engine.session.blocked = false;
        engine.on_writable()?;
        engine.session.blocked = false;
        engine.on_writable()?;
        assert!(!engine.has_pending_output());

        Ok(())
    }

    #[test]
    fn emits_snapshot_before_child_exit() -> Result<()> {
        let session = FakeSession::with_reads(vec![b"data".to_vec()])
            .with_exit(exit_ok());
        let parser = StubParser::with_actions(vec![Action::Print('a')]);
        let surface =
            Surface::new(SurfaceConfig::default(), &TerminalSize::default());
        let options = TerminalOptions {
            channel_config: ChannelConfig::default(),
            ..TerminalOptions::default()
        };
        let (mut engine, handle, events) =
            TerminalEngine::new(session, parser, surface, options)?;

        engine.on_readable()?;

        let first = events.recv().expect("first event");
        assert!(matches!(first, TerminalEvent::SnapshotReady));
        assert_snapshot(
            handle.take_snapshot().expect("the announced snapshot"),
        );

        let second = events.recv().expect("second event");
        assert!(matches!(second, TerminalEvent::ChildExit { .. }));

        Ok(())
    }

    #[test]
    fn bounded_event_channel_surfaces_backpressure() {
        let session = FakeSession::with_reads(vec![b"payload".to_vec()])
            .with_exit(exit_ok());
        let parser = StubParser::with_actions(vec![Action::Print('x')]);
        let surface =
            Surface::new(SurfaceConfig::default(), &TerminalSize::default());
        let options = TerminalOptions {
            channel_config: ChannelConfig {
                event_capacity: Some(1),
                request_capacity: None,
            },
            ..TerminalOptions::default()
        };

        let (mut engine, _handle, _events) =
            TerminalEngine::new(session, parser, surface, options)
                .expect("construct engine");

        let err = engine.on_readable().expect_err("channel backpressure");
        assert!(matches!(err, Error::EventChannelFull));
    }

    #[test]
    fn full_event_channel_keeps_the_event_for_a_later_flush() -> Result<()> {
        let session = FakeSession::with_reads(vec![b"payload".to_vec()])
            .with_exit(exit_ok());
        let parser = StubParser::with_actions(vec![Action::Print('x')]);
        let surface =
            Surface::new(SurfaceConfig::default(), &TerminalSize::default());
        let options = TerminalOptions {
            channel_config: ChannelConfig {
                event_capacity: Some(1),
                request_capacity: None,
            },
            ..TerminalOptions::default()
        };
        let (mut engine, _handle, events) =
            TerminalEngine::new(session, parser, surface, options)?;

        let err = engine.on_readable().expect_err("channel backpressure");
        assert!(matches!(err, Error::EventChannelFull));
        assert_eq!(engine.events.len(), 1);

        let first = events.recv().expect("snapshot announcement");
        assert!(matches!(first, TerminalEvent::SnapshotReady));

        engine.flush_event_queue()?;

        let second = events.recv().expect("child exit after retry");
        assert!(matches!(second, TerminalEvent::ChildExit { .. }));
        assert!(engine.events.is_empty());

        Ok(())
    }

    #[test]
    fn closed_event_channel_is_reported() -> Result<()> {
        let session = FakeSession::with_reads(vec![b"payload".to_vec()]);
        let parser = StubParser::with_actions(vec![Action::Print('x')]);
        let surface =
            Surface::new(SurfaceConfig::default(), &TerminalSize::default());
        let (mut engine, _handle, events) = TerminalEngine::new(
            session,
            parser,
            surface,
            TerminalOptions::default(),
        )?;
        drop(events);

        let err = engine.on_readable().expect_err("closed channel");

        assert!(matches!(err, Error::EventChannelClosed));

        Ok(())
    }

    #[test]
    fn snapshots_without_a_consumer_keep_only_the_newest() -> Result<()> {
        let session = FakeSession::default();
        let parser = StubParser::default();
        let surface =
            Surface::new(SurfaceConfig::default(), &TerminalSize::default());
        let (mut engine, handle, events) = TerminalEngine::new(
            session,
            parser,
            surface,
            TerminalOptions::default(),
        )?;

        for ch in ['a', 'b', 'c'] {
            engine.surface.print(ch);
            engine.emit_snapshot()?;
            engine.flush_event_queue()?;
        }

        let collected = collect_events(&events);
        assert_eq!(collected.len(), 1);
        assert!(matches!(
            collected.first(),
            Some(TerminalEvent::SnapshotReady)
        ));

        let snapshot = handle.take_snapshot().expect("the newest snapshot");
        let view = snapshot.view();
        assert_eq!(view.cells[0].cell.c, 'a');
        assert_eq!(view.cells[1].cell.c, 'b');
        assert_eq!(view.cells[2].cell.c, 'c');
        assert!(handle.take_snapshot().is_none());

        Ok(())
    }

    #[test]
    fn snapshot_emitted_after_the_consumer_took_one_is_announced_again()
    -> Result<()> {
        let session = FakeSession::default();
        let parser = StubParser::default();
        let surface =
            Surface::new(SurfaceConfig::default(), &TerminalSize::default());
        let (mut engine, handle, events) = TerminalEngine::new(
            session,
            parser,
            surface,
            TerminalOptions::default(),
        )?;

        engine.surface.print('a');
        engine.emit_snapshot()?;
        engine.flush_event_queue()?;
        let first = events.recv().expect("first announcement");
        assert!(matches!(first, TerminalEvent::SnapshotReady));
        assert!(handle.take_snapshot().is_some());
        assert!(collect_events(&events).is_empty());

        engine.surface.print('b');
        engine.emit_snapshot()?;
        engine.flush_event_queue()?;

        let second = events.recv().expect("second announcement");
        assert!(matches!(second, TerminalEvent::SnapshotReady));
        let snapshot = handle.take_snapshot().expect("the second snapshot");
        assert_eq!(snapshot.view().cells[1].cell.c, 'b');
        assert!(collect_events(&events).is_empty());

        Ok(())
    }

    #[test]
    fn announcement_whose_snapshot_was_already_taken_finds_nothing()
    -> Result<()> {
        let session = FakeSession::default();
        let parser = StubParser::default();
        let surface =
            Surface::new(SurfaceConfig::default(), &TerminalSize::default());
        let (mut engine, handle, events) = TerminalEngine::new(
            session,
            parser,
            surface,
            TerminalOptions::default(),
        )?;

        // The consumer takes the first snapshot before it reads the
        // announcement, so the next snapshot is announced as well.
        engine.surface.print('a');
        engine.emit_snapshot()?;
        assert!(handle.take_snapshot().is_some());
        engine.surface.print('b');
        engine.emit_snapshot()?;
        engine.flush_event_queue()?;

        let collected = collect_events(&events);
        assert_eq!(collected.len(), 2);

        // The first announcement is served with the newest snapshot; nothing
        // is left for the second one.
        let snapshot = handle.take_snapshot().expect("the newest snapshot");
        assert_eq!(snapshot.view().cells[1].cell.c, 'b');
        assert!(handle.take_snapshot().is_none());

        Ok(())
    }

    #[test]
    fn snapshot_emitted_after_the_previous_was_taken_keeps_its_own_damage()
    -> Result<()> {
        let session = FakeSession::default();
        let parser = StubParser::default();
        let surface =
            Surface::new(SurfaceConfig::default(), &TerminalSize::default());
        let (mut engine, handle, _events) = TerminalEngine::new(
            session,
            parser,
            surface,
            TerminalOptions::default(),
        )?;

        engine.surface.print('a');
        engine.emit_snapshot()?;
        assert!(handle.take_snapshot().is_some());

        engine.surface.print('b');
        engine.emit_snapshot()?;

        let snapshot = handle.take_snapshot().expect("the second snapshot");
        assert!(matches!(snapshot.view().damage, SnapshotDamage::Partial(_)));

        Ok(())
    }

    #[test]
    fn snapshot_that_replaces_an_untaken_one_reports_full_damage() -> Result<()>
    {
        let session = FakeSession::default();
        let parser = StubParser::default();
        let surface =
            Surface::new(SurfaceConfig::default(), &TerminalSize::default());
        let (mut engine, handle, _events) = TerminalEngine::new(
            session,
            parser,
            surface,
            TerminalOptions::default(),
        )?;

        // Take the first snapshot so the surface starts from clean damage.
        engine.emit_snapshot()?;
        assert!(handle.take_snapshot().is_some());

        // Nobody takes the snapshot with 'a', so the snapshot with 'b'
        // replaces it and has to cover the lines that only the dropped
        // snapshot reported.
        engine.surface.print('a');
        engine.emit_snapshot()?;
        engine.surface.print('b');
        engine.emit_snapshot()?;

        let snapshot = handle.take_snapshot().expect("the newest snapshot");
        assert_eq!(snapshot.view().cells[1].cell.c, 'b');
        assert_eq!(snapshot.view().damage, &SnapshotDamage::Full);

        Ok(())
    }

    #[test]
    fn untaken_snapshot_is_replaced_and_still_comes_before_child_exit()
    -> Result<()> {
        let session = FakeSession::with_reads(vec![b"data".to_vec()])
            .with_exit(exit_ok());
        let parser = StubParser::with_actions(vec![Action::Print('b')]);
        let surface =
            Surface::new(SurfaceConfig::default(), &TerminalSize::default());
        let (mut engine, handle, events) = TerminalEngine::new(
            session,
            parser,
            surface,
            TerminalOptions::default(),
        )?;

        engine.surface.print('a');
        engine.emit_snapshot()?;
        engine.flush_event_queue()?;
        engine.on_readable()?;

        let collected = collect_events(&events);
        assert_eq!(collected.len(), 2);
        assert!(matches!(
            collected.first(),
            Some(TerminalEvent::SnapshotReady)
        ));
        let snapshot = handle.take_snapshot().expect("the newest snapshot");
        assert_eq!(snapshot.view().cells[1].cell.c, 'b');
        assert!(matches!(
            collected.last(),
            Some(TerminalEvent::ChildExit { .. })
        ));

        Ok(())
    }

    #[test]
    fn handle_requests_flow_into_engine() -> Result<()> {
        let session = FakeSession::default();
        let parser = StubParser::default();
        let surface =
            Surface::new(SurfaceConfig::default(), &TerminalSize::default());
        let (mut engine, handle, events) = TerminalEngine::new(
            session,
            parser,
            surface,
            TerminalOptions::default(),
        )?;

        handle
            .send(TerminalRequest::Resize(TerminalSize::default()))
            .expect("request channel open");

        engine.tick()?;

        let event = events.recv().expect("snapshot after resize");
        assert!(matches!(event, TerminalEvent::SnapshotReady));
        assert_snapshot(
            handle.take_snapshot().expect("the announced snapshot"),
        );

        Ok(())
    }

    /// Requests that come after the shutdown, such as a resize or a key
    /// press of a tab being closed, are dropped: the closed session cannot
    /// take them, and they must not stop the event loop with an error.
    #[test]
    fn requests_after_shutdown_are_dropped() -> Result<()> {
        let session = ClosingSession::default();
        let parser = StubParser::default();
        let surface =
            Surface::new(SurfaceConfig::default(), &TerminalSize::default());
        let (mut engine, _handle, _events) = TerminalEngine::new(
            session,
            parser,
            surface,
            TerminalOptions::default(),
        )?;

        engine.queue_request(TerminalRequest::Shutdown)?;
        engine
            .queue_request(TerminalRequest::Resize(TerminalSize::default()))?;
        engine.queue_request(TerminalRequest::WriteBytes(b"late".to_vec()))?;

        engine.tick()?;

        assert_eq!(engine.session.calls_after_close, 0);
        assert!(!engine.has_pending_output());

        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn eio_is_treated_as_exit() -> Result<()> {
        let session = EioSession::with_exit(exit_ok());
        let parser = StubParser::default();
        let surface =
            Surface::new(SurfaceConfig::default(), &TerminalSize::default());
        let (mut engine, _handle, events) = TerminalEngine::new(
            session,
            parser,
            surface,
            TerminalOptions::default(),
        )?;

        let res = engine.on_readable();
        assert!(res.is_ok());

        let event = events.recv().expect("child exit");
        assert!(matches!(event, TerminalEvent::ChildExit { .. }));

        Ok(())
    }

    #[test]
    fn parses_bytes_into_title_event_and_snapshot() -> anyhow::Result<()> {
        let session =
            FakeSession::with_reads(vec![b"\x1b]0;hello\x07hi".to_vec()]);
        let parser = DefaultParser::default();
        let surface =
            Surface::new(SurfaceConfig::default(), &TerminalSize::default());
        let (mut engine, handle, events) = TerminalEngine::new(
            session,
            parser,
            surface,
            TerminalOptions::default(),
        )?;

        engine.on_readable()?;

        let collected = collect_events(&events);
        assert!(!collected.is_empty());
        assert!(matches!(
            collected.first(),
            Some(TerminalEvent::TitleChanged { title }) if title == "hello"
        ));
        assert!(matches!(
            collected.last(),
            Some(TerminalEvent::SnapshotReady)
        ));
        let snapshot = handle.take_snapshot().expect("the announced snapshot");
        let view = snapshot.view();
        assert!(
            view.cells.len() >= 2,
            "snapshot should expose visible cells after print"
        );
        assert_eq!(view.cells[0].cell.c, 'h');
        assert_eq!(view.cells[1].cell.c, 'i');

        Ok(())
    }

    #[test]
    fn soft_reset_applies_after_the_open_synchronized_update()
    -> anyhow::Result<()> {
        let session = FakeSession::with_reads(vec![
            b"\x1b[?2026h\x1b[?25l\x1b[4hhi\x1b[!p".to_vec(),
        ]);
        let surface =
            Surface::new(SurfaceConfig::default(), &TerminalSize::default());
        let (mut engine, handle, _events) = TerminalEngine::new(
            session,
            DefaultParser::default(),
            surface,
            TerminalOptions::default(),
        )?;

        engine.on_readable()?;

        let snapshot = handle.take_snapshot().expect("the announced snapshot");
        let view = snapshot.view();
        assert_eq!(view.cells[0].cell.c, 'h');
        assert!(view.mode.contains(SurfaceMode::SHOW_CURSOR));
        assert!(!view.mode.contains(SurfaceMode::INSERT));

        Ok(())
    }

    #[test]
    fn parses_hebrew_niqqud_into_zero_width_cells() -> anyhow::Result<()> {
        let text = "ב\u{05b0}\u{05bc}ר\u{05b5}אש\u{05b4}\u{05c1}ית";
        let session = FakeSession::with_reads(vec![text.as_bytes().to_vec()]);
        let parser = DefaultParser::default();
        let surface =
            Surface::new(SurfaceConfig::default(), &TerminalSize::default());
        let (mut engine, handle, events) = TerminalEngine::new(
            session,
            parser,
            surface,
            TerminalOptions::default(),
        )?;

        engine.on_readable()?;

        let collected = collect_events(&events);
        assert!(matches!(
            collected.last(),
            Some(TerminalEvent::SnapshotReady)
        ));
        let snapshot = handle.take_snapshot().expect("the announced snapshot");
        let view = snapshot.view();
        let visible_text = view
            .cells
            .iter()
            .filter(|cell| cell.cell.c != ' ')
            .map(|cell| {
                let mut text = cell.cell.c.to_string();
                if let Some(zerowidth) = cell.cell.zerowidth() {
                    text.extend(zerowidth.iter());
                }
                text
            })
            .collect::<Vec<_>>()
            .join("");

        assert_eq!(visible_text, text);

        Ok(())
    }

    #[test]
    fn propagates_action_events_before_snapshot_delivery() -> anyhow::Result<()>
    {
        let actions = vec![
            Action::SetWindowTitle("title".to_string()),
            Action::Bell,
            Action::SetCursorShape(CursorShape::Beam),
            Action::SetCursorStyle(Some(CursorStyle {
                shape: CursorShape::Underline,
                blinking: true,
            })),
            Action::SetHyperlink(Some(Hyperlink {
                id: Some("id".into()),
                uri: "https://example.test".into(),
            })),
        ];
        let session = FakeSession::with_reads(vec![b"payload".to_vec()]);
        let parser = StubParser::with_actions(actions);
        let surface =
            Surface::new(SurfaceConfig::default(), &TerminalSize::default());
        let (mut engine, _handle, events) = TerminalEngine::new(
            session,
            parser,
            surface,
            TerminalOptions::default(),
        )?;

        engine.on_readable()?;

        let collected = collect_events(&events);
        assert!(
            matches!(collected.last(), Some(TerminalEvent::SnapshotReady)),
            "snapshot should be announced after action-driven events"
        );
        assert!(collected.iter().any(|ev| matches!(ev, TerminalEvent::Bell)));
        assert!(collected.iter().any(|ev| matches!(ev, TerminalEvent::CursorShapeChanged { shape } if *shape == CursorShape::Beam)));
        assert!(collected.iter().any(|ev| matches!(ev, TerminalEvent::CursorStyleChanged { style: Some(style) } if style.shape == CursorShape::Underline)));
        assert!(collected.iter().any(|ev| matches!(ev, TerminalEvent::Hyperlink { link: Some(link) } if link.uri == "https://example.test")));
        assert!(matches!(
            collected.first(),
            Some(TerminalEvent::TitleChanged { title }) if title == "title"
        ));

        Ok(())
    }

    #[test]
    fn snapshot_is_emitted_before_child_exit() -> anyhow::Result<()> {
        let session = FakeSession::with_reads(vec![b"data".to_vec()])
            .with_exit(exit_ok());
        let parser = DefaultParser::default();
        let surface =
            Surface::new(SurfaceConfig::default(), &TerminalSize::default());
        let options = TerminalOptions::default();
        let (mut engine, _handle, events) =
            TerminalEngine::new(session, parser, surface, options)?;

        engine.on_readable()?;

        let first = events.recv().expect("snapshot before exit");
        assert!(matches!(first, TerminalEvent::SnapshotReady));
        let second = events.recv().expect("child exit after snapshot");
        assert!(matches!(second, TerminalEvent::ChildExit { .. }));

        Ok(())
    }

    #[test]
    fn closed_session_reports_its_exit_code_not_a_signal() -> Result<()> {
        let status = shutdown_status_for_close_code(3)?;

        assert_eq!(status.code(), Some(3));
        #[cfg(unix)]
        {
            use std::os::unix::process::ExitStatusExt;
            assert_eq!(status.signal(), None);
        }

        Ok(())
    }

    #[test]
    fn closed_session_with_code_zero_reports_success() -> Result<()> {
        let status = shutdown_status_for_close_code(0)?;

        assert_eq!(status.code(), Some(0));
        assert!(status.success());

        Ok(())
    }

    /// Shut down an engine whose session closes with `code`, and return the
    /// status of the child exit event it sends.
    fn shutdown_status_for_close_code(code: i32) -> Result<ExitStatus> {
        let session = FakeSession::with_reads(Vec::new()).with_close_code(code);
        let surface =
            Surface::new(SurfaceConfig::default(), &TerminalSize::default());
        let (mut engine, _handle, events) = TerminalEngine::new(
            session,
            StubParser::default(),
            surface,
            TerminalOptions::default(),
        )?;

        engine.process_request(TerminalRequest::Shutdown)?;
        engine.flush_event_queue()?;

        let event = events.recv().expect("child exit event");
        let TerminalEvent::ChildExit { status } = event else {
            panic!("expected a child exit event");
        };
        assert_eq!(engine.exit_status, Some(status));

        Ok(status)
    }
}
