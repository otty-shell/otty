//! The real bill of an organization (spec Decision 9; spec
//! 2026-11-23-accounts-apart-from-profiles, Decision 8), as the provider
//! part that found it reads it: OTTY asks for the UTC days from 30 days
//! before today to today, which always hold the first day of the month,
//! and makes one day of the bill of each, with the money the part gave
//! for it (issue 15 of spec 2026-11-19-agent-plugins).

use std::collections::BTreeMap;
use std::time::SystemTime;

use jiff::ToSpan;
use jiff::civil::Date;
use jiff::tz::TimeZone;

use crate::dollars::Dollars;
use crate::local_time::{
    LocalNow, days_before, is_in_last_days, is_in_month_of,
};

/// The days of a bill: today and the 30 days before it.
const BILL_DAYS: i32 = 31;

/// The money an organization was billed, day by day, as its provider
/// counts it. Unlike the money of a profile at API prices it is the
/// bill of the whole organization, not only of one profile.
///
/// ```
/// use otty_agents::{Bill, DayCost, Dollars};
///
/// let bill = Bill::new(vec![
///     DayCost::new(
///         jiff::civil::date(2026, 10, 31),
///         Dollars::from_micro_dollars(1_000_000),
///     ),
///     DayCost::new(
///         jiff::civil::date(2026, 11, 1),
///         Dollars::from_micro_dollars(2_500_000),
///     ),
/// ]);
///
/// assert_eq!(bill.today().micro_dollars(), 2_500_000);
/// assert_eq!(bill.this_month().micro_dollars(), 2_500_000);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bill {
    days: Vec<DayCost>,
}

impl Bill {
    /// The money of today, the last day of the bill.
    pub fn today(&self) -> Dollars {
        self.last_days(1)
    }

    /// The money of the month of today.
    pub fn this_month(&self) -> Dollars {
        let Some(today) = self.days.last().map(|day| day.date) else {
            return Dollars::default();
        };

        self.days
            .iter()
            .filter(|day| is_in_month_of(day.date, today))
            .map(|day| day.cost)
            .sum()
    }

    /// A bill of `days`, one entry per day, oldest first and today last.
    pub fn new(days: Vec<DayCost>) -> Self {
        Self { days }
    }

    /// The money of the last `count` days, today included.
    fn last_days(&self, count: i32) -> Dollars {
        let Some(today) = self.days.last().map(|day| day.date) else {
            return Dollars::default();
        };

        self.days
            .iter()
            .filter(|day| is_in_last_days(day.date, today, count))
            .map(|day| day.cost)
            .sum()
    }
}

#[cfg(test)]
impl Bill {
    /// The money of the last 7 days, today included; the app shows today
    /// and the month.
    pub(crate) fn last_7_days(&self) -> Dollars {
        self.last_days(7)
    }
}

/// What the tests of this crate and of the crates that use it ask of a
/// bill, behind the `fixtures` feature.
#[cfg(any(test, feature = "fixtures"))]
impl Bill {
    /// Each day of the bill, oldest first and today last.
    pub fn days(&self) -> &[DayCost] {
        &self.days
    }
}

/// The money of one day of a bill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DayCost {
    date: Date,
    cost: Dollars,
}

impl DayCost {
    /// The date of the day.
    pub fn date(&self) -> Date {
        self.date
    }

    /// The money of the day.
    pub fn cost(&self) -> Dollars {
        self.cost
    }

    /// The money `cost` of the day `date`.
    pub fn new(date: Date, cost: Dollars) -> Self {
        Self { date, cost }
    }
}

/// The days of the bill OTTY asks a provider for, from the first to the
/// last, both UTC days: the providers count their days in UTC.
///
/// ```
/// use std::time::{Duration, SystemTime};
///
/// use otty_agents::BillDays;
///
/// // 2026-11-16T10:00:00Z
/// let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_794_823_200);
/// let days = BillDays::up_to(now);
///
/// assert_eq!(days.first(), jiff::civil::date(2026, 10, 17));
/// assert_eq!(days.last(), jiff::civil::date(2026, 11, 16));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BillDays {
    first: Date,
    last: Date,
}

