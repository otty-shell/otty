//! The numbers of one account, metric by metric, as its readings left
//! them (spec 2026-11-16-agents-mode, Decisions 10 and 19; review of PR
//! #140, point 1). Each usage window, by its length and model, the extra
//! usage, the credits, the money left, the key limit and the money spent
//! this month keep their own last value, the time it was observed, and
//! whether a later reading could not read it again. A reading takes each
//! metric on its own:
//!
//! - a value replaces the one before and is current;
//! - a metric the reading names missing keeps its last value and time,
//!   marked stale, or "Could not retrieve" with no value before;
//! - a metric the reading neither holds nor names missing is gone.
//!
//! So the first partial reading is already useful, and no reading ever
//! needs to hold every number at once. The card of the account and its
//! notifications are built from here, never the other way round.

use std::time::{Duration, SystemTime};

use otty_agents::{
    AccountUsage, Amount, Billing, Credits, ExtraUsage, KeyLimit, LimitWindow,
    MoneyByKind, UsagePart, WindowId,
};

/// What the readings of an account left of one of its numbers.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Metric<T> {
    /// The account has the number, but no reading could give it yet: the
    /// card says "Could not retrieve".
    NotRetrieved,
    /// The last value a reading observed.
    Observed(Observed<T>),
}

impl<T> Metric<T> {
    /// The value observed last, when one was.
    pub(crate) fn observed(&self) -> Option<&Observed<T>> {
        match self {
            Self::Observed(observed) => Some(observed),
            Self::NotRetrieved => None,
        }
    }

    /// The same metric, which a later reading could not read again: a
    /// value stays with its time, marked stale.
    fn stale(self) -> Self {
        match self {
            Self::Observed(observed) => Self::Observed(Observed {
                is_stale: true,
                ..observed
            }),
            Self::NotRetrieved => Self::NotRetrieved,
        }
    }
}

/// A value a reading observed, with when it was true.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Observed<T> {
    value: T,
    observed_at: SystemTime,
    is_stale: bool,
}

impl<T> Observed<T> {
    /// The value.
    pub(crate) fn value(&self) -> &T {
        &self.value
    }

    /// When the value was true: the time of the record it came from, or
    /// the time OTTY read it.
    pub(crate) fn observed_at(&self) -> SystemTime {
        self.observed_at
    }

    /// Whether a later reading could not read the value again, or a read
    /// failed after it: it is older than the others.
    pub(crate) fn is_stale(&self) -> bool {
        self.is_stale
    }

    /// A current value observed at `observed_at`.
    fn current(value: T, observed_at: SystemTime) -> Self {
        Self {
            value,
            observed_at,
            is_stale: false,
        }
    }
}

/// One usage window of an account, by its length and model.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WindowReading {
    id: WindowId,
    metric: Metric<WindowValue>,
}

impl WindowReading {
    /// Which window it is.
    pub(crate) fn id(&self) -> &WindowId {
        &self.id
    }

    /// What the readings left of it.
    pub(crate) fn metric(&self) -> &Metric<WindowValue> {
        &self.metric
    }
}

/// A usage window as a reading observed it, and whether that reading
/// could not read when it resets.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WindowValue {
    window: LimitWindow,
    is_reset_missing: bool,
}

impl WindowValue {
    /// The window as it was read.
    pub(crate) fn window(&self) -> &LimitWindow {
        &self.window
    }

    /// Whether the reading named the reset times missing and gave this
    /// window neither a time nor the agent's text of it.
    pub(crate) fn is_reset_missing(&self) -> bool {
        self.is_reset_missing
    }
}

/// The money spent this month as the provider part read it, with what it
/// is made of when the part counted it at API prices.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Spent {
    amount: Amount,
    by_kind: Option<MoneyByKind>,
}

impl Spent {
    /// The money spent.
    pub(crate) fn amount(&self) -> &Amount {
        &self.amount
    }

    /// What it is made of, kind by kind, for money counted at API prices;
    /// `None` for money the provider told, which is exact.
    pub(crate) fn by_kind(&self) -> Option<&MoneyByKind> {
        self.by_kind.as_ref()
    }
}

