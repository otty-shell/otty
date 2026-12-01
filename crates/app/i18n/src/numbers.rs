//! How the app writes numbers, sums of money and sizes, in the user's
//! language: the sign between groups of three digits and the decimal sign
//! come from the language, and a number written short takes its words for
//! thousands, millions and billions from the catalog. Sums are dollars or
//! the currency a provider told, so the `$` and `¥` signs stay as they
//! are.

use crate::{Key, Locale, current_locale, fill_in};

/// SI size units, as the Docker CLI uses them.
const SIZE_UNITS: [&str; 5] = ["B", "kB", "MB", "GB", "TB"];

/// `number` in groups of three digits, such as "1 234 567" in English or
/// "1.234.567" in German.
///
/// ```
/// use otty_app_i18n::{Locale, set_locale, whole_number};
///
/// set_locale(Locale::En);
///
/// assert_eq!(whole_number(1_234_567), "1 234 567");
/// ```
pub fn whole_number(number: u64) -> String {
    whole_number_in(current_locale(), number)
}

/// `value` rounded to a whole number, in groups of three digits, such as
/// "3 760" or "-12".
pub fn rounded_number(value: f64) -> String {
    rounded_number_in(current_locale(), value)
}

/// A number of tokens written short: as it is below a thousand, else in
/// thousands, millions or billions with one decimal below 100 of them,
/// such as "999", "12.3K", "456K" and "1.2M" in English.
///
/// ```
/// use otty_app_i18n::{Locale, set_locale, short_count};
///
/// set_locale(Locale::En);
///
/// assert_eq!(short_count(12_345), "12.3K");
/// ```
pub fn short_count(number: u64) -> String {
    short_count_in(current_locale(), number)
}

/// A size in bytes with three significant digits and SI units, as the
/// Docker CLI shows it: "13.3 kB", "192 MB", "1.12 GB" in English.
///
/// ```
/// use otty_app_i18n::{Locale, byte_size, set_locale};
///
/// set_locale(Locale::En);
///
/// assert_eq!(byte_size(1_120_000_000), "1.12 GB");
/// ```
pub fn byte_size(bytes: u64) -> String {
    byte_size_in(current_locale(), bytes)
}

/// `cents` in dollars with cents, such as "$12.40" in English or "$12,40"
/// in Russian.
///
/// ```
/// use otty_app_i18n::{Locale, dollars, set_locale};
///
/// set_locale(Locale::En);
///
/// assert_eq!(dollars(123_457), "$1 234.57");
/// ```
pub fn dollars(cents: u64) -> String {
    dollars_in(current_locale(), cents)
}

/// An amount of money a source told in whole units of `currency`, with
/// cents: "$4.20" for US dollars or no currency, "¥110.00" for Chinese
/// yuan, else the amount and the code, such as "4.20 EUR".
pub fn money(amount: f64, currency: Option<&str>) -> String {
    money_in(current_locale(), amount, currency)
}

/// An amount that is an estimate, such as money at API prices: "~$42.10".
pub fn estimate(amount: &str) -> String {
    fill_in(current_locale(), Key::TplEstimate, &[("amount", amount)])
}

/// `number` in groups of three digits in `locale`.
pub(crate) fn whole_number_in(locale: Locale, number: u64) -> String {
    let separator = group_separator(locale);
    let digits = number.to_string();
    let mut grouped = String::with_capacity(digits.len() * 2);

    for (index, digit) in digits.chars().enumerate() {
        let left = digits.len() - index;
        if index > 0 && left.is_multiple_of(3) {
            grouped.push_str(separator);
        }
        grouped.push(digit);
    }

    grouped
}

fn rounded_number_in(locale: Locale, value: f64) -> String {
    let rounded = value.round();
    let digits = whole_number_in(locale, rounded.abs() as u64);

    if rounded < 0.0 {
        format!("-{digits}")
    } else {
        digits
    }
}

fn short_count_in(locale: Locale, number: u64) -> String {
    const UNITS: [(u64, Key); 3] = [
        (1_000_000_000, Key::TplNumberBillions),
        (1_000_000, Key::TplNumberMillions),
        (1_000, Key::TplNumberThousands),
    ];

    let Some((size, unit)) =
        UNITS.into_iter().find(|(size, _)| number >= *size)
    else {
        return format!("{number}");
    };

    let tenths = number / (size / 10);
    let whole = tenths / 10;
    let decimal = tenths % 10;
    let fraction = if whole >= 100 || decimal == 0 {
        String::new()
    } else {
        format!("{decimal}")
    };

    let short = decimal_in(locale, whole, &fraction);
    fill_in(locale, unit, &[("number", &short)])
}

