//! The money a provider tells of a key (spec 2026-11-19, Decision 5): the
//! money left on the account, the limit of the key and how much of it was
//! used, the money spent this month and the credits of the account. The
//! money spent this month may also be what the agent's own sessions spent
//! through the key at API prices, as the provider part counted it (issue
//! 22 of spec 2026-11-23-accounts-apart-from-profiles).

use std::time::SystemTime;

use crate::limits::Credits;
use crate::money_estimate::MoneyByKind;
use crate::usage_part::UsagePart;

/// An amount of money as a provider told it, in its currency, such as
/// `110.0` Chinese yuan.
#[derive(Debug, Clone, PartialEq)]
pub struct Amount {
    value: f64,
    currency: String,
}

impl Amount {
    /// The amount in whole units of its currency, never below zero.
    pub fn value(&self) -> f64 {
        self.value
    }

    /// The ISO code of the currency in capitals, such as `USD` or `CNY`.
    pub fn currency(&self) -> &str {
        &self.currency
    }

    /// `value` in the currency `currency`; an amount below zero, as a
    /// provider may tell of an account that spent more than it had, is
    /// zero. `None` for a value that is not a number.
    ///
    /// ```
    /// use otty_agents::Amount;
    ///
    /// let left = Amount::new(-0.5, "cny").expect("a number");
    ///
    /// assert_eq!(left.value(), 0.0);
    /// assert_eq!(left.currency(), "CNY");
    /// ```
    pub fn new(value: f64, currency: &str) -> Option<Self> {
        if !value.is_finite() {
            return None;
        }

        Some(Self {
            value: value.max(0.0),
            currency: currency.trim().to_ascii_uppercase(),
        })
    }
}

/// The limit of a key and how much of it was used, in US
/// dollars.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyLimit {
    used: Amount,
    limit: Option<Amount>,
}

impl KeyLimit {
    /// The money the key used.
    pub fn used(&self) -> &Amount {
        &self.used
    }

    /// The most the key may use; `None` for a key with no limit.
    pub fn limit(&self) -> Option<&Amount> {
        self.limit.as_ref()
    }

    /// A key that used `used` of `limit`.
    pub fn new(used: Amount, limit: Option<Amount>) -> Self {
        Self { used, limit }
    }
}

/// What a provider told of the money of a key: the money left on the
/// account, the limit of the key, the money spent this month and the
/// credits of the account. Any may be missing: the screen shows only what
/// the provider told.
///
/// ```
/// use otty_agents::{Amount, Balance};
///
/// let balance = Balance::new(Amount::new(110.0, "CNY"), None);
///
/// assert_eq!(balance.left().map(|left| left.currency()), Some("CNY"));
/// assert_eq!(balance.key_limit(), None);
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Balance {
    left: Option<Amount>,
    key_limit: Option<KeyLimit>,
    spent_this_month: Option<Amount>,
    /// Boxed, as most balances have none and the answers of a read travel
    /// in the app's messages.
    spent_by_kind: Option<Box<MoneyByKind>>,
    /// Boxed for the same reason, so the parts the provider part could
    /// not read fit in the messages without making them larger.
    credits: Option<Box<Credits>>,
    recorded_at: Option<SystemTime>,
    missing: Vec<UsagePart>,
}

impl Balance {
    /// The money left on the account, as "Left" shows it.
    pub fn left(&self) -> Option<&Amount> {
        self.left.as_ref()
    }

    /// The limit of the key and what of it was used, as "Key limit" shows
    /// it.
    pub fn key_limit(&self) -> Option<&KeyLimit> {
        self.key_limit.as_ref()
    }

    /// The money spent this month, as the provider counts it, or as the
    /// part counted it from the agent's sessions at API prices
    /// ([`Balance::spent_by_kind`]).
    pub fn spent_this_month(&self) -> Option<&Amount> {
        self.spent_this_month.as_ref()
    }

