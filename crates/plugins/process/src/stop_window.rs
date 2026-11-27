//! The limit of stops of the plugin process, as VS Code limits the
//! crashes of its extension host: after [`STOP_LIMIT`] stops with no
//! certain culprit within [`STOP_WINDOW`], OTTY starts the process no more
//! until the user asks, with Restart plugins in Plugins mode. A stop with
//! a certain culprit is not counted: that plugin is paused instead.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// How many stops within the window stop the restarts.
pub(crate) const STOP_LIMIT: usize = 3;

/// The sliding window the stops are counted in.
pub(crate) const STOP_WINDOW: Duration = Duration::from_secs(5 * 60);

/// The recent stops with no certain culprit.
#[derive(Debug, Default)]
pub(crate) struct StopWindow {
    stops: VecDeque<Instant>,
}

impl StopWindow {
    /// A stop at `at`: whether the process may start again.
    pub(crate) fn may_restart_after(&mut self, at: Instant) -> bool {
        while self
            .stops
            .front()
            .is_some_and(|stop| at.duration_since(*stop) >= STOP_WINDOW)
        {
            self.stops.pop_front();
        }

        self.stops.push_back(at);
        self.stops.len() < STOP_LIMIT
    }

    /// Forgets the stops, as Restart plugins does.
    pub(crate) fn clear(&mut self) {
        self.stops.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_stops_within_five_minutes_stop_the_restarts() {
        let mut window = StopWindow::default();
        let start = Instant::now();

        let first = window.may_restart_after(start);
        let second = window.may_restart_after(start + Duration::from_secs(60));
        let third = window.may_restart_after(start + Duration::from_secs(120));

        assert!(first && second);
        assert!(!third);
    }

    #[test]
    fn stops_older_than_the_window_are_forgotten() {
        let mut window = StopWindow::default();
        let start = Instant::now();

        window.may_restart_after(start);
        window.may_restart_after(start + Duration::from_secs(10));
        let later = window.may_restart_after(start + STOP_WINDOW);

        assert!(later);
    }

    #[test]
    fn restart_plugins_forgets_the_stops() {
        let mut window = StopWindow::default();
        let start = Instant::now();
        for second in 0..3 {
            window.may_restart_after(start + Duration::from_secs(second));
        }

        window.clear();

        assert!(window.may_restart_after(start + Duration::from_secs(4)));
    }
}