fn byte_size_in(locale: Locale, bytes: u64) -> String {
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < SIZE_UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }

    let mut number = three_digits(value);
    // 999.6 kB rounds to "1000"; that is 1 MB.
    if number == "1000" && unit < SIZE_UNITS.len() - 1 {
        unit += 1;
        number = three_digits(value / 1000.0);
    }

    let (whole, fraction) = number.split_once('.').unwrap_or((&number, ""));
    let whole = whole.parse().unwrap_or(0);
    let number = decimal_in(locale, whole, fraction);
    let unit = SIZE_UNITS[unit];
    format!("{number} {unit}")
}

fn dollars_in(locale: Locale, cents: u64) -> String {
    let number =
        decimal_in(locale, cents / 100, &format!("{:02}", cents % 100));

    format!("${number}")
}

fn money_in(locale: Locale, amount: f64, currency: Option<&str>) -> String {
    let cents = (amount.abs() * 100.0).round() as u64;
    let sign = if amount < 0.0 && cents > 0 { "-" } else { "" };
    let number =
        decimal_in(locale, cents / 100, &format!("{:02}", cents % 100));

    match currency {
        None | Some("USD") => format!("{sign}${number}"),
        Some("CNY") => format!("{sign}¥{number}"),
        Some(code) => format!("{sign}{number} {code}"),
    }
}

/// `whole` in groups of three digits, then the decimal sign of `locale`
/// and the digits `fraction`, when there are any.
fn decimal_in(locale: Locale, whole: u64, fraction: &str) -> String {
    let whole = whole_number_in(locale, whole);
    if fraction.is_empty() {
        return whole;
    }

    let sign = decimal_sign(locale);
    format!("{whole}{sign}{fraction}")
}

/// What stands between groups of three digits in `locale`: a space in
/// English as OTTY has always written it, a no-break space in French and
/// Russian, a dot in German, Spanish and Portuguese, a comma in Chinese,
/// Japanese and Korean.
fn group_separator(locale: Locale) -> &'static str {
    match locale {
        Locale::Fr | Locale::Ru => "\u{a0}",
        Locale::De | Locale::Es | Locale::PtBr => ".",
        Locale::ZhCn | Locale::ZhTw | Locale::Ja | Locale::Ko => ",",
        _ => " ",
    }
}

/// The decimal sign of `locale`: a comma in French, German, Spanish,
/// Portuguese and Russian, a dot elsewhere.
fn decimal_sign(locale: Locale) -> &'static str {
    match locale {
        Locale::Fr | Locale::De | Locale::Es | Locale::PtBr | Locale::Ru => ",",
        _ => ".",
    }
}