    /// What the money spent this month is made of, when the part counted
    /// it itself from the agent's sessions on this computer at API prices
    /// (issue 22 of spec 2026-11-23-accounts-apart-from-profiles): an
    /// estimate, shown "at API prices". `None` for money the provider
    /// told, which is exact.
    pub fn spent_by_kind(&self) -> Option<&MoneyByKind> {
        self.spent_by_kind.as_deref()
    }

    /// The credits of an account paid for by a pool of credits.
    pub fn credits(&self) -> Option<&Credits> {
        self.credits.as_deref()
    }

    /// When the money was true, for money read from an older record. `None`
    /// when the provider told it as it is now.
    ///
    /// ```
    /// use std::time::{Duration, SystemTime};
    ///
    /// use otty_agents::Balance;
    ///
    /// let at = SystemTime::UNIX_EPOCH + Duration::from_secs(60);
    ///
    /// assert_eq!(Balance::new(None, None).recorded_at(), None);
    /// assert_eq!(
    ///     Balance::new(None, None).with_recorded_at(at).recorded_at(),
    ///     Some(at)
    /// );
    /// ```
    pub fn recorded_at(&self) -> Option<SystemTime> {
        self.recorded_at
    }

    /// The parts the provider part could not read this time, such as the
    /// money spent this month when it had no price for a model (spec
    /// 2026-11-16-agents-mode, Decision 19). Empty when the balance is
    /// complete.
    ///
    /// ```
    /// use otty_agents::{Amount, Balance, UsagePart};
    ///
    /// let balance = Balance::new(Amount::new(4.2, "USD"), None)
    ///     .with_missing(vec![UsagePart::SpentThisMonth]);
    ///
    /// assert_eq!(balance.missing(), [UsagePart::SpentThisMonth]);
    /// assert!(Balance::new(None, None).missing().is_empty());
    /// ```
    pub fn missing(&self) -> &[UsagePart] {
        &self.missing
    }

    /// Whether the balance tells nothing: no money left, no key limit, no
    /// money spent, no credits, and no part the provider part could not
    /// read. That is the genuine empty answer of an account with no money
    /// to show (spec 2026-11-16-agents-mode, Decision 19); a balance that
    /// names only missing parts is a reading.
    ///
    /// ```
    /// use otty_agents::{Amount, Balance, UsagePart};
    ///
    /// assert!(Balance::new(None, None).is_nothing());
    /// assert!(!Balance::new(Amount::new(110.0, "CNY"), None).is_nothing());
    /// assert!(
    ///     !Balance::new(None, None)
    ///         .with_missing(vec![UsagePart::MoneyLeft])
    ///         .is_nothing()
    /// );
    /// ```
    pub fn is_nothing(&self) -> bool {
        self.left.is_none()
            && self.key_limit.is_none()
            && self.spent_this_month.is_none()
            && self.spent_by_kind.is_none()
            && self.credits.is_none()
            && self.missing.is_empty()
    }

    /// A balance of the money left and the limit of the key.
    pub fn new(left: Option<Amount>, key_limit: Option<KeyLimit>) -> Self {
        Self {
            left,
            key_limit,
            spent_this_month: None,
            spent_by_kind: None,
            credits: None,
            recorded_at: None,
            missing: Vec::new(),
        }
    }

    /// The same balance with the money spent this month, `spent`.
    ///
    /// ```
    /// use otty_agents::{Amount, Balance};
    ///
    /// let balance =
    ///     Balance::new(None, None).with_spent_this_month(Amount::new(4.2, "USD"));
    ///
    /// assert_eq!(
    ///     balance.spent_this_month().map(|spent| spent.value()),
    ///     Some(4.2)
    /// );
    /// ```
    pub fn with_spent_this_month(mut self, spent: Option<Amount>) -> Self {
        self.spent_this_month = spent;
        self
    }

    /// The same balance with the money spent this month made of `by_kind`
    /// at API prices, which marks it an estimate.
    pub fn with_spent_by_kind(mut self, by_kind: Option<MoneyByKind>) -> Self {
        self.spent_by_kind = by_kind.map(Box::new);
        self
    }