/// The numbers of one account, metric by metric.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct UsageReadings {
    windows: Vec<WindowReading>,
    model_groups_not_retrieved: Vec<u32>,
    extra_usage: Option<Metric<ExtraUsage>>,
    credits: Option<Metric<Credits>>,
    money_left: Option<Metric<Amount>>,
    key_limit: Option<Metric<KeyLimit>>,
    spent_this_month: Option<Metric<Spent>>,
    plan: Option<String>,
    read_at: Option<SystemTime>,
    recorded_at: Option<SystemTime>,
}

impl UsageReadings {
    /// The usage windows, in the order the readings gave them.
    pub(crate) fn windows(&self) -> &[WindowReading] {
        &self.windows
    }

    /// The lengths, in minutes, of the groups of windows of single models
    /// the latest reading could not read while no model of them is
    /// known: the card says the group could not be retrieved, without
    /// making up model names.
    pub(crate) fn model_groups_not_retrieved(&self) -> &[u32] {
        &self.model_groups_not_retrieved
    }

    /// The extra usage of a subscription.
    pub(crate) fn extra_usage(&self) -> Option<&Metric<ExtraUsage>> {
        self.extra_usage.as_ref()
    }

    /// The credits of the account.
    pub(crate) fn credits(&self) -> Option<&Metric<Credits>> {
        self.credits.as_ref()
    }

    /// The money left on the account.
    pub(crate) fn money_left(&self) -> Option<&Metric<Amount>> {
        self.money_left.as_ref()
    }

    /// The limit of the key and what of it was used.
    pub(crate) fn key_limit(&self) -> Option<&Metric<KeyLimit>> {
        self.key_limit.as_ref()
    }

    /// The money spent this month.
    pub(crate) fn spent_this_month(&self) -> Option<&Metric<Spent>> {
        self.spent_this_month.as_ref()
    }

    /// The plan of the account as a reading named it, such as "Plus".
    pub(crate) fn plan(&self) -> Option<&str> {
        self.plan.as_deref()
    }

    /// When OTTY took the latest reading; `None` before the first one.
    pub(crate) fn read_at(&self) -> Option<SystemTime> {
        self.read_at
    }

    /// When the latest reading was true, for one read from an older
    /// record such as a session file.
    pub(crate) fn recorded_at(&self) -> Option<SystemTime> {
        self.recorded_at
    }

    /// Whether there is nothing to show: no metric at all, not even one
    /// that could not be retrieved.
    pub(crate) fn is_empty(&self) -> bool {
        self.windows.is_empty()
            && self.model_groups_not_retrieved.is_empty()
            && self.extra_usage.is_none()
            && self.credits.is_none()
            && self.money_left.is_none()
            && self.key_limit.is_none()
            && self.spent_this_month.is_none()
    }

    /// Take a reading of `usage` that OTTY read at `read_at`, metric by
    /// metric. Its values were true at its recorded time, else at
    /// `read_at`. A value older than the one kept does not replace it.
    pub(crate) fn apply(&mut self, usage: &AccountUsage, read_at: SystemTime) {
        let observed_at = usage.recorded_at().unwrap_or(read_at);
        let missing = usage.missing();
        let values = ReadingValues::of(usage);
        let is_missing = |part| missing.contains(&part);

        self.apply_windows(values.windows, missing, observed_at);
        self.extra_usage = next_metric(
            self.extra_usage.take(),
            values.extra_usage.cloned(),
            is_missing(UsagePart::ExtraUsage),
            observed_at,
        );
        self.credits = next_metric(
            self.credits.take(),
            values.credits.copied(),
            is_missing(UsagePart::Credits),
            observed_at,
        );
        self.money_left = next_metric(
            self.money_left.take(),
            values.money_left.cloned(),
            is_missing(UsagePart::MoneyLeft),
            observed_at,
        );
        self.key_limit = next_metric(
            self.key_limit.take(),
            values.key_limit.cloned(),
            is_missing(UsagePart::KeyLimit),
            observed_at,
        );
        self.spent_this_month = next_metric(
            self.spent_this_month.take(),
            values.spent,
            is_missing(UsagePart::SpentThisMonth),
            observed_at,
        );

        if let Some(plan) = values.plan {
            self.plan = Some(plan.to_string());
        }
        self.read_at = Some(read_at);
        self.recorded_at = usage.recorded_at();
    }

