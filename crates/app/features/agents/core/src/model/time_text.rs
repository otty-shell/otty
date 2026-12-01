//! How the dashboard writes a date, a clock time and a length of time,
//! in the user's time zone, or in UTC when it is not known: "Nov 16,
//! 2026, 10:00", "Nov 13", "15:30" and "2 h 10 min".

use std::time::SystemTime;

use jiff::civil::Date;
use jiff::tz::TimeZone;
use otty_agents::LocalNow;
use otty_app_i18n::{self as i18n, Key};

use super::UNKNOWN;

/// Seconds in a minute.
pub(crate) const MINUTE: u64 = 60;
/// Seconds in an hour.
pub(crate) const HOUR: u64 = 60 * MINUTE;
/// Seconds in a day.
pub(crate) const DAY: u64 = 24 * HOUR;

/// The clock time of `time` in the time zone of `local`, such as "15:30";
/// with "UTC" after it when the user's time zone is not known.
pub(crate) fn clock_text(
    local: &LocalNow,
    time: SystemTime,
    is_local: bool,
) -> String {
    let clock = local.time_of_day(time).strftime("%H:%M").to_string();

    if is_local {
        return clock;
    }
    i18n::filled(Key::TplAgentsTimeUtc, &[("time", &clock)])
}

/// The date and the clock time of `time`, such as "Nov 16, 2026, 10:00",
/// in the user's `time_zone`, or in UTC when it is not known.
pub(crate) fn date_time_text(
    time: SystemTime,
    time_zone: Option<&TimeZone>,
) -> String {
    let local = local_now(time, time_zone);
    let date = local.date_of(time);
    let month_day = date_text(date);
    let year = date.year().to_string();
    let clock = clock_text(&local, time, time_zone.is_some());

    i18n::filled(
        Key::TplAgentsDateTime,
        &[("date", &month_day), ("year", &year), ("time", &clock)],
    )
}

/// The date and the clock time of `time`, as [`date_time_text`] writes
/// it, or "—" when the time is not known, such as the first activity of
/// an empty project.
pub(crate) fn date_time_or_unknown(
    time: Option<SystemTime>,
    time_zone: Option<&TimeZone>,
) -> String {
    time.map_or_else(
        || String::from(UNKNOWN),
        |time| date_time_text(time, time_zone),
    )
}

/// A date as the dashboard writes it, its month and its day in the user's
/// language, such as "Nov 13".
pub(crate) fn date_text(date: Date) -> String {
    let day = date.day().to_string();

    i18n::filled(
        Key::TplAgentsMonthDay,
        &[
            ("month", i18n::month_short_name(date.month())),
            ("day", &day),
        ],
    )
}

/// How long `seconds` are, in whole hours and minutes: "2 h 10 min",
/// "3 h" or "40 min".
pub(crate) fn duration_text(seconds: u64) -> String {
    let hours = seconds / HOUR;
    let minutes = seconds % HOUR / MINUTE;

    match (hours, minutes) {
        (0, minutes) => i18n::with_count(Key::TplMinutes, minutes),
        (hours, 0) => i18n::with_count(Key::TplHours, hours),
        (hours, minutes) => i18n::filled(
            Key::TplAgentsDurationHoursMinutes,
            &[
                ("hours", &format!("{hours}")),
                ("minutes", &format!("{minutes}")),
            ],
        ),
    }
}

/// The time `now` in the user's `time_zone`, or in UTC when it is not
/// known.
pub(crate) fn local_now(
    now: SystemTime,
    time_zone: Option<&TimeZone>,
) -> LocalNow {
    let time_zone = time_zone.cloned().unwrap_or(TimeZone::UTC);

    LocalNow::new(now, time_zone)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_not_known_is_a_dash() {
        let time = SystemTime::UNIX_EPOCH;

        assert_eq!(date_time_or_unknown(None, None), UNKNOWN);
        assert_eq!(
            date_time_or_unknown(Some(time), None),
            date_time_text(time, None)
        );
    }

    #[test]
    fn a_date_is_written_as_its_month_and_day() {
        assert_eq!(
            date_text(jiff::civil::date(2026, 3, 7)),
            i18n::filled(
                Key::TplAgentsMonthDay,
                &[("month", i18n::month_short_name(3)), ("day", "7")]
            )
        );
    }
}
