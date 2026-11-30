//! A page OTTY may open in the user's browser (issue 06 of spec
//! 2026-11-25-agents-review). The address is read by the WHATWG URL rules a
//! browser uses, so the host OTTY shows is the host the browser opens, and
//! the opener gets the address as the browser reads it. Only `http` and
//! `https` pages with a host are pages: `file:`, `smb:`, `vscode:` or an
//! argument such as `-aCalculator` are not.

use std::fmt;

use otty_plugin_manifest::is_plugin_page;
use url::Url;

/// A page OTTY may open in the browser: an `http` or `https` address with a
/// host. It is made only by [`WebPage::parse`] or
/// [`WebPage::parse_plugin_page`], so the opener never gets anything else.
///
/// # Examples
///
/// ```
/// use otty_app_domain::web_page::WebPage;
///
/// let page = WebPage::parse("http://localhost:8080").expect("a page");
///
/// assert_eq!(page.host(), "localhost");
/// assert_eq!(page.address(), "http://localhost:8080/");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct WebPage {
    address: String,
    host: String,
}

impl WebPage {
    /// The host the browser opens, such as `console.example.com`; an IPv6
    /// address is in brackets.
    pub fn host(&self) -> &str {
        &self.host
    }

    /// The whole address as the browser reads it, given to the opener.
    pub fn address(&self) -> &str {
        &self.address
    }

    /// The page at `text`: an `http` or `https` address with a host, such
    /// as the page of a port a container publishes.
    pub fn parse(text: &str) -> Result<Self, WebPageError> {
        let url = Url::parse(text).map_err(WebPageError::NotAnAddress)?;

        Self::of_url(&url)
    }

    /// The page at `text` that a plugin named, such as its repository or a
    /// usage page: as [`Self::parse`] reads it, and by the rule of a
    /// plugin's page, [`is_plugin_page`]: `https` only.
    ///
    /// # Examples
    ///
    /// ```
    /// use otty_app_domain::web_page::{WebPage, WebPageError};
    ///
    /// let plain = WebPage::parse_plugin_page("http://example.com");
    ///
    /// assert_eq!(plain, Err(WebPageError::NotHttps));
    /// ```
    pub fn parse_plugin_page(text: &str) -> Result<Self, WebPageError> {
        let page = Self::parse(text)?;

        if !is_plugin_page(text) {
            return Err(WebPageError::NotHttps);
        }

        Ok(page)
    }

    /// The page at `url`, when it is an `http` or `https` address with a
    /// host.
    fn of_url(url: &Url) -> Result<Self, WebPageError> {
        if !matches!(url.scheme(), "http" | "https") {
            return Err(WebPageError::NotAWebPage(url.scheme().to_string()));
        }
        let Some(host) = url.host_str().filter(|host| !host.is_empty()) else {
            return Err(WebPageError::NoHost);
        };

        Ok(Self {
            address: url.to_string(),
            host: host.to_string(),
        })
    }
}

impl fmt::Display for WebPage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.address)
    }
}

/// Why a text is not a page OTTY opens.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WebPageError {
    /// The text is no address, such as `-aCalculator` or `https://`.
    #[error("it is not a web address: {0}")]
    NotAnAddress(url::ParseError),
    /// The address opens something else than a web page, such as `file:`.
    #[error("`{0}:` addresses are not web pages")]
    NotAWebPage(String),
    /// The address names no host.
    #[error("the address names no host")]
    NoHost,
    /// A plugin's page that is not an `https` page.
    #[error("a page of a plugin must be an https:// page")]
    NotHttps,
}

