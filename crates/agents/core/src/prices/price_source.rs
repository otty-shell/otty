//! Where the list prices of the money estimate come from (spec Decisions 5
//! and 16): the LiteLLM price table, fetched at most once a day and kept
//! between runs, then the kept prices when the fetch fails.

use std::time::{Duration, SystemTime};

use crate::error::{SourceError, Unavailable};
use crate::prices::https::{HttpsGet, UreqClient, ok_body};
use crate::prices::litellm::read_litellm;
use crate::prices::price_table::PriceTable;
use crate::source_id::SourceId;
use crate::walk::{Answer, SourceFailure, walk};

/// The address of the LiteLLM price table.
const LITELLM_URL: &str = "https://raw.githubusercontent.com/BerriAI/litellm/main/model_prices_and_context_window.json";
/// How long fetched prices are used before they are fetched again.
const FETCH_PERIOD: Duration = Duration::from_secs(24 * 3600);

/// List prices and when they were fetched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchedPrices {
    table: PriceTable,
    fetched_at: SystemTime,
}

impl FetchedPrices {
    /// The prices.
    pub fn table(&self) -> &PriceTable {
        &self.table
    }

    /// When the prices were fetched.
    pub fn fetched_at(&self) -> SystemTime {
        self.fetched_at
    }

    /// The prices of `table`, fetched at `fetched_at`.
    ///
    /// ```
    /// use std::time::SystemTime;
    ///
    /// use otty_agents::{FetchedPrices, PriceTable};
    ///
    /// let prices =
    ///     FetchedPrices::new(PriceTable::default(), SystemTime::UNIX_EPOCH);
    ///
    /// assert_eq!(prices.table().price_of("gpt-5", None), None);
    /// ```
    pub fn new(table: PriceTable, fetched_at: SystemTime) -> Self {
        Self { table, fetched_at }
    }

    /// Whether the prices were fetched less than a day before `now`, so
    /// they are not fetched again yet. A time after `now`, from a clock
    /// that was set back, counts as within the day.
    ///
    /// ```
    /// use std::time::{Duration, SystemTime};
    ///
    /// use otty_agents::{FetchedPrices, PriceTable};
    ///
    /// let fetched_at = SystemTime::UNIX_EPOCH;
    /// let prices = FetchedPrices::new(PriceTable::default(), fetched_at);
    ///
    /// assert!(prices.is_fresh_at(fetched_at + Duration::from_secs(3600)));
    /// assert!(!prices.is_fresh_at(fetched_at + Duration::from_secs(86_400)));
    /// ```
    pub fn is_fresh_at(&self, now: SystemTime) -> bool {
        now.duration_since(self.fetched_at)
            .map_or(true, |age| age < FETCH_PERIOD)
    }
}

/// The LiteLLM price table with the prices kept from its last good fetch.
///
/// The request is a plain `GET` with OTTY's own `User-Agent` and nothing
/// about the user. The kept prices and the time they were fetched are kept
/// by the [`KeptPrices`] the app gives.
pub struct PriceSource {
    client: Box<dyn HttpsGet>,
    kept: Box<dyn KeptPrices>,
}

impl PriceSource {
    /// The ids of the sources of the list prices, best first: the order
    /// [`PriceSource::read`] tries them in. The dashboard lists them in it.
    pub const SOURCES: [SourceId; 2] =
        [SourceId::LiteLlmPrices, SourceId::KeptPrices];

    /// The source whose last good prices `kept` keeps between runs, such
    /// as OTTY's state store.
    pub fn new(kept: Box<dyn KeptPrices>) -> Self {
        Self::with_client(Box::new(UreqClient::new()), kept)
    }

    /// The source that sends its request with `client`.
    pub(crate) fn with_client(
        client: Box<dyn HttpsGet>,
        kept: Box<dyn KeptPrices>,
    ) -> Self {
        Self { client, kept }
    }

