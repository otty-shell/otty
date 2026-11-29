//! OTTY's price list as an agent part asks it (spec
//! 2026-11-23-accounts-apart-from-profiles, Decision 3): the part names a
//! model and who served it, and gets the model's API price from the list
//! prices OTTY keeps and renews (the LiteLLM price table), so it can price
//! the tokens of an answer whose cost the agent did not write. OTTY never
//! multiplies tokens by prices itself.

use std::sync::Arc;

use crate::prices::price_table::{ModelPrice, PriceTable};
use crate::provider::ProviderRef;
use crate::registry::Registry;

/// The list prices the agent parts price their answers at: the price
/// table, and the registry that names a provider to it. Two of them are
/// equal when both are, so a read of the tokens knows when the prices it
/// counted at changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ApiPrices {
    table: PriceTable,
    registry: Arc<Registry>,
}

impl ApiPrices {
    /// The prices of `table`, each provider named to it as `registry`
    /// names it ([`Registry::price_name_of`]). With an empty table no
    /// answer gets a price.
    ///
    /// ```
    /// use std::sync::Arc;
    ///
    /// use otty_agents::{ApiPrices, PriceTable, Registry};
    ///
    /// let prices = ApiPrices::new(
    ///     PriceTable::new(Vec::new()),
    ///     Arc::new(Registry::default()),
    /// );
    ///
    /// assert_eq!(prices, ApiPrices::default());
    /// ```
    pub fn new(table: PriceTable, registry: Arc<Registry>) -> Self {
        Self { table, registry }
    }

    /// The price of `model` served by `provider`: the row of who served
    /// it, named as the registry names the provider to the price table,
    /// else the maker's row ([`PriceTable::price_of`]).
    pub(crate) fn model_price(
        &self,
        model: &str,
        provider: Option<&ProviderRef>,
    ) -> Option<&ModelPrice> {
        let served_by =
            provider.and_then(|provider| self.registry.price_name_of(provider));

        self.table.price_of(model, served_by)
    }
}
