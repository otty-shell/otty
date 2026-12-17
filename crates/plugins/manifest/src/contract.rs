//! The versioned contracts between OTTY and a plugin: one per part kind,
//! each an extension point of a domain, and the optional ones of no
//! domain a plugin may export besides, such as the language receiver, and
//! the one version of each that this OTTY supports. The manifest names no
//! contract: the SDK a plugin is built with decides the versions, and
//! `otty-plugin-host` reads them from the `.wasm`.

use std::fmt;

use semver::Version;

use crate::part::PartKind;

/// One contract a plugin may export, each with its own versioned WIT
/// package: the contract of a kind of part, an extension point of a
/// domain (issue 21), or the language receiver, which belongs to no part
/// and no domain (issue 20).
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
)]
pub enum Contract {
    /// `otty:agents-agent`, served by the `[[agents.agent]]` parts.
    Agent,
    /// `otty:agents-provider`, served by the `[[agents.provider]]` parts.
    Provider,
    /// `otty:language`: the plugin hears when the language of OTTY's
    /// interface changes.
    Language,
}

impl Contract {
    /// Every contract.
    pub const ALL: [Contract; 3] =
        [Contract::Agent, Contract::Provider, Contract::Language];

    /// The name of the contract in plain reasons: the domain and the
    /// point, such as `agents.agent`, or the contract alone for one of no
    /// domain, such as `language`.
    pub fn key(self) -> &'static str {
        match self {
            Contract::Agent => "agents.agent",
            Contract::Provider => "agents.provider",
            Contract::Language => "language",
        }
    }

    /// The name of the interface a component exports for this contract,
    /// without its version, such as `otty:agents-agent/agent`.
    pub fn export_name(self) -> &'static str {
        match self {
            Contract::Agent => "otty:agents-agent/agent",
            Contract::Provider => "otty:agents-provider/provider",
            Contract::Language => "otty:language/language",
        }
    }

    /// The one version of the contract this OTTY supports: v1 of every
    /// contract (ADR 0002, point 4). A plugin built for any other version
    /// is refused, and `otty-plugin-host` has bindings for this one only.
    ///
    /// ```
    /// use otty_plugin_manifest::{Contract, ContractVersion};
    ///
    /// assert_eq!(
    ///     Contract::Agent.supported_version(),
    ///     ContractVersion::stable(1)
    /// );
    /// assert_eq!(Contract::Provider.supported_version().to_string(), "v1");
    /// ```
    pub fn supported_version(self) -> ContractVersion {
        ContractVersion::stable(1)
    }

    /// The kind of part that serves the contract; `None` for a contract
    /// of the whole plugin, such as the language receiver.
    pub fn part_kind(self) -> Option<PartKind> {
        match self {
            Contract::Agent => Some(PartKind::Agent),
            Contract::Provider => Some(PartKind::Provider),
            Contract::Language => None,
        }
    }
}

impl fmt::Display for Contract {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.key())
    }
}

/// The version of one contract, named like a Kubernetes API version: `v1`,
/// `v2`, `v1alpha1`, `v1beta1` (ADR 0002, point 4). Its WIT id is
/// `@<major>.0.0`, with `-alpha.N` or `-beta.N` for an alpha or a beta,
/// such as `otty:agents-provider@1.0.0` for `v1`.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
)]
pub struct ContractVersion {
    major: u64,
    stage: Stage,
}

impl ContractVersion {
    /// The major number, `1` of `v1` and of `v1beta2`.
    ///
    /// ```
    /// use otty_plugin_manifest::ContractVersion;
    ///
    /// assert_eq!(ContractVersion::stable(1).major(), 1);
    /// assert_eq!(ContractVersion::beta(1, 2).major(), 1);
    /// ```
    pub fn major(self) -> u64 {
        self.major
    }

    /// Whether the version is an alpha, a beta or stable.
    ///
    /// ```
    /// use otty_plugin_manifest::{ContractVersion, Stage};
    ///
    /// assert_eq!(ContractVersion::stable(1).stage(), Stage::Stable);
    /// assert_eq!(ContractVersion::beta(1, 2).stage(), Stage::Beta(2));
    /// ```
    pub fn stage(self) -> Stage {
        self.stage
    }

