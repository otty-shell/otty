//! What an update check or a reload did for one plugin, and the newer
//! release it skipped because it needs a newer OTTY.

use otty_plugin_manifest::{Contract, ContractVersion, PluginVersion};

use crate::install_error::InstallError;

/// What an update check or a reload did for one plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateReport {
    plugin_id: String,
    outcome: Result<UpdateOutcome, InstallError>,
    too_new: Option<SkippedRelease>,
}

impl UpdateReport {
    /// The plugin id.
    pub fn plugin_id(&self) -> &str {
        &self.plugin_id
    }

    /// What happened, or why nothing could.
    pub fn outcome(&self) -> &Result<UpdateOutcome, InstallError> {
        &self.outcome
    }

    /// A newer release skipped because it needs a newer OTTY: the row
    /// says "0.6.0 needs a newer OTTY".
    pub fn too_new(&self) -> Option<&SkippedRelease> {
        self.too_new.as_ref()
    }

    /// A check of `plugin_id` that failed with `error`, such as one whose
    /// work stopped before it answered.
    pub fn failed(plugin_id: &str, error: InstallError) -> Self {
        Self::new(plugin_id, Err(error), None)
    }

    /// What a check of `plugin_id` did, `outcome`, with the newest release
    /// it skipped because it needs a newer OTTY, `too_new`.
    pub fn new(
        plugin_id: &str,
        outcome: Result<UpdateOutcome, InstallError>,
        too_new: Option<SkippedRelease>,
    ) -> Self {
        Self {
            plugin_id: plugin_id.to_string(),
            outcome,
            too_new,
        }
    }
}

/// What happened to one plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateOutcome {
    /// Nothing newer.
    UpToDate,
    /// Installed on its own: "Updated to 0.5.0".
    Updated {
        /// The version before.
        from: PluginVersion,
        /// The version now.
        to: PluginVersion,
    },
}

/// A newer release that was not installed because its `.wasm` exports a
/// contract version this OTTY does not know.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedRelease {
    tag: String,
    contract: Contract,
    version: ContractVersion,
}

impl SkippedRelease {
    /// The release tag, such as `v0.6.0`.
    pub fn tag(&self) -> &str {
        &self.tag
    }

    /// The release `tag`, skipped because it exports the contract
    /// `contract` at `version`, which this OTTY does not know.
    pub fn new(
        tag: &str,
        contract: Contract,
        version: ContractVersion,
    ) -> Self {
        Self {
            tag: tag.to_string(),
            contract,
            version,
        }
    }

    /// Why it was skipped: it needs a newer OTTY.
    ///
    /// ```
    /// use otty_plugin_manifest::{Contract, ContractVersion};
    /// use otty_plugin_types::{InstallError, SkippedRelease};
    ///
    /// let skipped = SkippedRelease::new(
    ///     "v0.6.0",
    ///     Contract::Agent,
    ///     ContractVersion::new(0, 2),
    /// );
    ///
    /// assert!(matches!(
    ///     skipped.needs_newer_otty(),
    ///     InstallError::NeedsNewerOtty { .. }
    /// ));
    /// ```
    pub fn needs_newer_otty(&self) -> InstallError {
        InstallError::NeedsNewerOtty {
            contract: self.contract,
            version: self.version,
        }
    }
}
