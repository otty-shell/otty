//! Opening a page in the user's browser, such as the usage page of an
//! account at its provider.

use iced::Task;
use otty_app_agents::AgentsIntent;
use otty_app_domain::web_page::WebPage;

/// Open `page` in the user's browser with the system's opener. The answer
/// comes back as [`AgentsIntent::PageOpened`], with why the opener could
/// not be started.
pub fn open_page(page: WebPage) -> Task<AgentsIntent> {
    Task::perform(
        async move { otty_app_browser::open(&page) },
        AgentsIntent::PageOpened,
    )
}