    /// The stable version `v<major>`, such as `v2` for a plugin that needs
    /// a newer OTTY.
    ///
    /// ```
    /// use otty_plugin_manifest::ContractVersion;
    ///
    /// assert_eq!(ContractVersion::stable(2).to_string(), "v2");
    /// ```
    pub fn stable(major: u64) -> Self {
        Self {
            major,
            stage: Stage::Stable,
        }
    }

    /// The alpha `v<major>alpha<number>`.
    ///
    /// ```
    /// use otty_plugin_manifest::ContractVersion;
    ///
    /// let alpha = ContractVersion::alpha(2, 1);
    ///
    /// assert_eq!(alpha.to_string(), "v2alpha1");
    /// assert!(alpha < ContractVersion::stable(2));
    /// ```
    pub fn alpha(major: u64, number: u64) -> Self {
        Self {
            major,
            stage: Stage::Alpha(number),
        }
    }

    /// The beta `v<major>beta<number>`.
    ///
    /// ```
    /// use otty_plugin_manifest::ContractVersion;
    ///
    /// let beta = ContractVersion::beta(1, 1);
    ///
    /// assert_eq!(beta.to_string(), "v1beta1");
    /// assert!(ContractVersion::alpha(1, 1) < beta);
    /// assert!(beta < ContractVersion::stable(1));
    /// ```
    pub fn beta(major: u64, number: u64) -> Self {
        Self {
            major,
            stage: Stage::Beta(number),
        }
    }

    /// The contract version of an export of the WIT id `version`: `v1` of
    /// `1.0.0`, `v1alpha2` of `1.0.0-alpha.2`, `v1beta1` of
    /// `1.0.0-beta.1`. `None` for any other version, such as `0.1.0` or
    /// `1.2.0`, which no contract version has.
    ///
    /// ```
    /// use otty_plugin_manifest::ContractVersion;
    /// use semver::Version;
    ///
    /// let v1 = ContractVersion::of_export(&Version::new(1, 0, 0));
    /// let beta = Version::parse("1.0.0-beta.1").expect("semver");
    ///
    /// assert_eq!(v1, Some(ContractVersion::stable(1)));
    /// assert_eq!(
    ///     ContractVersion::of_export(&beta).map(|version| version.to_string()),
    ///     Some("v1beta1".to_string())
    /// );
    /// assert_eq!(ContractVersion::of_export(&Version::new(0, 1, 0)), None);
    /// ```
    pub fn of_export(version: &Version) -> Option<Self> {
        if version.major == 0
            || version.minor != 0
            || version.patch != 0
            || !version.build.is_empty()
        {
            return None;
        }

        let stage = match version.pre.as_str() {
            "" => Stage::Stable,
            pre => stage_of_prerelease(pre)?,
        };
        Some(Self {
            major: version.major,
            stage,
        })
    }

    /// The version written as its name, such as `v1` or `v1alpha1`.
    ///
    /// ```
    /// use otty_plugin_manifest::ContractVersion;
    ///
    /// assert_eq!(
    ///     ContractVersion::parse("v1"),
    ///     Some(ContractVersion::stable(1))
    /// );
    /// assert_eq!(
    ///     ContractVersion::parse("v2beta3"),
    ///     Some(ContractVersion::beta(2, 3))
    /// );
    /// assert_eq!(ContractVersion::parse("0.1"), None);
    /// assert_eq!(ContractVersion::parse("v01"), None);
    /// ```
    pub fn parse(text: &str) -> Option<Self> {
        let rest = text.strip_prefix('v')?;
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let (major, stage) = rest.split_at(digits);
        let major = number_of(major)?;
        if major == 0 {
            return None;
        }

        let stage = if stage.is_empty() {
            Stage::Stable
        } else if let Some(number) = stage.strip_prefix("alpha") {
            Stage::Alpha(number_of(number)?)
        } else if let Some(number) = stage.strip_prefix("beta") {
            Stage::Beta(number_of(number)?)
        } else {
            return None;
        };
        Some(Self { major, stage })
    }

