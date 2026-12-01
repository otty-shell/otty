//! The read of the list prices of the money at API prices (spec Decision 16):
//! the LiteLLM price table, fetched at most once a day, or the prices of
//! its last good fetch, kept in OTTY's state database. The fetch is a
//! request over the network, so it runs on a thread of its own.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use iced::Task;
use otty_agents::{FetchedPrices, KeptPrices, PriceSource, SourceError};
use otty_app_agents::{AgentsIntent, LoadedPrices};
use otty_app_background::on_own_thread;
use otty_app_state::{STATE_FILE, Store};

use crate::background::failed_because_stopped;

/// The prices of the last good fetch, kept in OTTY's state store.
struct StoredPrices {
    store: Arc<Store>,
}

/// The kept prices of the price source, read from and kept in the store.
impl KeptPrices for StoredPrices {
    fn kept(&self) -> Result<Option<FetchedPrices>, SourceError> {
        self.store
            .read_prices()
            .map_err(|error| SourceError::Unreadable {
                path: PathBuf::from(STATE_FILE),
                detail: format!("{error}"),
            })
    }

    fn keep(&self, prices: &FetchedPrices) {
        if let Err(error) = self.store.write_prices(prices) {
            log::warn!("the fetched list prices were not kept: {error}");
        }
    }
}

/// Read the list prices in the background, keeping the prices of each new
/// fetch in `store`. The table is fetched when the kept prices are a day
/// old or missing, or with `fetch_again`; the request sends nothing about
/// the user. The answer comes back as [`AgentsIntent::PricesLoaded`].
///
/// # Example
///
/// ```
/// use std::sync::Arc;
///
/// use otty_app_state::Store;
///
/// let read =
///     otty_app_agents_io::load_prices(&Arc::new(Store::in_memory()), false);
///
/// assert_eq!(read.units(), 1);
/// ```
pub fn load_prices(
    store: &Arc<Store>,
    fetch_again: bool,
) -> Task<AgentsIntent> {
    let kept = StoredPrices {
        store: Arc::clone(store),
    };

    on_own_thread(
        String::from("reading the list prices"),
        move || read_prices(kept, fetch_again),
        stopped_prices,
        AgentsIntent::PricesLoaded,
    )
}

/// Read the list prices now, with the kept prices `kept`.
fn read_prices(kept: StoredPrices, fetch_again: bool) -> LoadedPrices {
    let source = PriceSource::new(Box::new(kept));

    LoadedPrices {
        prices: source.read(SystemTime::now(), fetch_again),
        read_at: SystemTime::now(),
    }
}

fn stopped_prices() -> LoadedPrices {
    LoadedPrices {
        prices: Err(failed_because_stopped(&PriceSource::SOURCES)),
        read_at: SystemTime::now(),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use otty_agents::{SourceFailure, SourceId};
    use otty_app_testing::task::task_outputs;

    use super::*;
    use crate::background::read_stopped;

    const PRICES: &[u8] = br#"{"gpt-5": {"input_cost_per_token": 1.25e-06, "output_cost_per_token": 1e-05, "litellm_provider": "openai"}}"#;

    /// Prices kept from a fetch of today are used, with no request.
    #[test]
    fn the_read_runs_in_the_background_and_uses_the_kept_prices_of_today() {
        let store = Arc::new(Store::in_memory());
        let today = FetchedPrices::new(
            otty_agents::fixtures::litellm_table(PRICES),
            SystemTime::now(),
        );
        store.write_prices(&today).expect("the prices are kept");

        let answers = task_outputs(load_prices(&store, false));

        assert!(
            matches!(
                answers.as_slice(),
                [AgentsIntent::PricesLoaded(LoadedPrices { prices: Ok(answer), .. })]
                    if answer.source() == SourceId::LiteLlmPrices
                        && answer.value().table().price_of("gpt-5", None).is_some()
            ),
            "{answers:?}"
        );
    }

    /// A new fetch is kept in the store for the next read.
    #[test]
    fn a_new_fetch_is_kept_in_the_store() {
        let store = Arc::new(Store::in_memory());
        let kept = StoredPrices {
            store: Arc::clone(&store),
        };
        let fetched = FetchedPrices::new(
            otty_agents::fixtures::litellm_table(PRICES),
            SystemTime::UNIX_EPOCH,
        );

        kept.keep(&fetched);

        assert_eq!(kept.kept(), Ok(Some(fetched.clone())));
        assert_eq!(store.read_prices().ok().flatten(), Some(fetched));
    }

    #[test]
    fn a_prices_read_that_stopped_fails_at_each_source_because_it_stopped() {
        let loaded = stopped_prices();

        assert_eq!(
            loaded.prices.err(),
            Some(vec![
                SourceFailure::new(SourceId::LiteLlmPrices, read_stopped()),
                SourceFailure::new(SourceId::KeptPrices, read_stopped()),
            ])
        );
    }
}
