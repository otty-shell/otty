//! When a usage window resets or a credits pool renews, written with its
//! exact time in the user's time zone (spec Decision 10).

use std::time::SystemTime;

use jiff::tz::TimeZone;
use otty_app_i18n::{self as i18n, Key};

use super::time_text::{
    DAY, MINUTE, clock_text, date_text, duration_text, local_now,
};

/// The farthest day ahead still named by its day of the week; a later one
/// is named by its date, so no day name stands for two dates.
const LAST_DAY_BY_NAME: i64 = 6;
/// The days of the week, Monday first, as a reset is written with them:
/// some languages write the day as "on Thursday" there.
const WEEKDAY_KEYS: [Key; 7] = [
    Key::AgentsWeekdayMonday,
    Key::AgentsWeekdayTuesday,
    Key::AgentsWeekdayWednesday,
    Key::AgentsWeekdayThursday,
    Key::AgentsWeekdayFriday,
    Key::AgentsWeekdaySaturday,
    Key::AgentsWeekdaySunday,
];

/// The reset at `resets_at` seen at `now`, in the user's `time_zone`, or
/// in UTC when it is not known:
/// "Resets in 2 h 10 min, at 15:30" within a day, "Resets on Thursday at
/// 09:00" within six days, "Resets on Nov 23 at 09:00" later. A reset
/// within the minute is "Resets now". A reset at `now` or already past
/// leaves the next one unknown: no countdown is made up (review of PR
/// #140, point 3).
pub(crate) fn resets_text(
    now: SystemTime,
    resets_at: SystemTime,
    time_zone: Option<&TimeZone>,
) -> String {
    if resets_at <= now {
        return i18n::t(Key::AgentsNextResetUnknown).to_string();
    }

    let seconds_left = resets_at
        .duration_since(now)
        .map_or(0, |left| left.as_secs());
    if seconds_left < MINUTE {
        return i18n::t(Key::AgentsResetsNow).to_string();
    }

    let local = local_now(now, time_zone);
    let time = clock_text(&local, resets_at, time_zone.is_some());

    if seconds_left < DAY {
        return i18n::filled(
            Key::TplAgentsResetsInAt,
            &[("duration", &duration_text(seconds_left)), ("time", &time)],
        );
    }

    let date = local.date_of(resets_at);
    if local.days_until(resets_at) <= LAST_DAY_BY_NAME {
        return i18n::filled(
            Key::TplAgentsResetsOnDay,
            &[
                ("day", weekday_name(date.weekday().to_monday_one_offset())),
                ("time", &time),
            ],
        );
    }

    i18n::filled(
        Key::TplAgentsResetsOnDate,
        &[("date", &date_text(date)), ("time", &time)],
    )
}

