//! The progress of a work that runs, in the row of buttons of a dialog or
//! under the buttons of the page of a plugin: the kit bar during a
//! download whose size is known, else the kit spinner, with the line of
//! the step (issue 27 of spec 2026-11-23-accounts-apart-from-profiles).

use iced::widget::{column, container, row};
use iced::{Alignment, Element};
use otty_ui_kit::components::progress_bar::ProgressBar;
use otty_ui_kit::components::small_text::small_text;
use otty_ui_kit::components::spinner::Spinner;
use otty_ui_kit::palette::UiPalette;
use otty_ui_kit::{size, spacing};

use crate::event::PluginsIntent;
use crate::model::ProgressViewModel;

/// Width of the progress: room for "Downloading example.wasm, 12.3 MB of
/// 18.9 MB" on one line.
const WIDTH: f32 = 300.0;
/// Side of the spinner of a step with no size: about the height of the
/// line.
const SPINNER: f32 = 14.0;

/// The bar over the line of a download whose size is known, else the
/// spinner before the line, as high as a button of a dialog.
pub(super) fn progress<'a>(
    vm: ProgressViewModel,
    palette: &UiPalette,
) -> Element<'a, PluginsIntent> {
    let line = small_text(vm.line, palette.text_muted());

    let shown: Element<'a, PluginsIntent> = match vm.bytes {
        Some((received, total)) => {
            let fraction = received as f32 / total as f32;
            column![ProgressBar::new(fraction, palette).fill_width(), line]
                .spacing(spacing::SPACE_1)
                .into()
        },
        None => row![Spinner::new(palette).size(SPINNER), line]
            .spacing(spacing::SPACE_2)
            .align_y(Alignment::Center)
            .into(),
    };

    container(shown)
        .width(WIDTH)
        .height(size::CONTROL_LG)
        .align_y(Alignment::Center)
        .into()
}
