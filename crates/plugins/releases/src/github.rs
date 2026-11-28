//! GitHub: the releases list of the REST API (spec
//! 2026-11-19-agent-plugins, Decisions 9 and 10). The link of a plugin's
//! repository and the official organization are `RepositoryUrl` and
//! `OFFICIAL_ORGANIZATION` of `otty-plugin-types`.

use otty_plugin_manifest::PluginVersion;
use otty_plugin_types::{InstallError, ReleaseFile, RepositoryUrl};
use serde::Deserialize;

/// One GitHub release whose tag is a semver version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Release {
    tag: String,
    version: PluginVersion,
    prerelease: bool,
    assets: Vec<ReleaseFile>,
}

impl Release {
    /// The tag as GitHub has it, such as `v1.2.0`.
    pub(crate) fn tag(&self) -> &str {
        &self.tag
    }

    /// The tag as a version.
    pub(crate) fn version(&self) -> &PluginVersion {
        &self.version
    }

    /// Whether GitHub marks it a pre-release or its version has a
    /// pre-release part, such as `1.2.0-beta.1`.
    pub(crate) fn is_prerelease(&self) -> bool {
        self.prerelease || !self.version.semver().pre.is_empty()
    }

    /// The release's files.
    pub(crate) fn assets(&self) -> &[ReleaseFile] {
        &self.assets
    }

    /// The file `name` of the release.
    pub(crate) fn asset(&self, name: &str) -> Option<&ReleaseFile> {
        self.assets.iter().find(|asset| asset.name() == name)
    }
}

/// The releases in a body of the REST API's releases list whose tag is
/// semver with an optional leading `v`, newest version first. Drafts and
/// other tags are left out.
pub(crate) fn releases_of(body: &[u8]) -> Result<Vec<Release>, InstallError> {
    let raw: Vec<RawRelease> =
        serde_json::from_slice(body).map_err(|error| {
            InstallError::UnexpectedAnswer(format!(
                "the releases list is not what GitHub sends: {error}"
            ))
        })?;

    let mut releases: Vec<Release> = raw
        .into_iter()
        .filter(|release| !release.draft)
        .filter_map(|release| {
            let version = tag_version(&release.tag_name)?;

            Some(Release {
                tag: release.tag_name,
                version,
                prerelease: release.prerelease,
                assets: release
                    .assets
                    .iter()
                    .map(|asset| ReleaseFile::new(&asset.name, &asset.url))
                    .collect(),
            })
        })
        .collect();
    releases.sort_by(|left, right| right.version.cmp(&left.version));

    Ok(releases)
}

/// The version of a release tag: semver, with one leading `v` allowed.
pub(crate) fn tag_version(tag: &str) -> Option<PluginVersion> {
    PluginVersion::parse(tag.strip_prefix('v').unwrap_or(tag))
}

/// The REST API address of the releases of `repository`, newest first,
/// as many as one page holds.
pub(crate) fn releases_api(repository: &RepositoryUrl) -> String {
    let owner = repository.owner();
    let repo = repository.repo();

    format!("https://api.github.com/repos/{owner}/{repo}/releases?per_page=100")
}

/// One release as the REST API sends it.
#[derive(Deserialize)]
struct RawRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<RawAsset>,
}

/// One file of a release as the REST API sends it.
#[derive(Deserialize)]
struct RawAsset {
    name: String,
    #[serde(rename = "browser_download_url")]
    url: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::releases_json;

    #[test]
    fn tags_that_are_not_semver_are_ignored_and_the_rest_ordered() {
        let body = releases_json(&[
            ("v1.2.0", false, &[]),
            ("nightly", false, &[]),
            ("1.10.0", false, &[]),
            ("v1.3", false, &[]),
            ("v2.0.0-beta.1", false, &[]),
        ]);

        let releases = releases_of(&body).expect("a list");

        let tags: Vec<&str> = releases.iter().map(Release::tag).collect();
        assert_eq!(tags, ["v2.0.0-beta.1", "1.10.0", "v1.2.0"]);
        assert!(releases[0].is_prerelease());
        assert!(!releases[1].is_prerelease());
    }

    #[test]
    fn a_tag_has_at_most_one_leading_v() {
        assert_eq!(
            tag_version("v1.2.0").map(|version| version.to_string()),
            Some("1.2.0".to_string())
        );
        assert_eq!(tag_version("vv1.2.0"), None);
        assert_eq!(tag_version("V1.2.0"), None);
    }

    #[test]
    fn a_body_that_is_not_a_list_is_an_unexpected_answer() {
        let error = releases_of(b"{\"message\": \"no\"}").expect_err("bad");

        assert!(matches!(error, InstallError::UnexpectedAnswer(_)));
    }
}