    /// Whether `text` is a version written in the old form `0.<minor>`,
    /// such as `0.1`, which the contracts were named by before v1. Such a
    /// version came before v1; any other text that is no version name,
    /// such as `2.0` or `v1.2`, is of a form after it.
    ///
    /// ```
    /// use otty_plugin_manifest::ContractVersion;
    ///
    /// assert!(ContractVersion::is_old_form("0.1"));
    /// assert!(!ContractVersion::is_old_form("2.0"));
    /// assert!(!ContractVersion::is_old_form("v1.2"));
    /// ```
    pub fn is_old_form(text: &str) -> bool {
        let Some(minor) = text.strip_prefix("0.") else {
            return false;
        };

        !minor.is_empty() && minor.bytes().all(|byte| byte.is_ascii_digit())
    }

    /// Whether this OTTY supports this version of `contract`: only the
    /// one [`Contract::supported_version`] names.
    ///
    /// ```
    /// use otty_plugin_manifest::{Contract, ContractVersion};
    ///
    /// assert!(ContractVersion::stable(1).is_known(Contract::Agent));
    /// assert!(!ContractVersion::beta(1, 1).is_known(Contract::Agent));
    /// assert!(!ContractVersion::stable(2).is_known(Contract::Agent));
    /// ```
    pub fn is_known(self, contract: Contract) -> bool {
        self == contract.supported_version()
    }
}

impl fmt::Display for ContractVersion {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let major = self.major;

        match self.stage {
            Stage::Alpha(number) => write!(formatter, "v{major}alpha{number}"),
            Stage::Beta(number) => write!(formatter, "v{major}beta{number}"),
            Stage::Stable => write!(formatter, "v{major}"),
        }
    }
}

/// How far a contract version is: an alpha and a beta may still change
/// incompatibly; a stable version changes only in ways the component
/// model takes as compatible. They are ordered alpha, beta, stable.
///
/// ```
/// use otty_plugin_manifest::Stage;
///
/// assert!(Stage::Alpha(2) < Stage::Beta(1));
/// assert!(Stage::Beta(1) < Stage::Beta(2));
/// assert!(Stage::Beta(9) < Stage::Stable);
/// ```
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
)]
pub enum Stage {
    /// `v<major>alpha<number>`, WIT id `<major>.0.0-alpha.<number>`.
    Alpha(u64),
    /// `v<major>beta<number>`, WIT id `<major>.0.0-beta.<number>`.
    Beta(u64),
    /// `v<major>`, WIT id `<major>.0.0`.
    Stable,
}

/// The stage of the pre-release `pre` of a WIT id, such as `alpha.1`.
fn stage_of_prerelease(pre: &str) -> Option<Stage> {
    let (kind, number) = pre.split_once('.')?;
    let number = number_of(number)?;

    match kind {
        "alpha" => Some(Stage::Alpha(number)),
        "beta" => Some(Stage::Beta(number)),
        _ => None,
    }
}

