//! The kept list prices: the parsed rows of the last fetch in
//! `model_price`, in micro-dollars, and the time of the fetch in
//! `prices.fetched_at` of `app_value`, for the once-a-day rule. Each fetch
//! replaces the whole table. A row is kept by its provider and its model;
//! the maker's own price has the provider `''`.

use std::time::{Duration, UNIX_EPOCH};

use otty_agents::{
    Dollars, FetchedPrices, ModelPrice, PriceTable, TokenPrices,
};
use rusqlite::{Connection, Row};

use crate::app_values::{self, PRICES_FETCHED_AT};
use crate::error::StateError;

/// The kept prices with the time they were fetched, or `None` before the
/// first fetch.
pub(crate) fn read(
    connection: &Connection,
) -> Result<Option<FetchedPrices>, StateError> {
    let fetched_at: Option<u64> =
        app_values::read(connection, PRICES_FETCHED_AT)?;
    let Some(fetched_at) = fetched_at else {
        return Ok(None);
    };

    let mut statement = connection.prepare(
        "SELECT provider, model, input, cached, cache_written, output,
                long_over_tokens, long_input, long_cached, long_cache_written,
                long_output
         FROM model_price",
    )?;
    let models = statement
        .query_map([], |row| {
            let standard = TokenPrices {
                input: dollars(whole(row, 2)?),
                cached: dollars(whole(row, 3)?),
                cache_written: dollars(whole(row, 4)?),
                output: dollars(whole(row, 5)?),
            };
            let long = (
                whole_or_none(row, 6)?,
                whole_or_none(row, 7)?,
                whole_or_none(row, 8)?,
                whole_or_none(row, 9)?,
                whole_or_none(row, 10)?,
            );

            let mut price =
                ModelPrice::new(&row.get::<_, String>(1)?, standard);
            let provider: String = row.get(0)?;
            if !provider.is_empty() {
                price = price.with_provider(&provider);
            }
            if let (
                Some(over_tokens),
                Some(input),
                Some(cached),
                Some(written),
                Some(output),
            ) = long
            {
                let long_prices = TokenPrices {
                    input: dollars(input),
                    cached: dollars(cached),
                    cache_written: dollars(written),
                    output: dollars(output),
                };
                price = price.with_long_prompt(over_tokens, long_prices);
            }
            Ok(price)
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let fetched_at = UNIX_EPOCH + Duration::from_secs(fetched_at);
    Ok(Some(FetchedPrices::new(
        PriceTable::new(models),
        fetched_at,
    )))
}

/// Keep `fetched` in place of the kept prices.
pub(crate) fn write(
    connection: &Connection,
    fetched: &FetchedPrices,
) -> Result<(), StateError> {
    let fetched_at = fetched
        .fetched_at()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());

    connection.execute("DELETE FROM model_price", [])?;

    let mut insert = connection.prepare(
        "INSERT INTO model_price
         (provider, model, input, cached, cache_written, output,
          long_over_tokens, long_input, long_cached, long_cache_written,
          long_output)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
    )?;
    for price in fetched.table().prices() {
        let standard = price.standard();
        let long = price.long_prompt();
        let long_prices = long.map(|long| long.prices());

        insert.execute((
            price.provider().unwrap_or_default(),
            price.model(),
            stored(standard.input.micro_dollars())?,
            stored(standard.cached.micro_dollars())?,
            stored(standard.cache_written.micro_dollars())?,
            stored(standard.output.micro_dollars())?,
            long.map(|long| stored(long.over_tokens())).transpose()?,
            long_prices
                .map(|prices| stored(prices.input.micro_dollars()))
                .transpose()?,
            long_prices
                .map(|prices| stored(prices.cached.micro_dollars()))
                .transpose()?,
            long_prices
                .map(|prices| stored(prices.cache_written.micro_dollars()))
                .transpose()?,
            long_prices
                .map(|prices| stored(prices.output.micro_dollars()))
                .transpose()?,
        ))?;
    }
    app_values::write(connection, PRICES_FETCHED_AT, &fetched_at)?;

    Ok(())
}

/// The money of `micro_dollars`.
fn dollars(micro_dollars: u64) -> Dollars {
    Dollars::from_micro_dollars(micro_dollars)
}

/// `value` as SQLite keeps whole numbers, which go up to `i64::MAX`.
fn stored(value: u64) -> Result<i64, StateError> {
    i64::try_from(value).map_err(|error| {
        StateError::Sqlite(rusqlite::Error::ToSqlConversionFailure(Box::new(
            error,
        )))
    })
}

/// The whole number of `column`, which is never below zero.
fn whole(row: &Row<'_>, column: usize) -> rusqlite::Result<u64> {
    let value: i64 = row.get(column)?;

    u64::try_from(value)
        .map_err(|_| rusqlite::Error::IntegralValueOutOfRange(column, value))
}

/// The whole number of `column`, or `None` when it holds none.
fn whole_or_none(
    row: &Row<'_>,
    column: usize,
) -> rusqlite::Result<Option<u64>> {
    let value: Option<i64> = row.get(column)?;

    value
        .map(|value| {
            u64::try_from(value).map_err(|_| {
                rusqlite::Error::IntegralValueOutOfRange(column, value)
            })
        })
        .transpose()
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use otty_app_testing::temp_dir::TempDir;

    use super::*;
    use crate::testing::store_in;

    fn prices(input: u64, output: u64) -> TokenPrices {
        TokenPrices {
            input: Dollars::from_micro_dollars(input),
            cached: Dollars::from_micro_dollars(input / 10),
            cache_written: Dollars::from_micro_dollars(input * 2),
            output: Dollars::from_micro_dollars(output),
        }
    }

    fn fetched_at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(seconds)
    }

    /// The maker's own price and a cloud's price of one model, and a model
    /// with a long-prompt price.
    fn table() -> PriceTable {
        PriceTable::new(vec![
            ModelPrice::new("claude-sonnet-4-5", prices(3_000_000, 15_000_000)),
            ModelPrice::new("claude-sonnet-4-5", prices(3_300_000, 16_500_000))
                .with_provider("vertex_ai"),
            ModelPrice::new("gemini-2.5-pro", prices(1_250_000, 10_000_000))
                .with_long_prompt(200_000, prices(2_500_000, 15_000_000)),
        ])
    }

    #[test]
    fn kept_prices_are_read_back_the_same() {
        let folder = TempDir::new("state-prices");
        let store = store_in(&folder);
        let fetched = FetchedPrices::new(table(), fetched_at(1_763_600_000));

        store.write_prices(&fetched).expect("the prices are kept");
        let read = store.read_prices().expect("the prices are read");

        assert_eq!(read, Some(fetched));
    }

    #[test]
    fn no_fetch_yet_reads_as_none() {
        let folder = TempDir::new("state-prices-none");
        let store = store_in(&folder);

        assert_eq!(store.read_prices().expect("read"), None);
    }

    #[test]
    fn a_new_fetch_replaces_the_whole_table() {
        let folder = TempDir::new("state-prices-replace");
        let store = store_in(&folder);
        store
            .write_prices(&FetchedPrices::new(
                table(),
                fetched_at(1_763_600_000),
            ))
            .expect("the first prices are kept");
        let second = FetchedPrices::new(
            PriceTable::new(vec![ModelPrice::new(
                "gpt-5",
                prices(1_250_000, 10_000_000),
            )]),
            fetched_at(1_763_700_000),
        );

        store
            .write_prices(&second)
            .expect("the second prices are kept");

        assert_eq!(store.read_prices().expect("read"), Some(second));
    }
}