impl BillDays {
    /// The first day, the oldest.
    pub fn first(&self) -> Date {
        self.first
    }

    /// The last day: today in UTC.
    pub fn last(&self) -> Date {
        self.last
    }

    /// The 31 UTC days up to the day of `now`.
    pub fn up_to(now: SystemTime) -> Self {
        let last = LocalNow::new(now, TimeZone::UTC).today();

        Self {
            first: days_before(last, BILL_DAYS - 1),
            last,
        }
    }

    /// The bill of these days from the money the provider gave, `costs`:
    /// one day for each, oldest first and today last. The money of the
    /// same day is added up, a day with no money is at zero, and money of
    /// a day outside these days is left out.
    pub fn bill_of(&self, costs: impl IntoIterator<Item = DayCost>) -> Bill {
        let mut sums: BTreeMap<Date, Dollars> = BTreeMap::new();
        for cost in costs {
            *sums.entry(cost.date).or_default() += cost.cost;
        }

        let days = self
            .first
            .series(1.day())
            .take_while(|date| *date <= self.last)
            .map(|date| {
                let cost = sums.get(&date).copied().unwrap_or_default();
                DayCost::new(date, cost)
            })
            .collect();
        Bill::new(days)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{NOW, at, dollars};

    fn day(month: i8, day: i8, amount: u64) -> DayCost {
        DayCost::new(jiff::civil::date(2026, month, day), dollars(amount))
    }

    /// The 31 days from 2026-10-17 to 2026-11-16, each costing its day of
    /// the month in dollars.
    fn bill() -> Bill {
        let amount = |number: i8| u64::from(number.unsigned_abs());
        let october = (17..=31).map(|number| day(10, number, amount(number)));
        let november = (1..=16).map(|number| day(11, number, amount(number)));

        Bill::new(october.chain(november).collect())
    }

    #[test]
    fn today_7_days_and_this_month_add_up_their_days() {
        let bill = bill();

        assert_eq!(bill.today(), dollars(16));
        assert_eq!(
            bill.last_7_days(),
            dollars(10 + 11 + 12 + 13 + 14 + 15 + 16)
        );
        assert_eq!(bill.this_month(), dollars((1..=16).sum()));
    }

    #[test]
    fn the_bill_days_are_the_31_utc_days_up_to_today() {
        let days = BillDays::up_to(at(NOW));

        assert_eq!(days.first(), jiff::civil::date(2026, 10, 17));
        assert_eq!(days.last(), jiff::civil::date(2026, 11, 16));
    }

    #[test]
    fn every_bill_day_is_there_and_a_day_without_money_is_zero() {
        let costs = [day(11, 1, 3), day(11, 16, 2), day(11, 16, 1)];

        let bill = BillDays::up_to(at(NOW)).bill_of(costs);

        assert_eq!(bill.days().len(), 31);
        assert_eq!(bill.today(), dollars(3));
        assert_eq!(bill.this_month(), dollars(6));
        assert_eq!(bill.days()[0].cost(), Dollars::default());
    }

    #[test]
    fn money_of_a_day_outside_the_bill_days_is_left_out() {
        let costs = [day(9, 1, 5), day(11, 17, 5), day(11, 16, 1)];

        let bill = BillDays::up_to(at(NOW)).bill_of(costs);

        assert_eq!(bill.today(), dollars(1));
        assert_eq!(bill.this_month(), dollars(1));
    }

    #[test]
    fn an_empty_bill_is_nothing() {
        let bill = Bill::new(Vec::new());

        assert_eq!(bill.today(), Dollars::default());
        assert_eq!(bill.this_month(), Dollars::default());
    }
}
