//! The rule for a page a plugin names (issue 06 of spec
//! 2026-11-25-agents-review): its repository, a usage page, the page of an
//! install, the page of a need and the page where the user makes a key.
//! OTTY opens such a page in the browser on one click, so it must be an
//! `https` page with a host, read by the WHATWG URL rules the browser uses.

use url::Url;

/// Whether `page` may be a page a plugin names: an `https` address with a
/// host. `http`, `file:`, `smb:`, another program's address and an
/// argument such as `-aCalculator` are refused.
///
/// # Examples
///
/// ```
/// use otty_plugin_manifest::is_plugin_page;
///
/// assert!(is_plugin_page("https://example.com/usage"));
/// assert!(!is_plugin_page("http://example.com/usage"));
/// ```
pub fn is_plugin_page(page: &str) -> bool {
    Url::parse(page).is_ok_and(|url| {
        url.scheme() == "https"
            && url.host_str().is_some_and(|host| !host.is_empty())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_https_page_with_a_host_is_a_plugin_page() {
        assert!(is_plugin_page("https://console.example.com/settings/usage"));
        assert!(is_plugin_page(
            "https://github.com/otty-shell/openai-plugin"
        ));
    }

    #[test]
    fn an_http_page_is_no_plugin_page() {
        assert!(!is_plugin_page("http://example.com/usage"));
        assert!(!is_plugin_page("http://localhost:8080"));
    }

    #[test]
    fn a_file_a_share_or_another_program_is_no_plugin_page() {
        assert!(!is_plugin_page("file:///home/user/payload.desktop"));
        assert!(!is_plugin_page("smb://server/share"));
        assert!(!is_plugin_page("vscode://file/home/user/x"));
        assert!(!is_plugin_page("javascript:alert(1)"));
    }

    /// `open -aCalculator` on macOS starts a program.
    #[test]
    fn an_argument_of_the_opener_is_no_plugin_page() {
        assert!(!is_plugin_page("-aCalculator"));
        assert!(!is_plugin_page("--args https://example.com"));
    }

    #[test]
    fn an_address_with_an_empty_host_is_no_plugin_page() {
        assert!(!is_plugin_page("https://"));
        assert!(!is_plugin_page("https://:443/keys"));
        assert!(!is_plugin_page(""));
    }

    /// The browser opens these as `evil.io` pages: they are https pages
    /// with a host, and OTTY shows `evil.io` for them.
    #[test]
    fn a_user_name_or_a_backslash_keeps_an_https_page() {
        assert!(is_plugin_page("https://console.example.com@evil.io/"));
        assert!(is_plugin_page("https://evil.io\\@console.example.com/"));
    }
}
