//! What an update check or a reload did for one plugin, and the newer
//! version it skipped because it needs a newer OTTY.

use otty_plugin_manifest::{ContractVersion, PluginVersion};

use crate::install_error::InstallError;

/// What an update check or a reload did for one plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateReport {
    plugin_id: String,
    outcome: Result<UpdateOutcome, InstallError>,
    too_new: Option<SkippedVersion>,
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

    /// A newer version skipped because it needs a newer OTTY: the page
    /// says "0.6.0 needs a newer OTTY".
    pub fn too_new(&self) -> Option<&SkippedVersion> {
        self.too_new.as_ref()
    }

    /// A check of `plugin_id` that failed with `error`, such as one whose
    /// work stopped before it answered.
    pub fn failed(plugin_id: &str, error: InstallError) -> Self {
        Self::new(plugin_id, Err(error), None)
    }

    /// What a check of `plugin_id` did, `outcome`, with the newest version
    /// it skipped because it needs a newer OTTY, `too_new`.
    pub fn new(
        plugin_id: &str,
        outcome: Result<UpdateOutcome, InstallError>,
        too_new: Option<SkippedVersion>,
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

/// A newer version of the registry that was not installed because its
/// `.wasm` exports a contract, or a version of one, this OTTY does not
/// know. The catalog says which, so nothing is downloaded to find out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedVersion {
    version: String,
    contract: String,
    contract_version: ContractVersion,
}

impl SkippedVersion {
    /// The plugin version, such as `0.6.0`.
    pub fn version(&self) -> &str {
        &self.version
    }

    /// The plugin version `version`, skipped because it exports the
    /// contract `contract`, such as `agents.agent`, at `contract_version`,
    /// which this OTTY does not know.
    pub fn new(
        version: &str,
        contract: &str,
        contract_version: ContractVersion,
    ) -> Self {
        Self {
            version: version.to_string(),
            contract: contract.to_string(),
            contract_version,
        }
    }

    /// Why it was skipped: it needs a newer OTTY.
    ///
    /// ```
    /// use otty_plugin_manifest::ContractVersion;
    /// use otty_plugin_types::{InstallError, SkippedVersion};
    ///
    /// let skipped = SkippedVersion::new(
    ///     "0.6.0",
    ///     "agents.agent",
    ///     ContractVersion::stable(2),
    /// );
    ///
    /// assert!(matches!(
    ///     skipped.needs_newer_otty(),
    ///     InstallError::NeedsNewerOtty { .. }
    /// ));
    /// ```
    pub fn needs_newer_otty(&self) -> InstallError {
        InstallError::NeedsNewerOtty {
            contract: self.contract.clone(),
            version: self.contract_version,
        }
    }
}