/// Why the browser could not be asked to open a page. The opener of
/// `otty-app-browser` returns it, and the intent that answers an open
/// carries it to the feature, which tells the user.
///
/// # Examples
///
/// ```
/// use otty_app_domain::web_page::PageOpenError;
///
/// let error = PageOpenError::NotStarted {
///     program: String::from("xdg-open"),
///     reason: String::from("not found"),
/// };
///
/// assert_eq!(error.to_string(), "cannot run xdg-open: not found");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PageOpenError {
    /// The system's opener could not be started.
    #[error("cannot run {program}: {reason}")]
    NotStarted {
        /// The opener, `xdg-open` or `open`.
        program: String,
        /// Why it could not be started, as the system said.
        reason: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_http_or_https_page_with_a_host_is_a_page() {
        let plain = WebPage::parse("http://localhost:8080").expect("a page");
        let secure =
            WebPage::parse("https://console.example.com/settings/usage")
                .expect("a page");

        assert_eq!(plain.host(), "localhost");
        assert_eq!(plain.address(), "http://localhost:8080/");
        assert_eq!(secure.host(), "console.example.com");
        assert_eq!(
            secure.address(),
            "https://console.example.com/settings/usage"
        );
    }

    #[test]
    fn a_file_or_a_share_is_no_page() {
        assert_eq!(
            WebPage::parse("file:///home/user/payload.desktop"),
            Err(WebPageError::NotAWebPage(String::from("file")))
        );
        assert_eq!(
            WebPage::parse("smb://server/share"),
            Err(WebPageError::NotAWebPage(String::from("smb")))
        );
    }

    #[test]
    fn an_address_of_another_program_is_no_page() {
        assert_eq!(
            WebPage::parse("vscode://file/home/user/x"),
            Err(WebPageError::NotAWebPage(String::from("vscode")))
        );
        assert_eq!(
            WebPage::parse("javascript:alert(1)"),
            Err(WebPageError::NotAWebPage(String::from("javascript")))
        );
    }

    /// `open -aCalculator` on macOS starts a program: an argument of the
    /// opener is no address.
    #[test]
    fn an_argument_of_the_opener_is_no_page() {
        assert!(matches!(
            WebPage::parse("-aCalculator"),
            Err(WebPageError::NotAnAddress(_))
        ));
        assert!(matches!(
            WebPage::parse("--help https://example.com"),
            Err(WebPageError::NotAnAddress(_))
        ));
    }

    #[test]
    fn an_address_with_an_empty_host_is_no_page() {
        assert!(matches!(
            WebPage::parse("https://"),
            Err(WebPageError::NotAnAddress(_))
        ));
        assert!(matches!(
            WebPage::parse("http://:8080"),
            Err(WebPageError::NotAnAddress(_))
        ));
    }

    /// The browser opens `evil.io` for this address, so OTTY shows it too.
    #[test]
    fn the_host_after_a_user_name_is_the_host() {
        let page = WebPage::parse("https://console.example.com@evil.io/")
            .expect("a page");

        assert_eq!(page.host(), "evil.io");
    }

    /// The browser reads `\` as `/` in a web address, so the host ends
    /// before it.
    #[test]
    fn a_backslash_ends_the_host() {
        let page = WebPage::parse("https://evil.io\\@console.example.com/keys")
            .expect("a page");

        assert_eq!(page.host(), "evil.io");
        assert_eq!(page.address(), "https://evil.io/@console.example.com/keys");
    }

    #[test]
    fn the_page_of_a_port_on_an_ipv6_address_is_a_page() {
        let page = WebPage::parse("http://[fd00::5]:8443").expect("a page");

        assert_eq!(page.host(), "[fd00::5]");
        assert_eq!(page.address(), "http://[fd00::5]:8443/");
    }

    #[test]
    fn a_plugin_page_is_https_only() {
        let secure = WebPage::parse_plugin_page("https://example.com/usage");

        assert_eq!(
            WebPage::parse_plugin_page("http://example.com/usage"),
            Err(WebPageError::NotHttps)
        );
        assert_eq!(
            WebPage::parse_plugin_page("file:///etc/passwd"),
            Err(WebPageError::NotAWebPage(String::from("file")))
        );
        assert_eq!(
            secure.map(|page| page.host().to_string()),
            Ok(String::from("example.com"))
        );
    }

    #[test]
    fn a_page_is_written_as_its_address() {
        let page = WebPage::parse("https://example.com").expect("a page");

        assert_eq!(page.to_string(), "https://example.com/");
    }
}
