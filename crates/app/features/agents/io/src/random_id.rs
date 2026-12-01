//! New random ids, plain folder names: of OTTY's own logins and of the
//! profiles the user adds. They read the system's randomness and the
//! clock, which the agents feature does not, so they live here.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::time::SystemTime;

use otty_agents::ProfileId;

/// A new id for a profile the user adds; the binary gives it to the agents
/// feature with every intent (`AgentsCtx::new_profile_id`).
///
/// # Example
///
/// ```
/// let first = otty_app_agents_io::new_profile_id();
/// let second = otty_app_agents_io::new_profile_id();
///
/// assert_ne!(first, second);
/// ```
pub fn new_profile_id() -> ProfileId {
    ProfileId::new(new_id())
}

/// A new id: 16 hex digits from the system's random seed of a hasher and
/// the time, a plain folder name.
pub(crate) fn new_id() -> String {
    let mut hasher = RandomState::new().build_hasher();
    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    hasher.write_u128(nanos);
    hasher.write_u32(std::process::id());

    format!("{:016x}", hasher.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each new id is one of its own, a plain name.
    #[test]
    fn each_new_id_is_new_and_plain() {
        let ids: Vec<String> = (0..20).map(|_| new_id()).collect();

        let mut unique = ids.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), ids.len(), "{ids:?}");
        assert!(ids.iter().all(|id| {
            id.len() == 16 && id.chars().all(|char| char.is_ascii_hexdigit())
        }));
    }
}