    /// A completed read found that the account has no usage to show: every
    /// metric is gone.
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    /// A read failed: every value stays with its time, marked stale.
    pub(crate) fn mark_stale(&mut self) {
        for window in &mut self.windows {
            window.metric = window.metric.clone().stale();
        }
        self.extra_usage = self.extra_usage.take().map(Metric::stale);
        self.credits = self.credits.take().map(Metric::stale);
        self.money_left = self.money_left.take().map(Metric::stale);
        self.key_limit = self.key_limit.take().map(Metric::stale);
        self.spent_this_month = self.spent_this_month.take().map(Metric::stale);
    }

    /// Take the usage `windows` of a reading that names `missing` and was
    /// true at `observed_at`. A kept window the reading does not hold stays
    /// stale while the reading names it missing, by its length for a
    /// window of every model or as the group of its length for a window of
    /// one model; else it is gone. A window of every model named missing
    /// that was never read could not be retrieved.
    fn apply_windows(
        &mut self,
        windows: &[LimitWindow],
        missing: &[UsagePart],
        observed_at: SystemTime,
    ) {
        let is_reset_missing = missing.contains(&UsagePart::ResetTimes);
        let value_of = |id: &WindowId| {
            windows
                .iter()
                .find(|window| window.id() == id)
                .map(|window| WindowValue {
                    window: window.clone(),
                    is_reset_missing: is_reset_missing
                        && window.resets_at().is_none()
                        && window.reset_text().is_none(),
                })
        };

        let mut next = Vec::new();
        for kept in std::mem::take(&mut self.windows) {
            let metric = next_metric(
                Some(kept.metric),
                value_of(&kept.id),
                is_window_missing(&kept.id, missing),
                observed_at,
            );
            if let Some(metric) = metric {
                next.push(WindowReading {
                    id: kept.id,
                    metric,
                });
            }
        }
        for window in windows {
            let is_known = next.iter().any(|kept| kept.id == *window.id());
            if let (false, Some(value)) = (is_known, value_of(window.id())) {
                next.push(WindowReading {
                    id: window.id().clone(),
                    metric: Metric::Observed(Observed::current(
                        value,
                        observed_at,
                    )),
                });
            }
        }
        for part in missing {
            let UsagePart::Window { minutes } = part else {
                continue;
            };
            let id = WindowId::new(Some(minutes_long(*minutes)));
            if !next.iter().any(|kept| kept.id == id) {
                next.push(WindowReading {
                    id,
                    metric: Metric::NotRetrieved,
                });
            }
        }

        self.model_groups_not_retrieved = missing
            .iter()
            .filter_map(|part| match part {
                UsagePart::ModelWindows { minutes } => Some(*minutes),
                _ => None,
            })
            .filter(|minutes| {
                !next.iter().any(|kept| {
                    kept.id.model().is_some()
                        && minutes_of(&kept.id) == Some(*minutes)
                })
            })
            .collect();
        self.windows = next;
    }
}

#[cfg(test)]
impl UsageReadings {
    /// Whether any metric has a value, current or stale.
    fn has_values(&self) -> bool {
        let window = self
            .windows
            .iter()
            .any(|window| window.metric.observed().is_some());

        window
            || self
                .extra_usage
                .as_ref()
                .is_some_and(|metric| metric.observed().is_some())
            || self
                .credits
                .as_ref()
                .is_some_and(|metric| metric.observed().is_some())
            || self
                .money_left
                .as_ref()
                .is_some_and(|metric| metric.observed().is_some())
            || self
                .key_limit
                .as_ref()
                .is_some_and(|metric| metric.observed().is_some())
            || self
                .spent_this_month
                .as_ref()
                .is_some_and(|metric| metric.observed().is_some())
    }
}

