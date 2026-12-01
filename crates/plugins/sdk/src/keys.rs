//! Keys and login tokens: a plugin reads them as text, as it reads any
//! file, keyring entry or variable (ADR 0002). Here are the parts of key
//! work that every plugin shares: the keys the user gave in OTTY, the
//! fingerprint an account of a key is known by, and the claims of a JWT.

use std::fmt;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD_INDIFFERENT;
use sha2::{Digest, Sha256};

/// A key the user gave in OTTY, under the `slot` a need of the part asked
/// for it with [`NeedAction::AskKey`](crate::NeedAction), such as the
/// admin key of an account. Printing it shows the slot, never the key.
#[derive(Clone, PartialEq, Eq)]
pub struct GivenKey {
    slot: String,
    key: String,
}

impl GivenKey {
    /// The part's own name for the key, such as `admin`.
    pub fn slot(&self) -> &str {
        &self.slot
    }

    /// The key itself.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The key `key` given under `slot`, as OTTY gives it to a call, or as
    /// a plugin's test makes one.
    ///
    /// ```
    /// use otty_plugin_sdk::GivenKey;
    ///
    /// let given = GivenKey::new("admin", "ex-made-up-key");
    ///
    /// assert_eq!(given.key(), "ex-made-up-key");
    /// assert!(!format!("{given:?}").contains("ex-made-up-key"));
    /// ```
    pub fn new(slot: &str, key: &str) -> Self {
        Self {
            slot: slot.to_string(),
            key: key.to_string(),
        }
    }
}

impl fmt::Debug for GivenKey {
    /// The slot only: a key is never shown.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("GivenKey")
            .field("slot", &self.slot)
            .field("key", &"hidden")
            .finish()
    }
}

/// The key of `given` under `slot`, when the user gave one, such as the
/// admin key a part asked for under `admin`.
///
/// ```
/// use otty_plugin_sdk::{GivenKey, given_key};
///
/// let given = [GivenKey::new("admin", "ex-made-up-key")];
///
/// assert_eq!(given_key(&given, "admin"), Some("ex-made-up-key"));
/// assert_eq!(given_key(&given, "other"), None);
/// ```
pub fn given_key<'a>(given: &'a [GivenKey], slot: &str) -> Option<&'a str> {
    given
        .iter()
        .find(|given| given.slot() == slot)
        .map(GivenKey::key)
}

/// SHA-256 of `key` without the spaces around it, lowercase hex: the same
/// key found in two places gives the same fingerprint, so an account of a
/// key can be known by it without keeping the key.
///
/// ```
/// use otty_plugin_sdk::keys::fingerprint;
///
/// assert_eq!(
///     fingerprint(" a\n"),
///     "ca978112ca1bbdcafac231b39a23dc4da786eff8147c4e72b9807785afee48bb"
/// );
/// ```
pub fn fingerprint(key: &str) -> String {
    Sha256::digest(key.trim().as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The claims of the JWT `token`, its middle part decoded, as text; `None`
/// when the token is not a JWT. The signature is left out.
///
/// ```
/// use otty_plugin_sdk::keys::jwt_claims;
///
/// let token = "eyJhbGciOiJub25lIn0.eyJleHAiOjF9.made-up-signature";
///
/// assert_eq!(jwt_claims(token).as_deref(), Some(r#"{"exp":1}"#));
/// assert_eq!(jwt_claims("sk-made-up-key"), None);
/// ```
pub fn jwt_claims(token: &str) -> Option<String> {
    let mut parts = token.trim().split('.');
    let (Some(_), Some(payload), Some(_), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return None;
    };

    let bytes = URL_SAFE_NO_PAD_INDIFFERENT.decode(payload).ok()?;
    let claims = String::from_utf8(bytes).ok()?;

    claims.trim_start().starts_with('{').then_some(claims)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up JWT: `{"alg":"none"}`, the claims below, a made-up
    /// signature.
    const JWT: &str = "eyJhbGciOiJub25lIn0.eyJlbWFpbCI6ImRldkBleGFtcGxlLmNvbSIsImV4cCI6MTkwMDAwMDAwMH0.made-up-signature";

    /// The fingerprints OTTY joined accounts by before: SHA-256 of the key
    /// without the spaces around it.
    #[test]
    fn the_fingerprint_is_sha_256_of_the_trimmed_key() {
        assert_eq!(
            fingerprint("ex-made-up-key"),
            "27c8d30ec451e808415d2307396308459e728ccef0adc5a41908fccae8a2e1ae"
        );
        assert_eq!(
            fingerprint("  ex-made-up-key\n"),
            fingerprint("ex-made-up-key")
        );
    }

    #[test]
    fn the_claims_of_a_jwt_are_its_middle_part_only() {
        let claims = jwt_claims(JWT).expect("a JWT");

        assert_eq!(claims, r#"{"email":"dev@example.com","exp":1900000000}"#);
        assert!(!claims.contains("made-up-signature"));
    }

    #[test]
    fn a_key_that_is_not_a_jwt_has_no_claims() {
        assert_eq!(jwt_claims("sk-made-up-key"), None);
        assert_eq!(jwt_claims("a.b.c"), None);
        assert_eq!(jwt_claims("a.eyJ4IjoxfQ.c.d"), None);
        // A middle part that is JSON but not an object.
        assert_eq!(jwt_claims("a.WzFd.c"), None);
    }

    #[test]
    fn a_given_key_is_found_by_its_slot_only() {
        let given = [GivenKey::new("admin", "made-up-given-key")];

        assert_eq!(given_key(&given, "admin"), Some("made-up-given-key"));
        assert_eq!(given_key(&given, "other"), None);
        assert_eq!(given_key(&[], "admin"), None);
    }

    #[test]
    fn a_given_key_is_hidden_in_debug_output() {
        let given = GivenKey::new("admin", "made-up-given-key");

        assert!(!format!("{given:?}").contains("made-up-given-key"));
    }
}
