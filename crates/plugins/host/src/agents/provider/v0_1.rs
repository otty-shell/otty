//! The bindings of the provider contract `otty:agents-provider@0.1.0`,
//! from the WIT files of `otty-plugin-sdk`, kept for the plugins built for
//! it, and the conversions between its types and those of the newest
//! version. The domain's shared values and OTTY's price list are those of
//! the agent contract's bindings, so a need, a read error and a priced
//! cost cross as they are.
//!
//! Usage of 0.1 names no part it could not read: it comes as complete,
//! with no `missing` (spec 2026-11-16-agents-mode, Decision 19).

use crate::agents::provider::v0_1::exports::otty::agents_provider::provider as old;
use crate::agents::provider::{
    Account, AccountKind, AccountUsage, Bill, Credits, DayCost, DayRange,
    ExtraUsage, Found, GivenKey, KeyLimit, LimitWindow, LoginFolder, Money,
};

wasmtime::component::bindgen!({
    path: [
        "../sdk/wit/host/0.1.0",
        "../sdk/wit/agents-agent/0.1.0",
        "../sdk/wit/agents-provider/0.1.0",
    ],
    world: "otty:agents-provider/provider-part@0.1.0",
    additional_derives: [PartialEq, serde::Serialize, serde::Deserialize],
    with: {
        "otty:host@0.1.0": crate::operations::v0_1::otty::host,
        "otty:agents-agent/types@0.1.0": crate::agents::agent::v0_1::otty::agents_agent::types,
        "otty:agents-agent/prices@0.1.0": crate::agents::agent::v0_1::otty::agents_agent::prices,
    },
});

impl From<&LoginFolder> for old::LoginFolder {
    fn from(folder: &LoginFolder) -> Self {
        match folder {
            LoginFolder::Profile(profile) => {
                old::LoginFolder::Profile(profile.clone())
            },
            LoginFolder::OwnLogin(own) => {
                old::LoginFolder::OwnLogin(own.clone())
            },
        }
    }
}

impl From<old::LoginFolder> for LoginFolder {
    fn from(folder: old::LoginFolder) -> Self {
        match folder {
            old::LoginFolder::Profile(profile) => LoginFolder::Profile(profile),
            old::LoginFolder::OwnLogin(own) => LoginFolder::OwnLogin(own),
        }
    }
}

impl From<AccountKind> for old::AccountKind {
    fn from(kind: AccountKind) -> Self {
        match kind {
            AccountKind::Subscription => old::AccountKind::Subscription,
            AccountKind::Key => old::AccountKind::Key,
            AccountKind::Organization => old::AccountKind::Organization,
        }
    }
}

impl From<old::AccountKind> for AccountKind {
    fn from(kind: old::AccountKind) -> Self {
        match kind {
            old::AccountKind::Subscription => AccountKind::Subscription,
            old::AccountKind::Key => AccountKind::Key,
            old::AccountKind::Organization => AccountKind::Organization,
        }
    }
}

impl From<&Account> for old::Account {
    fn from(account: &Account) -> Self {
        old::Account {
            id: account.id.clone(),
            name: account.name.clone(),
            kind: account.kind.into(),
            plan: account.plan.clone(),
            found_in: account.found_in.iter().map(Into::into).collect(),
            needs: account.needs.clone(),
        }
    }
}

impl From<old::Account> for Account {
    fn from(account: old::Account) -> Self {
        Account {
            id: account.id,
            name: account.name,
            kind: account.kind.into(),
            plan: account.plan,
            found_in: account.found_in.into_iter().map(Into::into).collect(),
            needs: account.needs,
        }
    }
}

impl From<old::Found> for Found {
    fn from(found: old::Found) -> Self {
        Found {
            accounts: found.accounts.into_iter().map(Into::into).collect(),
            needs: found.needs,
        }
    }
}

impl From<&GivenKey> for old::GivenKey {
    fn from(given: &GivenKey) -> Self {
        old::GivenKey {
            slot: given.slot.clone(),
            key: given.key.clone(),
        }
    }
}

impl From<&DayRange> for old::DayRange {
    fn from(days: &DayRange) -> Self {
        old::DayRange {
            first: days.first.clone(),
            last: days.last.clone(),
        }
    }
}

impl From<old::Money> for Money {
    fn from(money: old::Money) -> Self {
        Money {
            amount: money.amount,
            currency: money.currency,
            by_kind: money.by_kind,
        }
    }
}

impl From<old::LimitWindow> for LimitWindow {
    fn from(window: old::LimitWindow) -> Self {
        LimitWindow {
            length_minutes: window.length_minutes,
            model: window.model,
            percent_used: window.percent_used,
            resets_at_ms: window.resets_at_ms,
            reset_text: window.reset_text,
        }
    }
}

impl From<old::Credits> for Credits {
    fn from(credits: old::Credits) -> Self {
        Credits {
            left: credits.left,
            used: credits.used,
            pool: credits.pool,
            renews_at_ms: credits.renews_at_ms,
            is_unlimited: credits.is_unlimited,
        }
    }
}

impl From<old::KeyLimit> for KeyLimit {
    fn from(limit: old::KeyLimit) -> Self {
        KeyLimit {
            used: limit.used.into(),
            limit: limit.limit.map(Into::into),
        }
    }
}

impl From<old::ExtraUsage> for ExtraUsage {
    fn from(extra: old::ExtraUsage) -> Self {
        ExtraUsage {
            used: extra.used,
            monthly_limit: extra.monthly_limit,
            currency: extra.currency,
        }
    }
}

impl From<old::AccountUsage> for AccountUsage {
    /// The usage of a 0.1 plugin, which can not name a part it could not
    /// read: complete, as OTTY took it before 0.2.
    fn from(usage: old::AccountUsage) -> Self {
        AccountUsage {
            windows: usage.windows.into_iter().map(Into::into).collect(),
            credits: usage.credits.map(Into::into),
            extra_usage: usage.extra_usage.map(Into::into),
            left: usage.left.map(Into::into),
            key_limit: usage.key_limit.map(Into::into),
            spent_this_month: usage.spent_this_month.map(Into::into),
            plan: usage.plan,
            recorded_at_ms: usage.recorded_at_ms,
            missing: Vec::new(),
        }
    }
}

impl From<old::DayCost> for DayCost {
    fn from(day: old::DayCost) -> Self {
        DayCost {
            day: day.day,
            cost: day.cost.into(),
        }
    }
}

impl From<old::Bill> for Bill {
    fn from(bill: old::Bill) -> Self {
        Bill {
            days: bill.days.into_iter().map(Into::into).collect(),
        }
    }
}