/// The values of one reading, whichever kind of usage it is.
struct ReadingValues<'a> {
    windows: &'a [LimitWindow],
    extra_usage: Option<&'a ExtraUsage>,
    credits: Option<&'a Credits>,
    money_left: Option<&'a Amount>,
    key_limit: Option<&'a KeyLimit>,
    spent: Option<Spent>,
    plan: Option<&'a str>,
}

impl<'a> ReadingValues<'a> {
    /// The values `usage` holds: the windows, the credits and the extra
    /// usage of a subscription, each on its own; the money of a key or an
    /// organization.
    fn of(usage: &'a AccountUsage) -> Self {
        let mut values = Self {
            windows: &[],
            extra_usage: None,
            credits: None,
            money_left: None,
            key_limit: None,
            spent: None,
            plan: None,
        };

        match usage {
            AccountUsage::Limits(limits) => {
                values.plan = limits.plan();
                if let Billing::Subscription(subscription) = limits.billing() {
                    values.windows = subscription.windows();
                    values.credits = subscription.credits();
                    values.extra_usage = subscription.extra_usage();
                }
            },
            AccountUsage::Balance(balance) => {
                values.money_left = balance.left();
                values.key_limit = balance.key_limit();
                values.credits = balance.credits();
                values.spent = balance.spent_this_month().map(|amount| Spent {
                    amount: amount.clone(),
                    by_kind: balance.spent_by_kind().copied(),
                });
            },
        }

        values
    }
}

/// What a reading true at `observed_at` leaves of a metric whose `kept`
/// state was before: its `value`, unless the kept value was observed
/// later; else, when the reading names it missing, the kept value marked
/// stale or "Could not retrieve"; else nothing.
fn next_metric<T>(
    kept: Option<Metric<T>>,
    value: Option<T>,
    is_missing: bool,
    observed_at: SystemTime,
) -> Option<Metric<T>> {
    match (value, kept) {
        (Some(_), Some(Metric::Observed(kept)))
            if kept.observed_at > observed_at =>
        {
            Some(Metric::Observed(kept))
        },
        (Some(value), _) => {
            Some(Metric::Observed(Observed::current(value, observed_at)))
        },
        (None, Some(kept)) if is_missing => Some(kept.stale()),
        (None, _) if is_missing => Some(Metric::NotRetrieved),
        (None, _) => None,
    }
}

/// Whether `missing` names the window `id`: a window of every model by
/// its length, a window of one model by the group of its length. A window
/// of no known length can not be named.
fn is_window_missing(id: &WindowId, missing: &[UsagePart]) -> bool {
    let Some(minutes) = minutes_of(id) else {
        return false;
    };

    let part = match id.model() {
        Some(_) => UsagePart::ModelWindows { minutes },
        None => UsagePart::Window { minutes },
    };
    missing.contains(&part)
}

/// The length of the window `id` in whole minutes; `None` when it is not
/// known.
fn minutes_of(id: &WindowId) -> Option<u32> {
    let seconds = id.length()?.as_secs();

    u32::try_from(seconds / 60).ok()
}

/// A length of `minutes`.
fn minutes_long(minutes: u32) -> Duration {
    Duration::from_secs(u64::from(minutes) * 60)
}

#[cfg(test)]
mod tests {
    use otty_agents::{Balance, Credits, Limits, Subscription};

    use super::*;
    use crate::testing::at;

    const FIVE_HOURS: UsagePart = UsagePart::Window { minutes: 300 };
    const WEEKLY: UsagePart = UsagePart::Window { minutes: 10_080 };
    const WEEKLY_MODELS: UsagePart =
        UsagePart::ModelWindows { minutes: 10_080 };

    fn window(id: WindowId, percent: f64) -> LimitWindow {
        LimitWindow::new(id, percent, None)
    }

    /// A reading of a subscription with `windows`, the extra usage
    /// `extra` spent in dollars, and `missing`.
    fn reading(
        windows: Vec<LimitWindow>,
        extra: Option<f64>,
        missing: Vec<UsagePart>,
    ) -> AccountUsage {
        let extra = extra.map(|spent| {
            ExtraUsage::new(Some(spent), None, Some(String::from("USD")))
        });
        let usage = Subscription::new(windows, None, extra);

        AccountUsage::Limits(
            Limits::new(Billing::Subscription(usage), None)
                .with_missing(missing),
        )
    }