    /// The same balance with the credits `credits` of the account.
    pub fn with_credits(mut self, credits: Option<Credits>) -> Self {
        self.credits = credits.map(Box::new);
        self
    }

    /// The same balance, recorded at `time` rather than told now.
    ///
    /// ```
    /// use std::time::SystemTime;
    ///
    /// use otty_agents::{Amount, Balance};
    ///
    /// let recorded_at = SystemTime::UNIX_EPOCH;
    /// let balance = Balance::new(Amount::new(1.0, "USD"), None)
    ///     .with_recorded_at(recorded_at);
    ///
    /// assert_eq!(balance.recorded_at(), Some(recorded_at));
    /// ```
    pub fn with_recorded_at(mut self, time: SystemTime) -> Self {
        self.recorded_at = Some(time);
        self
    }

    /// The same balance, with `missing` the parts the provider part could
    /// not read this time.
    ///
    /// ```
    /// use otty_agents::{Balance, UsagePart};
    ///
    /// let balance =
    ///     Balance::new(None, None).with_missing(vec![UsagePart::SpentThisMonth]);
    ///
    /// assert_eq!(balance.missing(), [UsagePart::SpentThisMonth]);
    /// ```
    pub fn with_missing(mut self, missing: Vec<UsagePart>) -> Self {
        self.missing = missing;
        self
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::*;

    #[test]
    fn an_amount_below_zero_is_zero_and_not_a_number_is_none() {
        assert_eq!(
            Amount::new(-3.0, "USD").map(|left| left.value()),
            Some(0.0)
        );
        assert_eq!(Amount::new(f64::NAN, "USD"), None);
        assert_eq!(Amount::new(f64::INFINITY, "USD"), None);
    }

    #[test]
    fn the_currency_is_kept_in_capitals() {
        let amount = Amount::new(1.5, " usd ").expect("a number");

        assert_eq!(amount.currency(), "USD");
        assert_eq!(amount.value(), 1.5);
    }

    /// A balance that tells no money left, no key limit, no money spent
    /// and no credits is nothing, as a provider part answers when it has
    /// no way to read it; any one of them makes it something.
    #[test]
    fn a_balance_that_tells_nothing_is_nothing() {
        let nothing = Balance::new(None, None);
        let left = Balance::new(Amount::new(110.0, "CNY"), None);
        let spent = Balance::new(None, None)
            .with_spent_this_month(Amount::new(4.2, "USD"));
        let key_limit = Balance::new(
            None,
            Amount::new(1.0, "USD").map(|used| KeyLimit::new(used, None)),
        );

        assert!(nothing.is_nothing());
        assert!(!left.is_nothing());
        assert!(!spent.is_nothing());
        assert!(!key_limit.is_nothing());
    }

    /// Decision 19 of spec 2026-11-16-agents-mode: a balance of zero is
    /// a value the provider read, not nothing.
    #[test]
    fn a_zero_balance_is_a_value() {
        let zero = Balance::new(Amount::new(0.0, "USD"), None);

        assert!(!zero.is_nothing());
        assert_eq!(zero.left().map(Amount::value), Some(0.0));
    }

    /// A reading that names only the parts the part could not read is a
    /// reading, not the genuine empty answer of an account with no money
    /// to show.
    #[test]
    fn a_balance_of_only_missing_parts_is_not_nothing() {
        let missing_only =
            Balance::new(None, None).with_missing(vec![UsagePart::MoneyLeft]);

        assert!(!missing_only.is_nothing());
        assert_eq!(missing_only.missing(), [UsagePart::MoneyLeft]);
    }

    /// The money of a key read from an older record keeps the time it was
    /// true, apart from the time OTTY read it.
    #[test]
    fn a_balance_keeps_the_time_it_was_recorded_at() {
        let recorded_at = SystemTime::UNIX_EPOCH + Duration::from_secs(60);

        let now = Balance::new(Amount::new(1.0, "USD"), None);
        let older = now.clone().with_recorded_at(recorded_at);

        assert_eq!(now.recorded_at(), None);
        assert_eq!(older.recorded_at(), Some(recorded_at));
    }
}