/// The name of the day of the week `weekday`, from 1 for Monday to 7 for
/// Sunday, as a reset is written with it, such as "Thursday"; empty out of
/// that range.
fn weekday_name(weekday: i8) -> &'static str {
    let key = usize::try_from(weekday)
        .ok()
        .and_then(|number| number.checked_sub(1))
        .and_then(|index| WEEKDAY_KEYS.get(index));

    key.map_or("", |key| i18n::t(*key))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use otty_app_i18n::{self as i18n, Key};

    use super::*;
    use crate::model::time_text::HOUR;
    use crate::testing::{berlin, moscow};

    /// Monday, 2026-11-16, 10:00 UTC: 13:00 in Moscow.
    fn monday() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_794_823_200)
    }

    fn after(seconds: u64) -> SystemTime {
        monday() + Duration::from_secs(seconds)
    }

    fn resets_in(duration: &str, time: &str) -> String {
        i18n::filled(
            Key::TplAgentsResetsInAt,
            &[("duration", duration), ("time", time)],
        )
    }

    fn hours_minutes(hours: &str, minutes: &str) -> String {
        i18n::filled(
            Key::TplAgentsDurationHoursMinutes,
            &[("hours", hours), ("minutes", minutes)],
        )
    }

    fn resets_on_day(weekday: i8, time: &str) -> String {
        i18n::filled(
            Key::TplAgentsResetsOnDay,
            &[("day", weekday_name(weekday)), ("time", time)],
        )
    }

    fn in_utc(time: &str) -> String {
        i18n::filled(Key::TplAgentsTimeUtc, &[("time", time)])
    }

    #[test]
    fn within_a_day_the_reset_says_how_long_and_at_what_time() {
        let in_moscow = |seconds: u64| {
            resets_text(monday(), after(seconds), Some(&moscow()))
        };

        assert_eq!(
            in_moscow(2 * HOUR + 10 * MINUTE + 59),
            resets_in(&hours_minutes("2", "10"), "15:10")
        );
        assert_eq!(
            in_moscow(3 * HOUR),
            resets_in(&i18n::with_count(Key::TplHours, 3), "16:00")
        );
        assert_eq!(
            in_moscow(40 * MINUTE),
            resets_in(&i18n::with_count(Key::TplMinutes, 40), "13:40")
        );
        assert_eq!(
            in_moscow(DAY - MINUTE),
            resets_in(&hours_minutes("23", "59"), "12:59"),
            "tomorrow, but within a day"
        );
    }

    #[test]
    fn a_day_of_the_week_is_named_from_monday_to_sunday_only() {
        assert_eq!(weekday_name(1), i18n::t(Key::AgentsWeekdayMonday));
        assert_eq!(weekday_name(7), i18n::t(Key::AgentsWeekdaySunday));
        assert_eq!(weekday_name(0), "", "a day out of range has no name");
        assert_eq!(weekday_name(8), "", "a day out of range has no name");
    }

    #[test]
    fn within_six_days_the_reset_names_the_day_of_the_week() {
        let thursday_nine = after(3 * DAY - 4 * HOUR);
        let sunday_late = after(6 * DAY + 10 * HOUR);

        assert_eq!(
            resets_text(monday(), thursday_nine, Some(&moscow())),
            resets_on_day(4, "09:00")
        );
        assert_eq!(
            resets_text(monday(), sunday_late, Some(&moscow())),
            resets_on_day(7, "23:00")
        );
    }

    #[test]
    fn later_the_reset_names_the_date() {
        let next_monday_nine = after(7 * DAY - 4 * HOUR);

        let text = resets_text(monday(), next_monday_nine, Some(&moscow()));

        let date = i18n::filled(
            Key::TplAgentsMonthDay,
            &[("month", i18n::month_short_name(11)), ("day", "23")],
        );
        assert_eq!(
            text,
            i18n::filled(
                Key::TplAgentsResetsOnDate,
                &[("date", &date), ("time", "09:00")]
            )
        );
    }

    #[test]
    fn a_reset_after_the_end_of_summer_time_is_written_with_its_offset() {
        // Saturday 2026-10-24, 12:00 UTC: 14:00 in Berlin, on summer time.
        let saturday = monday() - Duration::from_secs(23 * DAY - 2 * HOUR);
        // Sunday, 22:30 UTC, after summer time ended: 23:30 in Berlin, not
        // 00:30 on Monday as with the summer offset of now.
        let sunday_late =
            saturday + Duration::from_secs(34 * HOUR + 30 * MINUTE);

        assert_eq!(
            resets_text(saturday, sunday_late, Some(&berlin())),
            resets_on_day(7, "23:30")
        );
    }

    #[test]
    fn a_reset_within_the_minute_is_now() {
        assert_eq!(
            resets_text(monday(), after(30), Some(&moscow())),
            i18n::t(Key::AgentsResetsNow)
        );
    }

    /// Review of PR #140, point 3: once a known reset passed, no countdown
    /// is made up; the next reset is unknown until a read tells it.
    #[test]
    fn a_reset_that_passed_leaves_the_next_one_unknown() {
        let past = monday() - Duration::from_secs(HOUR);

        assert_eq!(
            resets_text(monday(), past, Some(&moscow())),
            i18n::t(Key::AgentsNextResetUnknown)
        );
        assert_eq!(
            resets_text(monday(), monday(), Some(&moscow())),
            i18n::t(Key::AgentsNextResetUnknown)
        );
    }

    #[test]
    fn with_no_known_time_zone_the_times_are_in_utc_and_say_so() {
        let soon = after(2 * HOUR + 10 * MINUTE);
        let thursday = after(3 * DAY - 4 * HOUR);

        assert_eq!(
            resets_text(monday(), soon, None),
            resets_in(&hours_minutes("2", "10"), &in_utc("12:10"))
        );
        assert_eq!(
            resets_text(monday(), thursday, None),
            resets_on_day(4, &in_utc("06:00"))
        );
    }
}
