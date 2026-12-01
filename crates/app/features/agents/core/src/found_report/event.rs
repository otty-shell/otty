use crate::need::NeedAction;

/// What the user does in the Found by OTTY report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FoundReportIntent {
    /// Done, the cross or Esc: close the report and remember in the agents
    /// setup that it was shown.
    Closed,
    /// The button of a need was pressed: close the report and do what the
    /// need asks.
    Need(NeedAction),
}
