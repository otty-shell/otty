//! What an update check or a reload did for one plugin, and the newer
//! version it skipped because it needs a newer OTTY. A version is skipped
//! for its contracts either because it needs a newer OTTY or because it
//! was built for an earlier contract version than this OTTY supports.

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
    /// says "0.6.0 needs a newer OTTY". A version built for an earlier
    /// contract version is never named here: no OTTY update runs it.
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

/// A version of the registry that was not installed because its `.wasm`
/// exports a contract, or a version of one, this OTTY can not run. The
/// catalog says which, so nothing is downloaded to find out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedVersion {
    version: String,
    contract: String,
    skip: Skip,
}

impl SkippedVersion {
    /// The plugin version, such as `0.6.0`.
    pub fn version(&self) -> &str {
        &self.version
    }

    /// Why it was skipped.
    ///
    /// ```
    /// use otty_plugin_manifest::ContractVersion;
    /// use otty_plugin_types::{SkipReason, SkippedVersion};
    ///
    /// let skipped = SkippedVersion::new(
    ///     "0.6.0",
    ///     "agents.agent",
    ///     ContractVersion::stable(2),
    ///     SkipReason::NeedsNewerOtty,
    /// );
    ///
    /// assert_eq!(skipped.reason(), SkipReason::NeedsNewerOtty);
    /// ```
    pub fn reason(&self) -> SkipReason {
        match &self.skip {
            Skip::TooNew(_) => SkipReason::NeedsNewerOtty,
            Skip::Earlier { supported, .. } => SkipReason::Unsupported {
                supported: *supported,
            },
        }
    }

    /// The plugin version `version`, skipped for `reason` because it
    /// exports the contract `contract`, such as `agents.agent`, at
    /// `contract_version`.
    pub fn new(
        version: &str,
        contract: &str,
        contract_version: ContractVersion,
        reason: SkipReason,
    ) -> Self {
        Self::unreadable(
            version,
            contract,
            &contract_version.to_string(),
            reason,
        )
    }

    /// The plugin version `version`, skipped for `reason` because the
    /// catalog writes its version of the contract `contract` as `written`,
    /// a text that is no version name this OTTY reads: `0.1` of a catalog
    /// written before v1 is unsupported, a form after v1 needs a newer
    /// OTTY. The reason names the text as written.
    ///
    /// ```
    /// use otty_plugin_manifest::ContractVersion;
    /// use otty_plugin_types::{InstallError, SkipReason, SkippedVersion};
    ///
    /// let skipped = SkippedVersion::unreadable(
    ///     "0.1.0",
    ///     "agents.agent",
    ///     "0.1",
    ///     SkipReason::Unsupported {
    ///         supported: ContractVersion::stable(1),
    ///     },
    /// );
    ///
    /// assert_eq!(
    ///     skipped.error().to_string(),
    ///     "Built for the agents.agent contract 0.1, but this OTTY supports \
    ///      agents.agent v1 only"
    /// );
    /// assert!(matches!(
    ///     skipped.error(),
    ///     InstallError::UnsupportedContractVersion { .. }
    /// ));
    /// ```
    pub fn unreadable(
        version: &str,
        contract: &str,
        written: &str,
        reason: SkipReason,
    ) -> Self {
        let skip = match reason {
            SkipReason::NeedsNewerOtty => Skip::TooNew(written.to_string()),
            SkipReason::Unsupported { supported } => Skip::Earlier {
                written: written.to_string(),
                supported,
            },
        };

        Self {
            version: version.to_string(),
            contract: contract.to_string(),
            skip,
        }
    }

    /// Why it was skipped, as the error of an install: it needs a newer
    /// OTTY, or it was built for an earlier contract version.
    ///
    /// ```
    /// use otty_plugin_manifest::ContractVersion;
    /// use otty_plugin_types::{InstallError, SkipReason, SkippedVersion};
    ///
    /// let newer = SkippedVersion::new(
    ///     "0.6.0",
    ///     "agents.agent",
    ///     ContractVersion::stable(2),
    ///     SkipReason::NeedsNewerOtty,
    /// );
    /// let earlier = SkippedVersion::new(
    ///     "0.7.0",
    ///     "agents.agent",
    ///     ContractVersion::beta(1, 1),
    ///     SkipReason::Unsupported {
    ///         supported: ContractVersion::stable(1),
    ///     },
    /// );
    ///
    /// assert!(matches!(newer.error(), InstallError::NeedsNewerOtty { .. }));
    /// assert!(matches!(
    ///     earlier.error(),
    ///     InstallError::UnsupportedContractVersion { .. }
    /// ));
    /// ```
    pub fn error(&self) -> InstallError {
        match &self.skip {
            Skip::TooNew(written) => InstallError::NeedsNewerOtty {
                contract: self.contract.clone(),
                version: written.clone(),
            },
            Skip::Earlier { written, supported } => {
                InstallError::UnsupportedContractVersion {
                    contract: self.contract.clone(),
                    version: written.clone(),
                    supported: *supported,
                }
            },
        }
    }
}

/// Why a version was skipped for its contracts.
///
/// ```
/// use otty_plugin_manifest::ContractVersion;
/// use otty_plugin_types::{SkipReason, SkippedVersion};
///
/// let earlier = SkippedVersion::new(
///     "0.7.0",
///     "agents.agent",
///     ContractVersion::beta(1, 1),
///     SkipReason::Unsupported {
///         supported: ContractVersion::stable(1),
///     },
/// );
///
/// assert_eq!(
///     earlier.reason(),
///     SkipReason::Unsupported {
///         supported: ContractVersion::stable(1)
///     }
/// );
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    /// It exports a contract this OTTY has no name for, or a later version
    /// of one, such as v2 or an alpha of v2 on an OTTY of v1: a newer OTTY
    /// may run it.
    NeedsNewerOtty,
    /// It exports an earlier version of a contract than the one this OTTY
    /// supports, `supported`, such as a beta of v1 on an OTTY of v1: no
    /// OTTY update runs it.
    Unsupported {
        /// The version of the contract this OTTY supports.
        supported: ContractVersion,
    },
}

/// Why a version was skipped, with the contract version it exports.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Skip {
    /// A later version than this OTTY supports, as written.
    TooNew(String),
    /// An earlier version than `supported`, as the catalog wrote it.
    Earlier {
        written: String,
        supported: ContractVersion,
    },
}
