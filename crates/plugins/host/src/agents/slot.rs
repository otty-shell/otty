//! What the generic types of the host keep for the `agents` domain, each
//! in one slot (issue 04 of spec 2026-11-27-agents-review-followups): a
//! loaded plugin keeps the pace of its slow usage readings and where OTTY
//! found the programs of its parts, and the store of a batch of calls
//! keeps OTTY's price list the running call was given.

use std::sync::Arc;

use crate::agents::pacing::LimitPacing;
use crate::agents::prices::PriceList;
use crate::agents::program_paths::ProgramPaths;

/// What a loaded plugin keeps for the `agents` domain.
#[derive(Default)]
pub(crate) struct PluginAgents {
    pacing: LimitPacing,
    program_paths: Arc<ProgramPaths>,
}

impl PluginAgents {
    /// The last slow limit readings of the plugin's parts.
    pub(crate) fn pacing(&self) -> &LimitPacing {
        &self.pacing
    }

    /// The programs of the plugin's parts that start by a full path.
    pub(crate) fn program_paths(&self) -> &Arc<ProgramPaths> {
        &self.program_paths
    }
}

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
