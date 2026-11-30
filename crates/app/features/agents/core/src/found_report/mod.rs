//! The Found by OTTY report (spec Decision 2): what OTTY found by itself,
//! shown by itself once, after the first read of the profiles that found
//! any with an agent part on. OTTY ships no plugin, so a start with none
//! leaves it for a later start. Closing it remembers in the agents setup
//! that it was shown, so it never opens by itself again. The button of a need closes it and does
//! what the need asks.

mod event;
mod model;
mod reducer;
mod view;

pub use event::FoundReportIntent;
pub(crate) use model::FoundReportViewModel;
pub(crate) use reducer::{open_on_first_start, reduce};
pub(crate) use view::{FoundReportProps, view};