    /// The prices at `now`, from the first source that answers:
    ///
    /// 1. LiteLLM: the kept prices when they were fetched less than a day
    ///    ago, else a new fetch, which is then kept. With `fetch_again`,
    ///    the prices are fetched even within the day.
    /// 2. The kept prices, however old, when the fetch failed.
    ///
    /// A fetch that fails, or gives a table that can not be read, keeps
    /// the last good prices.
    pub fn read(
        &self,
        now: SystemTime,
        fetch_again: bool,
    ) -> Result<Answer<FetchedPrices>, Vec<SourceFailure>> {
        let fetched = std::iter::once_with(|| {
            (SourceId::LiteLlmPrices, self.fetched(now, fetch_again))
        });
        let kept =
            std::iter::once_with(|| (SourceId::KeptPrices, self.kept_prices()));

        walk(fetched.chain(kept))
    }

    /// The prices of a fetch less than a day old at `now`: the kept ones,
    /// or, when they are older, can not be read or are missing, or with
    /// `fetch_again`, a new fetch, which is then kept.
    fn fetched(
        &self,
        now: SystemTime,
        fetch_again: bool,
    ) -> Result<FetchedPrices, SourceError> {
        if !fetch_again && let Some(prices) = self.kept_of_today(now) {
            return Ok(prices);
        }

        let body = ok_body(self.client.get(LITELLM_URL))?;
        let prices = FetchedPrices::new(read_litellm(&body)?, now);

        self.kept.keep(&prices);
        Ok(prices)
    }

    /// The kept prices, when they were fetched less than a day before
    /// `now` and can be read. A time after `now`, from a clock that was set
    /// back, counts as within the day.
    fn kept_of_today(&self, now: SystemTime) -> Option<FetchedPrices> {
        let prices = self.kept_prices().ok()?;

        prices.is_fresh_at(now).then_some(prices)
    }

    /// The kept prices, or why there are none.
    fn kept_prices(&self) -> Result<FetchedPrices, SourceError> {
        match self.kept.kept()? {
            Some(prices) => Ok(prices),
            None => Err(SourceError::NotAvailable(Unavailable::NoKeptPrices)),
        }
    }
}

/// Where the last good list prices are kept between runs: OTTY's state
/// database in the app.
///
/// It is a trait because it crosses the storage boundary: this crate is a
/// library that must not depend on the app's state store, so the agents io
/// crate implements it over the store, and the tests of the prices use a
/// mock.
///
/// # Example
///
/// ```
/// use std::sync::Mutex;
///
/// use otty_agents::{FetchedPrices, KeptPrices, PriceSource, SourceError};
///
/// /// The prices of one run, kept in memory.
/// #[derive(Default)]
/// struct InMemory(Mutex<Option<FetchedPrices>>);
///
/// impl KeptPrices for InMemory {
///     fn kept(&self) -> Result<Option<FetchedPrices>, SourceError> {
///         Ok(self.0.lock().expect("not poisoned").clone())
///     }
///
///     fn keep(&self, prices: &FetchedPrices) {
///         *self.0.lock().expect("not poisoned") = Some(prices.clone());
///     }
/// }
///
/// let source = PriceSource::new(Box::new(InMemory::default()));
/// ```
#[cfg_attr(test, mockall::automock)]
pub trait KeptPrices: Send {
    /// The prices of the last good fetch with the time of the fetch, or
    /// `None` before the first one.
    fn kept(&self) -> Result<Option<FetchedPrices>, SourceError>;

    /// Keep `prices`, a new good fetch, in place of those kept before. A
    /// failure only means the next read fetches again, so it is logged by
    /// the implementation.
    fn keep(&self, prices: &FetchedPrices);
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::error::Unexpected;
    use crate::prices::https::{HttpsAnswer, MockHttpsGet};
    use crate::testing::at;

    /// 2026-11-17T10:00:00Z.
    const NOW: u64 = 1_794_909_600;
    const HOUR: u64 = 3600;

    /// A made-up price table with one model.
    const GOOD: &str = r#"{"gpt-5": {"input_cost_per_token": 1.25e-06, "output_cost_per_token": 1e-05, "litellm_provider": "openai"}}"#;
    /// Another made-up price table, with another price.
    const NEWER: &str = r#"{"gpt-5": {"input_cost_per_token": 2e-06, "output_cost_per_token": 1e-05, "litellm_provider": "openai"}}"#;

