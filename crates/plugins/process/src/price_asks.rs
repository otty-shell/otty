//! OTTY's price list as the plugin process asks it: OTTY keeps the
//! prices, so a part that prices tokens while it reads asks OTTY over the
//! channel, and the call waits for the answer.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use otty_plugin_host::agents::prices::{ModelPrice, PriceList, ProviderRef};

use crate::message::FromProcess;
use crate::outbox::Outbox;

/// How long a part waits for OTTY to answer a price; a lookup in OTTY's
/// list takes far less, so a longer wait means OTTY is gone.
const PRICE_WAIT: Duration = Duration::from_secs(10);

/// The questions about prices that wait for OTTY's answer, by number.
#[derive(Default)]
pub(crate) struct PriceAsks {
    next: AtomicU64,
    waiting: Mutex<HashMap<u64, Sender<Option<ModelPrice>>>>,
}

impl PriceAsks {
    /// A new question: its number and where its answer arrives.
    fn open(&self) -> (u64, Receiver<Option<ModelPrice>>) {
        let ask = self.next.fetch_add(1, Ordering::Relaxed);
        let (sender, answer) = mpsc::channel();

        self.waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(ask, sender);
        (ask, answer)
    }

    /// OTTY answered the question `ask` with `price`.
    pub(crate) fn answer(&self, ask: u64, price: Option<ModelPrice>) {
        let waiting = self
            .waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&ask);

        if let Some(sender) = waiting {
            let _ = sender.send(price);
        }
    }

    /// Forgets the question `ask`, answered or not.
    fn close(&self, ask: u64) {
        self.waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&ask);
    }
}

/// OTTY's price list for the call `id`: each price is asked of OTTY.
pub(crate) struct OttyPrices {
    id: u64,
    outbox: Outbox,
    asks: Arc<PriceAsks>,
}

impl OttyPrices {
    /// The price list of the call `id`, asked through `outbox`.
    pub(crate) fn new(id: u64, outbox: Outbox, asks: Arc<PriceAsks>) -> Self {
        Self { id, outbox, asks }
    }
}

impl PriceList for OttyPrices {
    /// The price OTTY answers; none when it does not answer in time.
    fn price_of(
        &self,
        model: &str,
        provider: Option<ProviderRef>,
    ) -> Option<ModelPrice> {
        let (ask, answer) = self.asks.open();

        self.outbox.send(&FromProcess::PriceAsked {
            id: self.id,
            ask,
            model: model.to_string(),
            provider,
        });
        let price = answer.recv_timeout(PRICE_WAIT).ok().flatten();

        self.asks.close(ask);
        price
    }
}