    fn percent_of(readings: &UsageReadings, id: &WindowId) -> Option<Row> {
        let window =
            readings.windows().iter().find(|window| window.id() == id)?;

        Some(row(&window.metric, |value| {
            value.window().percent_used().rounded().to_string()
        }))
    }

    fn extra_of(readings: &UsageReadings) -> Option<Row> {
        let extra = readings.extra_usage()?;

        Some(row(extra, |extra| format!("{:?}", extra.spent())))
    }

    /// One metric as a test reads it.
    #[derive(Debug, PartialEq)]
    enum Row {
        NotRetrieved,
        Current(String, SystemTime),
        Stale(String, SystemTime),
    }

    fn row<T>(metric: &Metric<T>, text: impl Fn(&T) -> String) -> Row {
        match metric.observed() {
            None => Row::NotRetrieved,
            Some(observed) if observed.is_stale() => {
                Row::Stale(text(observed.value()), observed.observed_at())
            },
            Some(observed) => {
                Row::Current(text(observed.value()), observed.observed_at())
            },
        }
    }

    fn current(percent: &str, at: SystemTime) -> Option<Row> {
        Some(Row::Current(percent.to_string(), at))
    }

    fn stale(percent: &str, at: SystemTime) -> Option<Row> {
        Some(Row::Stale(percent.to_string(), at))
    }

    fn dollars(spent: f64) -> String {
        format!("{:?}", Some(spent))
    }

    /// The first partial reading is useful at once, and a metric read
    /// later shows at once, though no reading held all of them together.
    #[test]
    fn each_metric_of_a_reading_is_taken_on_its_own() {
        let mut readings = UsageReadings::default();

        readings.apply(
            &reading(
                vec![window(WindowId::hours(5), 30.0)],
                Some(10.0),
                vec![WEEKLY],
            ),
            at(10),
        );
        let first = (
            percent_of(&readings, &WindowId::hours(5)),
            percent_of(&readings, &WindowId::days(7)),
            extra_of(&readings),
        );
        readings.apply(
            &reading(
                vec![
                    window(WindowId::hours(5), 40.0),
                    window(WindowId::days(7), 60.0),
                ],
                None,
                vec![UsagePart::ExtraUsage],
            ),
            at(20),
        );

        assert_eq!(
            first,
            (
                current("30", at(10)),
                Some(Row::NotRetrieved),
                Some(Row::Current(dollars(10.0), at(10)))
            )
        );
        assert_eq!(
            percent_of(&readings, &WindowId::hours(5)),
            current("40", at(20))
        );
        assert_eq!(
            percent_of(&readings, &WindowId::days(7)),
            current("60", at(20))
        );
        assert_eq!(
            extra_of(&readings),
            Some(Row::Stale(dollars(10.0), at(10)))
        );
    }

    /// A metric the reading neither holds nor names missing is gone, and
    /// only that one.
    #[test]
    fn a_metric_neither_read_nor_missing_is_removed_alone() {
        let mut readings = UsageReadings::default();
        let both = vec![
            window(WindowId::hours(5), 30.0),
            window(WindowId::days(7), 60.0),
        ];

        readings.apply(&reading(both, Some(10.0), Vec::new()), at(10));
        readings.apply(
            &reading(
                vec![
                    window(WindowId::hours(5), 35.0),
                    window(WindowId::days(7), 61.0),
                ],
                None,
                Vec::new(),
            ),
            at(20),
        );

        assert_eq!(extra_of(&readings), None);
        assert_eq!(readings.windows().len(), 2);
        assert!(readings.has_values());
    }

    /// A weekly-only account: only the weekly window shows, and nothing
    /// is made up for a five-hour window it does not have.
    #[test]
    fn a_weekly_only_account_shows_only_its_weekly_window() {
        let mut readings = UsageReadings::default();

        readings.apply(
            &reading(vec![window(WindowId::days(7), 12.0)], None, Vec::new()),
            at(10),
        );

        assert_eq!(readings.windows().len(), 1);
        assert_eq!(
            percent_of(&readings, &WindowId::days(7)),
            current("12", at(10))
        );
        assert_eq!(percent_of(&readings, &WindowId::hours(5)), None);
    }