    /// A client whose one request is answered with `answer`, and which
    /// checks the request is a plain `GET` of the LiteLLM file.
    fn answering(
        answer: Result<HttpsAnswer, SourceError>,
    ) -> Box<MockHttpsGet> {
        let mut client = MockHttpsGet::new();
        client
            .expect_get()
            .withf(|url| url == LITELLM_URL)
            .times(1)
            .return_once(move |_| answer);
        Box::new(client)
    }

    fn ok(body: &str) -> Result<HttpsAnswer, SourceError> {
        Ok(HttpsAnswer {
            status: 200,
            body: body.as_bytes().to_vec(),
        })
    }

    /// A client that must not be asked.
    fn never_asked() -> Box<MockHttpsGet> {
        let mut client = MockHttpsGet::new();
        client.expect_get().never();
        Box::new(client)
    }

    /// The prices of the table `json`, fetched at `fetched_at`.
    fn prices(json: &str, fetched_at: SystemTime) -> FetchedPrices {
        let table = read_litellm(json.as_bytes()).expect("a price table");

        FetchedPrices::new(table, fetched_at)
    }

    /// Kept prices that answer `kept` and must not be kept again.
    fn kept_only(
        kept: Result<Option<FetchedPrices>, SourceError>,
    ) -> Box<MockKeptPrices> {
        let mut store = MockKeptPrices::new();
        store.expect_kept().returning(move || kept.clone());
        store.expect_keep().never();
        Box::new(store)
    }

    /// Kept prices that answer `kept` and then keep exactly `new` once.
    fn keeping(
        kept: Option<FetchedPrices>,
        new: FetchedPrices,
    ) -> Box<MockKeptPrices> {
        let mut store = MockKeptPrices::new();
        store.expect_kept().returning(move || Ok(kept.clone()));
        store
            .expect_keep()
            .withf(move |prices| *prices == new)
            .times(1)
            .return_const(());
        Box::new(store)
    }

    fn input_price(prices: &FetchedPrices) -> Option<u64> {
        prices
            .table()
            .price_of("gpt-5", None)
            .map(|price| price.standard().input.micro_dollars())
    }

    fn failures(
        read: &Result<Answer<FetchedPrices>, Vec<SourceFailure>>,
    ) -> Vec<(SourceId, SourceError)> {
        let failures = match read {
            Ok(answer) => answer.earlier_failures(),
            Err(failures) => failures.as_slice(),
        };

        failures
            .iter()
            .map(|failure| (failure.source(), failure.error().clone()))
            .collect()
    }

    #[test]
    fn with_no_kept_prices_the_prices_are_fetched_and_kept() {
        let fetched = prices(GOOD, at(NOW));
        let source = PriceSource::with_client(
            answering(ok(GOOD)),
            keeping(None, fetched.clone()),
        );

        let answer = source.read(at(NOW), false).expect("the fetch answers");

        assert_eq!(answer.source(), SourceId::LiteLlmPrices);
        assert_eq!(*answer.value(), fetched);
        assert_eq!(input_price(answer.value()), Some(1_250_000));
    }

    #[test]
    fn prices_fetched_less_than_a_day_ago_are_not_fetched_again() {
        let kept = prices(GOOD, at(NOW - 23 * HOUR));
        let source = PriceSource::with_client(
            never_asked(),
            kept_only(Ok(Some(kept.clone()))),
        );

        let answer =
            source.read(at(NOW), false).expect("the kept prices answer");

        assert_eq!(answer.source(), SourceId::LiteLlmPrices);
        assert_eq!(*answer.value(), kept);
    }

    #[test]
    fn prices_fetched_a_day_ago_are_fetched_again_and_kept() {
        let kept = prices(GOOD, at(NOW - 24 * HOUR));
        let newer = prices(NEWER, at(NOW));
        let source = PriceSource::with_client(
            answering(ok(NEWER)),
            keeping(Some(kept), newer.clone()),
        );

        let answer = source.read(at(NOW), false).expect("the fetch answers");

        assert_eq!(*answer.value(), newer);
        assert_eq!(input_price(answer.value()), Some(2_000_000));
    }

    #[test]
    fn fetching_again_fetches_even_within_the_day() {
        let kept = prices(GOOD, at(NOW - HOUR));
        let newer = prices(NEWER, at(NOW));
        let source = PriceSource::with_client(
            answering(ok(NEWER)),
            keeping(Some(kept), newer),
        );

        let answer = source.read(at(NOW), true).expect("the fetch answers");

        assert_eq!(answer.source(), SourceId::LiteLlmPrices);
        assert_eq!(input_price(answer.value()), Some(2_000_000));
    }

