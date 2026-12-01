//! The bill of an organization as a provider part reads it (spec
//! Decision 9; issue 15 of spec 2026-11-19-agent-plugins): the days OTTY
//! asks for and the money the part gave for each, in the values of the
//! provider contract. Which days a bill has is [`BillDays`]'s.

use std::time::SystemTime;

use jiff::civil::Date;
use otty_agents::{
    Account, Bill, BillDays, DayCost, Dollars, GivenKey, SourceError,
    Unavailable, read_given_keys,
};
use otty_plugin_host::agents::provider::{
    Bill as PartBill, DayCost as PartDay, DayRange,
};

use crate::provider::PluginProvider;

/// The bill up to `now` of `organization`, read once for it (spec
/// Decision 9) by the provider part of `providers` that found it, in the
/// folders it was found in, with the keys the user gave for it (`given`);
/// `env_var` gives the value of an environment variable, for a key kept
/// in one. With no such part there is no bill: "not available", and
/// nothing is sent.
///
/// Each given key is read from its file or its variable, used for this
/// read only and never kept: the part gets only a handle to it.
pub fn read_bill(
    providers: &[PluginProvider],
    organization: &Account,
    given: &[GivenKey],
    now: SystemTime,
    env_var: impl Fn(&str) -> Option<String>,
) -> Result<Bill, SourceError> {
    let part = providers
        .iter()
        .find(|part| part.reads(organization))
        .ok_or(SourceError::NotAvailable(Unavailable::NoBill))?;

    let given = read_given_keys(given, &env_var)?;

    part.read_bill(organization, &given, now)
}

/// `days` as the provider contract asks for them, `YYYY-MM-DD`.
pub(crate) fn day_range(days: &BillDays) -> DayRange {
    DayRange {
        first: days.first().to_string(),
        last: days.last().to_string(),
    }
}

/// The bill of `days` from what the part read, `read`. A day that is not
/// a date, an amount in another currency than US dollars and one that is
/// not a number are left out.
pub(crate) fn bill_of(days: &BillDays, read: &PartBill) -> Bill {
    days.bill_of(read.days.iter().filter_map(day_cost))
}

/// The money of one day the part read, as OTTY keeps it; `None` for a day
/// that is not a date, or money that is not a number of US dollars.
fn day_cost(day: &PartDay) -> Option<DayCost> {
    let date = day.day.parse::<Date>().ok()?;
    if !day.cost.currency.eq_ignore_ascii_case("USD") {
        return None;
    }
    let cost = Dollars::from_dollars(day.cost.amount)?;

    Some(DayCost::new(date, cost))
}

#[cfg(test)]
mod tests {
    use otty_agents::{AccountKind, KeyRef, ProviderId};
    use otty_plugin_host::agents::provider::Money;

    use super::*;
    use crate::provider::MockProviderPartCalls;
    use crate::testing::{NOW, at, dollars, organization};

    fn part_day(day: &str, amount: f64, currency: &str) -> PartDay {
        PartDay {
            day: day.to_string(),
            cost: Money {
                amount,
                currency: currency.to_string(),
                by_kind: None,
            },
        }
    }

    #[test]
    fn the_days_are_asked_for_as_dates() {
        let range = day_range(&BillDays::up_to(at(NOW)));

        assert_eq!(range.first, "2026-10-17");
        assert_eq!(range.last, "2026-11-16");
    }

    #[test]
    fn the_money_of_each_day_is_in_the_bill_in_any_case_of_usd() {
        let read = PartBill {
            days: vec![
                part_day("2026-11-01", 1.5, "USD"),
                part_day("2026-11-16", 2.0, "usd"),
                part_day("2026-11-16", 0.25, "USD"),
            ],
        };

        let bill = bill_of(&BillDays::up_to(at(NOW)), &read);

        assert_eq!(bill.today(), Dollars::from_micro_dollars(2_250_000));
        assert_eq!(bill.this_month(), Dollars::from_micro_dollars(3_750_000));
    }

    #[test]
    fn what_can_not_be_read_is_left_out() {
        let read = PartBill {
            days: vec![
                part_day("yesterday", 5.0, "USD"),
                part_day("2026-11-16", 5.0, "EUR"),
                part_day("2026-11-16", -5.0, "USD"),
                part_day("2026-11-16", f64::NAN, "USD"),
                part_day("2026-11-16", 1.0, "USD"),
            ],
        };

        let bill = bill_of(&BillDays::up_to(at(NOW)), &read);

        assert_eq!(bill.today(), dollars(1));
        assert_eq!(bill.this_month(), dollars(1));
    }

    /// The provider part of Anthropic of the plugin `example`, whose bill
    /// is read `times`.
    fn anthropic_part(times: usize) -> PluginProvider {
        let mut calls = MockProviderPartCalls::new();
        calls
            .expect_read_bill()
            .withf(|account, given, days| {
                account.id == "org:made-up-org"
                    && matches!(given, [otty_plugin_process::GivenKey { slot, key }]
                        if slot == "admin" && key == "made-up-key")
                    && days.last == "2026-11-16"
            })
            .times(times)
            .returning(|_, _, _| Ok(PartBill { days: Vec::new() }));

        PluginProvider::made_up("anthropic", &["claude-code"], calls)
    }

    fn given_admin() -> Vec<GivenKey> {
        vec![GivenKey::new(
            "admin",
            KeyRef::EnvVar("ANTHROPIC_ORG_KEY".to_string()),
        )]
    }

    fn org_key(name: &str) -> Option<String> {
        (name == "ANTHROPIC_ORG_KEY").then(|| String::from("made-up-key"))
    }

    #[test]
    fn an_organization_no_part_found_has_no_bill() {
        let of_another_plugin = Account::new(
            "another",
            ProviderId::new("anthropic"),
            "org:made-up-org",
            "Made-up org",
            AccountKind::Organization,
            Vec::new(),
        );

        let no_part = read_bill(
            &[],
            &organization("made-up-org"),
            &given_admin(),
            at(NOW),
            org_key,
        );
        let other_plugin = read_bill(
            &[anthropic_part(0)],
            &of_another_plugin,
            &given_admin(),
            at(NOW),
            org_key,
        );

        for read in [no_part, other_plugin] {
            assert_eq!(
                read,
                Err(SourceError::NotAvailable(Unavailable::NoBill))
            );
        }
    }

    /// Issue 20: the bill is read by the part that found the
    /// organization, with the key the user gave under its slot, as a
    /// handle.
    #[test]
    fn the_bill_is_read_with_the_given_keys() {
        let read = read_bill(
            &[anthropic_part(1)],
            &organization("made-up-org"),
            &given_admin(),
            at(NOW),
            org_key,
        );
        let unset = read_bill(
            &[anthropic_part(0)],
            &organization("made-up-org"),
            &given_admin(),
            at(NOW),
            |_| None,
        );

        assert_eq!(read.map(|bill| bill.days().len()), Ok(31));
        assert!(matches!(
            unset,
            Err(SourceError::NotAvailable(Unavailable::KeyMissing(_)))
        ));
    }
}