/// `text` as a number of digits only, with no sign, no space and no
/// leading zero: `0` itself is a number, `01` is not.
fn number_of(text: &str) -> Option<u64> {
    let is_digits =
        !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    let has_leading_zero = text.len() > 1 && text.starts_with('0');
    if !is_digits || has_leading_zero {
        return None;
    }

    text.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The review of PR #147: a number with a leading zero is no version
    /// name; a zero alone is one where a zero may be.
    #[test]
    fn a_version_name_with_a_leading_zero_is_refused() {
        for text in ["v01", "v1beta01", "v1alpha00", "v010"] {
            assert_eq!(ContractVersion::parse(text), None, "{text}");
        }

        assert_eq!(
            ContractVersion::parse("v1beta0"),
            Some(ContractVersion::beta(1, 0))
        );
        assert_eq!(
            ContractVersion::parse("v10"),
            Some(ContractVersion::stable(10))
        );
        assert_eq!(ContractVersion::parse("v0"), None);
    }

    /// The old form `0.<minor>` the contracts were named by before v1,
    /// told from a new form OTTY does not read. The review of PR #147:
    /// only a major of `0` is the old form; `2.0` or `10.20` is not
    /// earlier than v1.
    #[test]
    fn the_old_form_of_a_version_is_major_dot_minor() {
        for text in ["0.1", "0.2", "0.10"] {
            assert!(ContractVersion::is_old_form(text), "{text}");
        }
        for text in [
            "1.0", "2.0", "10.20", "00.1", "v1", "v1.2", "1", "1.0.0",
            "0.1-beta", ".1", "0.", "a.b",
        ] {
            assert!(!ContractVersion::is_old_form(text), "{text}");
        }
    }

    /// Issue 21: the contracts of a domain are named by the domain and the
    /// extension point, `agents.agent`; the language receiver belongs to no
    /// domain.
    #[test]
    fn a_contract_is_named_by_its_domain_and_point() {
        assert_eq!(Contract::Agent.key(), "agents.agent");
        assert_eq!(Contract::Provider.key(), "agents.provider");
        assert_eq!(Contract::Language.key(), "language");
        assert_eq!(Contract::Agent.export_name(), "otty:agents-agent/agent");
        assert_eq!(
            Contract::Provider.export_name(),
            "otty:agents-provider/provider"
        );
    }

    /// Issue 20: the language receiver is a contract of no kind of part.
    #[test]
    fn the_language_receiver_is_a_contract_of_no_part() {
        assert_eq!(Contract::Language.part_kind(), None);
        assert_eq!(Contract::Agent.part_kind(), Some(PartKind::Agent));
    }

    /// ADR 0002, point 4: the WIT id `<major>.0.0` is `v<major>`, with
    /// `-alpha.N` and `-beta.N` for an alpha and a beta.
    #[test]
    fn a_wit_id_is_named_like_a_kubernetes_version() {
        let named = |id: &str| {
            let version = Version::parse(id).expect("semver");
            ContractVersion::of_export(&version).map(|v| v.to_string())
        };

        assert_eq!(named("1.0.0").as_deref(), Some("v1"));
        assert_eq!(named("2.0.0").as_deref(), Some("v2"));
        assert_eq!(named("1.0.0-alpha.1").as_deref(), Some("v1alpha1"));
        assert_eq!(named("3.0.0-beta.2").as_deref(), Some("v3beta2"));
    }

    /// A WIT id of any other form is no contract version: the 0.x ids
    /// of the contracts before v1, a minor or a patch, another
    /// pre-release or a build.
    #[test]
    fn other_wit_ids_are_no_contract_version() {
        for id in [
            "0.1.0",
            "0.2.0",
            "1.1.0",
            "1.0.1",
            "1.0.0-rc.1",
            "1.0.0-alpha",
            "1.0.0+abc",
        ] {
            let version = Version::parse(id).expect("semver");

            assert_eq!(ContractVersion::of_export(&version), None, "{id}");
        }
    }

    /// A name reads back as the version it names; anything else is none.
    #[test]
    fn a_version_name_reads_back() {
        for version in [
            ContractVersion::stable(1),
            ContractVersion::stable(12),
            ContractVersion::alpha(1, 1),
            ContractVersion::beta(2, 3),
        ] {
            assert_eq!(
                ContractVersion::parse(&version.to_string()),
                Some(version)
            );
        }
        for text in ["", "v", "1", "0.1", "v0", "v1gamma1", "v1alpha", "v+1"] {
            assert_eq!(ContractVersion::parse(text), None, "{text}");
        }
    }

    /// An alpha comes before a beta, a beta before the stable version, and
    /// every version of a major before the next major.
    #[test]
    fn versions_are_ordered_alpha_beta_stable_then_major() {
        assert!(ContractVersion::alpha(1, 2) < ContractVersion::beta(1, 1));
        assert!(ContractVersion::beta(1, 9) < ContractVersion::stable(1));
        assert!(ContractVersion::stable(1) < ContractVersion::alpha(2, 1));
    }

    /// This OTTY supports v1 of every contract and nothing else: no
    /// earlier version stays working.
    #[test]
    fn only_v1_of_each_contract_is_known() {
        for contract in Contract::ALL {
            assert_eq!(
                contract.supported_version(),
                ContractVersion::stable(1)
            );
            assert!(ContractVersion::stable(1).is_known(contract));
            assert!(!ContractVersion::stable(2).is_known(contract));
            assert!(!ContractVersion::beta(1, 1).is_known(contract));
        }
    }
}
