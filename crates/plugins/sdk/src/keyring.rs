//! The system keyring, once the user allowed OTTY to let the plugin read
//! it: a read may make the system ask the user to unlock the keyring.

use crate::HostError;

/// The text of the entry of `service` and `user`, such as a JSON document
/// that holds a token; `None` when there is no such entry.
pub fn read(service: &str, user: &str) -> Result<Option<String>, HostError> {
    #[cfg(target_arch = "wasm32")]
    {
        crate::bindings::host::otty::host::keyring::read(service, user)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        crate::test_host::read_keyring(service, user)
    }
}