    /// Two models with weekly windows of the same length are two rows;
    /// the group named missing keeps a model it does not hold stale and
    /// the one it holds current, apart from the weekly window of every
    /// model.
    #[test]
    fn two_models_of_one_length_are_kept_apart() {
        let mut readings = UsageReadings::default();
        let opus = WindowId::days(7).for_model("Opus");
        let sonnet = WindowId::days(7).for_model("Sonnet");

        readings.apply(
            &reading(
                vec![
                    window(WindowId::days(7), 50.0),
                    window(opus.clone(), 20.0),
                    window(sonnet.clone(), 70.0),
                ],
                None,
                Vec::new(),
            ),
            at(10),
        );
        readings.apply(
            &reading(
                vec![
                    window(WindowId::days(7), 55.0),
                    window(opus.clone(), 25.0),
                ],
                None,
                vec![WEEKLY_MODELS],
            ),
            at(20),
        );

        assert_eq!(
            percent_of(&readings, &WindowId::days(7)),
            current("55", at(20))
        );
        assert_eq!(percent_of(&readings, &opus), current("25", at(20)));
        assert_eq!(percent_of(&readings, &sonnet), stale("70", at(10)));
        assert!(readings.model_groups_not_retrieved().is_empty());
    }

    /// The group of weekly model windows missing on the first reading is
    /// one row for the group, with no model name made up.
    #[test]
    fn a_model_group_missing_at_first_is_one_unavailable_group() {
        let mut readings = UsageReadings::default();

        readings.apply(
            &reading(
                vec![window(WindowId::days(7), 50.0)],
                None,
                vec![WEEKLY_MODELS],
            ),
            at(10),
        );

        assert_eq!(readings.model_groups_not_retrieved(), [10_080]);
        assert_eq!(readings.windows().len(), 1);
    }

    /// A zero is a value, not a missing number.
    #[test]
    fn a_zero_balance_is_a_value() {
        let mut readings = UsageReadings::default();
        let zero = Balance::new(Amount::new(0.0, "USD"), None);

        readings.apply(&AccountUsage::Balance(zero), at(10));

        let left = readings.money_left().and_then(Metric::observed);
        assert_eq!(left.map(|left| left.value().value()), Some(0.0));
        assert!(readings.has_values());
    }

    /// PR #147: a subscription reading may hold windows and credits
    /// together. The credits are a metric on its own: present, then named
    /// missing (stale, with when they were observed), then neither read
    /// nor missing (removed), while the five-hour window stays current.
    #[test]
    fn the_credits_of_a_subscription_are_kept_apart_from_its_windows() {
        let mut readings = UsageReadings::default();
        let reading = |credits: Option<Credits>, missing| {
            let usage = Subscription::new(
                vec![window(WindowId::hours(5), 30.0)],
                credits,
                None,
            );
            AccountUsage::Limits(
                Limits::new(Billing::Subscription(usage), None)
                    .with_missing(missing),
            )
        };
        let credits = |readings: &UsageReadings| {
            readings.credits().map(|credits| {
                let observed =
                    credits.observed().expect("the credits were read");
                (
                    observed.value().left(),
                    observed.is_stale(),
                    observed.observed_at(),
                )
            })
        };
        let window_is_current = |readings: &UsageReadings| {
            readings.windows()[0]
                .metric()
                .observed()
                .is_some_and(|window| !window.is_stale())
        };

        readings.apply(
            &reading(
                Some(Credits::new(Some(120.0), None, None, None)),
                Vec::new(),
            ),
            at(10),
        );
        let present = (credits(&readings), window_is_current(&readings));
        readings.apply(&reading(None, vec![UsagePart::Credits]), at(20));
        let missing = (credits(&readings), window_is_current(&readings));
        readings.apply(&reading(None, Vec::new()), at(30));
        let gone = (credits(&readings), window_is_current(&readings));

        assert_eq!(present, (Some((Some(120.0), false, at(10))), true));
        assert_eq!(missing, (Some((Some(120.0), true, at(10))), true));
        assert_eq!(gone, (None, true));
    }

