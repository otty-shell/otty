//! Opening a page in the user's browser, such as the repository of a
//! plugin.

use iced::Task;
use otty_app_domain::web_page::WebPage;
use otty_app_plugins::PluginsIntent;

/// Open `page` in the user's browser with the system's opener. The answer
/// comes back as [`PluginsIntent::PageOpened`], with why the opener could
/// not be started.
pub fn open_page(page: WebPage) -> Task<PluginsIntent> {
    Task::perform(
        async move { otty_app_browser::open(&page) },
        PluginsIntent::PageOpened,
    )
}