    #[test]
    fn a_failed_fetch_keeps_the_last_good_prices_which_answer() {
        let kept = prices(GOOD, at(NOW - 72 * HOUR));
        let down = Err(SourceError::Network(String::from("no connection")));
        let source = PriceSource::with_client(
            answering(down),
            kept_only(Ok(Some(kept.clone()))),
        );

        let read = source.read(at(NOW), false);

        assert_eq!(
            failures(&read),
            [(
                SourceId::LiteLlmPrices,
                SourceError::Network(String::from("no connection"))
            )]
        );
        let answer = read.expect("the kept prices answer");
        assert_eq!(answer.source(), SourceId::KeptPrices);
        assert_eq!(*answer.value(), kept);
    }

    #[test]
    fn a_broken_fetched_table_fails_and_does_not_replace_the_kept_prices() {
        let kept = prices(GOOD, at(NOW - 72 * HOUR));
        let broken = ok("<html>rate limited</html>");
        let source = PriceSource::with_client(
            answering(broken),
            kept_only(Ok(Some(kept))),
        );

        let read = source.read(at(NOW), false);

        assert!(matches!(
            failures(&read).as_slice(),
            [(SourceId::LiteLlmPrices, SourceError::UnexpectedAnswer(_))]
        ));
        assert_eq!(
            read.map(|answer| answer.source()),
            Ok(SourceId::KeptPrices)
        );
    }

    #[test]
    fn a_server_that_does_not_give_the_table_is_unexpected() {
        let missing = Ok(HttpsAnswer {
            status: 404,
            body: Vec::new(),
        });
        let source =
            PriceSource::with_client(answering(missing), kept_only(Ok(None)));

        let read = source.read(at(NOW), false);

        assert_eq!(
            failures(&read),
            [
                (
                    SourceId::LiteLlmPrices,
                    SourceError::UnexpectedAnswer(Unexpected::ServerStatus(
                        404
                    ))
                ),
                (
                    SourceId::KeptPrices,
                    SourceError::NotAvailable(Unavailable::NoKeptPrices)
                ),
            ]
        );
        assert!(read.is_err());
    }

    #[test]
    fn the_sources_are_tried_in_the_order_of_their_list() {
        let down = Err(SourceError::Network(String::from("no connection")));
        let source =
            PriceSource::with_client(answering(down), kept_only(Ok(None)));

        let read = source.read(at(NOW), false);

        let tried: Vec<SourceId> =
            failures(&read).into_iter().map(|(id, _)| id).collect();
        assert_eq!(tried, PriceSource::SOURCES);
    }

    /// Kept prices that can not be read fail too, with why.
    #[test]
    fn kept_prices_that_can_not_be_read_fail_too() {
        let unreadable = SourceError::Unreadable {
            path: PathBuf::from("state.db"),
            detail: String::from("database is locked"),
        };
        let down = Err(SourceError::Network(String::from("no connection")));
        let source = PriceSource::with_client(
            answering(down),
            kept_only(Err(unreadable.clone())),
        );

        let read = source.read(at(NOW), false);

        assert_eq!(
            failures(&read),
            [
                (
                    SourceId::LiteLlmPrices,
                    SourceError::Network(String::from("no connection"))
                ),
                (SourceId::KeptPrices, unreadable),
            ]
        );
    }

    #[test]
    fn kept_prices_that_can_not_be_read_are_fetched_again() {
        let unreadable = SourceError::Unreadable {
            path: PathBuf::from("state.db"),
            detail: String::from("database is locked"),
        };
        let mut store = MockKeptPrices::new();
        store
            .expect_kept()
            .returning(move || Err(unreadable.clone()));
        store.expect_keep().times(1).return_const(());
        let source =
            PriceSource::with_client(answering(ok(GOOD)), Box::new(store));

        let answer = source.read(at(NOW), false).expect("the fetch answers");

        assert_eq!(answer.source(), SourceId::LiteLlmPrices);
        assert_eq!(input_price(answer.value()), Some(1_250_000));
    }
}