    /// Zero credits left are a value, not credits that are gone.
    #[test]
    fn zero_credits_are_a_value() {
        let mut readings = UsageReadings::default();
        let usage = Subscription::new(
            Vec::new(),
            Some(Credits::new(Some(0.0), None, None, None)),
            None,
        );

        readings.apply(
            &AccountUsage::Limits(Limits::new(
                Billing::Subscription(usage),
                None,
            )),
            at(10),
        );

        let left = readings.credits().and_then(Metric::observed);
        assert_eq!(left.map(|left| left.value().left()), Some(Some(0.0)));
    }

    /// A reading recorded long ago is true at its recorded time, and does
    /// not replace a value observed after it.
    #[test]
    fn an_old_recorded_reading_never_looks_newer() {
        let mut readings = UsageReadings::default();
        let recorded = |percent, recorded_at| {
            let usage = Subscription::new(
                vec![window(WindowId::hours(5), percent)],
                None,
                None,
            );
            AccountUsage::Limits(
                Limits::new(Billing::Subscription(usage), None)
                    .with_recorded_at(recorded_at),
            )
        };

        readings.apply(&recorded(30.0, at(5)), at(10));
        let first = percent_of(&readings, &WindowId::hours(5));
        readings.apply(
            &reading(vec![window(WindowId::hours(5), 40.0)], None, Vec::new()),
            at(20),
        );
        readings.apply(&recorded(35.0, at(15)), at(30));

        assert_eq!(first, current("30", at(5)));
        assert_eq!(readings.recorded_at(), Some(at(15)));
        assert_eq!(
            percent_of(&readings, &WindowId::hours(5)),
            current("40", at(20))
        );
    }

    /// A reading of only missing parts keeps every value, stale, with its
    /// time; a failed read does the same; a genuine empty answer clears.
    #[test]
    fn missing_only_failed_and_empty_readings() {
        let mut readings = UsageReadings::default();
        let three = reading(
            vec![
                window(WindowId::hours(5), 40.0),
                window(WindowId::days(7), 65.0),
            ],
            Some(15.0),
            Vec::new(),
        );
        readings.apply(&three, at(10));
        let mut failed = readings.clone();

        readings.apply(
            &reading(
                Vec::new(),
                None,
                vec![FIVE_HOURS, WEEKLY, UsagePart::ExtraUsage],
            ),
            at(20),
        );
        failed.mark_stale();
        let kept = readings.clone();
        readings.clear();

        for state in [&kept, &failed] {
            assert_eq!(
                percent_of(state, &WindowId::hours(5)),
                stale("40", at(10))
            );
            assert_eq!(
                percent_of(state, &WindowId::days(7)),
                stale("65", at(10))
            );
            assert_eq!(
                extra_of(state),
                Some(Row::Stale(dollars(15.0), at(10)))
            );
        }
        assert!(readings.is_empty());
        assert!(!readings.has_values());
    }

    /// A window read with the reset times named missing and no text of
    /// its own says its reset could not be read; its percent is current.
    #[test]
    fn a_missing_reset_alone_does_not_make_a_percent_stale() {
        let mut readings = UsageReadings::default();
        let with_text =
            window(WindowId::days(7), 60.0).with_reset_text("Resets Mon");

        readings.apply(
            &reading(
                vec![window(WindowId::hours(5), 40.0), with_text],
                None,
                vec![UsagePart::ResetTimes],
            ),
            at(10),
        );

        let value = |id: &WindowId| {
            readings
                .windows()
                .iter()
                .find(|window| window.id() == id)
                .and_then(|window| window.metric().observed())
                .map(|observed| {
                    (observed.is_stale(), observed.value().is_reset_missing())
                })
        };
        assert_eq!(value(&WindowId::hours(5)), Some((false, true)));
        assert_eq!(value(&WindowId::days(7)), Some((false, false)));
    }
}