/// `value` with three significant digits and no trailing zeros, with a
/// dot: "6.69", "34", "192".
fn three_digits(value: f64) -> String {
    let decimals = if value < 10.0 {
        2
    } else if value < 100.0 {
        1
    } else {
        0
    };

    let text = format!("{value:.decimals$}");
    if !text.contains('.') {
        return text;
    }

    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NB: &str = "\u{a0}";

    #[test]
    fn digits_are_grouped_by_the_language() {
        assert_eq!(whole_number_in(Locale::En, 1_234_567), "1 234 567");
        assert_eq!(
            whole_number_in(Locale::Ru, 1_234_567),
            format!("1{NB}234{NB}567")
        );
        assert_eq!(whole_number_in(Locale::De, 1_234_567), "1.234.567");
        assert_eq!(whole_number_in(Locale::Ja, 1_234_567), "1,234,567");
        assert_eq!(whole_number_in(Locale::De, 999), "999");
        assert_eq!(whole_number_in(Locale::En, 0), "0");
    }

    #[test]
    fn a_rounded_number_is_whole_and_grouped() {
        assert_eq!(rounded_number_in(Locale::En, 3760.4), "3 760");
        assert_eq!(rounded_number_in(Locale::En, 1_240.6), "1 241");
        assert_eq!(rounded_number_in(Locale::En, -12.0), "-12");
        assert_eq!(rounded_number_in(Locale::De, 3760.4), "3.760");
    }

    #[test]
    fn numbers_are_written_short_in_english_as_before() {
        let cases = [
            (0, "0"),
            (999, "999"),
            (1_000, "1K"),
            (12_345, "12.3K"),
            (99_960, "99.9K"),
            (456_789, "456K"),
            (1_250_000, "1.2M"),
            (3_000_000_000, "3B"),
        ];

        for (number, text) in cases {
            assert_eq!(short_count_in(Locale::En, number), text, "{number}");
        }
    }

    #[test]
    fn a_short_number_takes_the_words_and_the_decimal_sign_of_the_language() {
        assert_eq!(short_count_in(Locale::Ru, 12_345), format!("12,3{NB}тыс."));
        assert_eq!(
            short_count_in(Locale::Ru, 1_250_000),
            format!("1,2{NB}млн")
        );
        assert_eq!(
            short_count_in(Locale::Ru, 3_000_000_000),
            format!("3{NB}млрд")
        );
        assert_eq!(short_count_in(Locale::De, 12_345), format!("12,3{NB}Tsd."));
        assert_eq!(
            short_count_in(Locale::De, 1_250_000),
            format!("1,2{NB}Mio.")
        );
        assert_eq!(short_count_in(Locale::Ja, 12_345), "12.3K");
        assert_eq!(short_count_in(Locale::Ru, 999), "999");
    }

    #[test]
    fn sizes_keep_three_significant_digits() {
        let cases = [
            (0, "0 B"),
            (999, "999 B"),
            (2_300, "2.3 kB"),
            (13_312, "13.3 kB"),
            (1_234_567, "1.23 MB"),
            (6_685_392, "6.69 MB"),
            (34_000_000, "34 MB"),
            (192_000_000, "192 MB"),
            (1_120_000_000, "1.12 GB"),
            (1_100_000_000, "1.1 GB"),
            (2_500_000_000_000, "2.5 TB"),
        ];

        for (bytes, text) in cases {
            assert_eq!(byte_size_in(Locale::En, bytes), text, "{bytes}");
        }
    }

    #[test]
    fn a_size_just_under_a_unit_rounds_up_into_it() {
        assert_eq!(byte_size_in(Locale::En, 999_999), "1 MB");
    }

    #[test]
    fn a_size_takes_the_decimal_sign_of_the_language() {
        assert_eq!(byte_size_in(Locale::Ru, 1_234_567), "1,23 MB");
        assert_eq!(byte_size_in(Locale::De, 13_312), "13,3 kB");
        assert_eq!(byte_size_in(Locale::Ja, 13_312), "13.3 kB");
    }

    #[test]
    fn dollars_are_written_with_cents() {
        assert_eq!(dollars_in(Locale::En, 0), "$0.00");
        assert_eq!(dollars_in(Locale::En, 1), "$0.01");
        assert_eq!(dollars_in(Locale::En, 1_240), "$12.40");
        assert_eq!(dollars_in(Locale::En, 123_457), "$1 234.57");
        assert_eq!(dollars_in(Locale::Ru, 123_457), format!("$1{NB}234,57"));
        assert_eq!(dollars_in(Locale::De, 123_457), "$1.234,57");
        assert_eq!(dollars_in(Locale::Ja, 123_457), "$1,234.57");
    }

    #[test]
    fn money_of_a_source_is_written_in_its_currency() {
        assert_eq!(money_in(Locale::En, 4.2, Some("USD")), "$4.20");
        assert_eq!(money_in(Locale::En, 50.0, None), "$50.00");
        assert_eq!(money_in(Locale::En, 1234.5, Some("EUR")), "1 234.50 EUR");
        assert_eq!(money_in(Locale::En, 110.0, Some("CNY")), "¥110.00");
        assert_eq!(money_in(Locale::En, -3.5, None), "-$3.50");
        assert_eq!(money_in(Locale::De, 1234.5, Some("EUR")), "1.234,50 EUR");
    }

    #[test]
    fn an_estimate_starts_with_a_tilde() {
        assert_eq!(
            fill_in(Locale::En, Key::TplEstimate, &[("amount", "$42.10")]),
            "~$42.10"
        );
    }
}
