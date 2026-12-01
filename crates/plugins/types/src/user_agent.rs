//! How OTTY names itself to the servers it sends requests to.

/// The user agent of every request OTTY sends: its name and version only,
/// nothing about the user or the plugin.
///
/// ```
/// assert!(otty_plugin_types::USER_AGENT.starts_with("otty/"));
/// ```
pub const USER_AGENT: &str = concat!("otty/", env!("CARGO_PKG_VERSION"));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_user_agent_names_only_otty_and_its_version() {
        assert_eq!(USER_AGENT, format!("otty/{}", env!("CARGO_PKG_VERSION")));
    }
}
