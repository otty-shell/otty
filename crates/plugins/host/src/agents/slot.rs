//! What the generic types of the host keep for the `agents` domain, in
//! one slot (issue 04 of spec 2026-11-27-agents-review-followups): the
//! store of a batch of calls keeps OTTY's price list the running call was
//! given.

use std::sync::Arc;

use crate::agents::prices::PriceList;

/// What the store of one batch of calls keeps for the `agents` domain.
#[derive(Default)]
pub(crate) struct CallAgents {
    prices: Option<Arc<dyn PriceList>>,
}

impl CallAgents {
    /// OTTY's price list the running call was given: only a read of
    /// spend or of usage gets one.
    pub(crate) fn prices(&self) -> Option<&dyn PriceList> {
        self.prices.as_deref()
    }

    /// Gives the running call OTTY's price list, or takes it away.
    pub(crate) fn set_prices(&mut self, prices: Option<Arc<dyn PriceList>>) {
        self.prices = prices;
    }
}
