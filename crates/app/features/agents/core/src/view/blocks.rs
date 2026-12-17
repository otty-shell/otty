//! The pieces the blocks of the pages and of the statistics dialog share:
//! the data cards of the pages, the lists of facts, the tables as tall as
//! their rows and their columns, the figures of the Limits, Credits and
//! Money cards, the rows of a tooltip that lists kinds, small lines, the
//! spinner of a read, and a card with numbers in each of its states.

use iced::widget::text::Wrapping;
use iced::widget::{Column, Id, column, container, row};
use iced::{Alignment, Element, Length};
use otty_app_i18n::{self as i18n, Key};
use otty_ui_kit::components::body_text::body_text;
use otty_ui_kit::components::card::{self, Card, CardTone};
use otty_ui_kit::components::data_table::{self, TableColumn};
use otty_ui_kit::components::key_value_list::{KeyValueList, ValuePart};
use otty_ui_kit::components::progress_bar::ProgressBar;
use otty_ui_kit::components::small_text::small_text;
use otty_ui_kit::components::spinner::Spinner;
use otty_ui_kit::palette::UiPalette;
use otty_ui_kit::{fonts, spacing};

use crate::event::AgentsIntent;
use crate::model::{
    BreakdownLine, FactViewModel, NumbersCard, RowFreshness, UsageRowViewModel,
};

/// The widget id of the spinner of a card whose numbers are read.
pub(crate) const NUMBERS_SPINNER_ID: &str = "agents_numbers_spinner";
/// Gap between the cards of a page (`gap: 16px`).
pub(crate) const BLOCK_GAP: f32 = spacing::SPACE_5;
/// Gap between the parts of a block, such as its bars and its table
/// (`gap: 10px`).
pub(crate) const TITLE_GAP: f32 = 10.0;

/// Each fact as its label and its value; a value that names a plugin
/// opens its page in Plugins mode.
pub(crate) fn facts<'a>(
    facts: Vec<FactViewModel>,
    palette: &UiPalette,
) -> Element<'a, AgentsIntent> {
    with_facts(KeyValueList::new(palette), facts).into()
}

/// `list` with each fact added after its entries, as [`facts`] shows them.
pub(crate) fn with_facts<'a>(
    mut list: KeyValueList<'a, AgentsIntent>,
    facts: Vec<FactViewModel>,
) -> KeyValueList<'a, AgentsIntent> {
    for fact in facts {
        list = match fact.plugin {
            Some(plugin) => list.entry_parts(
                fact.label,
                [ValuePart::link(
                    fact.value,
                    AgentsIntent::OpenPlugin(plugin),
                )],
            ),
            None => list.entry(fact.label, fact.value),
        };
    }

    list
}

/// `content`, such as a table, as wide as the block and as tall as a
/// table with its header and `rows` rows, so the table never scrolls.
pub(crate) fn rows_tall<'a>(
    content: impl Into<Element<'a, AgentsIntent>>,
    rows: usize,
) -> Element<'a, AgentsIntent> {
    container(content)
        .width(Length::Fill)
        .height(data_table::height_for_rows(rows))
        .into()
}

/// A column of a table of a page or a dialog named `key`, `share` parts
/// of the width and at least `min_width` wide, that does not sort.
pub(crate) fn plain_column(
    key: Key,
    share: u16,
    min_width: u16,
) -> TableColumn {
    TableColumn::new(i18n::t(key), share)
        .min_width(min_width)
        .sortable(false)
}

/// The rows of a tooltip that lists `lines`: each kind at the left and its
/// number at the right.
pub(crate) fn kind_rows(lines: &[BreakdownLine]) -> Vec<(String, String)> {
    lines
        .iter()
        .map(|line| (line.name.to_string(), line.value.clone()))
        .collect()
}

/// The kit spinner, with the widget id `id`, and the muted `note` under
/// it, such as "Looking for agents…", while something is read.
pub(crate) fn spinner_note<'a>(
    id: &'static str,
    note: &'a str,
    palette: &UiPalette,
) -> Element<'a, AgentsIntent> {
    let spinner = container(Spinner::new(palette)).id(Id::new(id));

    column![spinner, body_text(note, palette.text_muted())]
        .spacing(spacing::SPACE_3)
        .align_x(Alignment::Center)
        .into()
}

/// A card with numbers in its state (owner, 2026-12-02): `numbers` draws
/// them once they are there; while they are read, the card keeps its
/// title with a spinner and "Reading the numbers…"; when a read found
/// none, it says "Numbers not found". The account page and the profile
/// page draw their numbers cards this way.
pub(crate) fn numbers_card<'a, T>(
    card: NumbersCard<T>,
    numbers: impl FnOnce(T) -> Element<'a, AgentsIntent>,
    palette: &UiPalette,
) -> Element<'a, AgentsIntent> {
    match card {
        NumbersCard::Numbers(shown) => numbers(shown),
        NumbersCard::Loading { title } => {
            let reading = spinner_note(
                NUMBERS_SPINNER_ID,
                i18n::t(Key::AgentsReadingNumbers),
                palette,
            );
            let body = container(reading).center_x(Length::Fill);

            self::card(title, None, body, palette)
        },
        NumbersCard::NotFound { title } => {
            let line = body_text(
                i18n::t(Key::AgentsNumbersNotFound),
                palette.text_muted(),
            );

            self::card(title, None, line, palette)
        },
    }
}

/// The lines under a block: what is old, what failed and what to do.
pub(crate) fn notes<'a>(
    muted: impl IntoIterator<Item = String>,
    failure: Option<String>,
    palette: &UiPalette,
) -> Column<'a, AgentsIntent> {
    let mut lines = Column::new().spacing(spacing::SPACE_1);
    for line in muted {
        lines = lines.push(small_text(line, palette.text_muted()));
    }
    if let Some(failure) = failure {
        lines = lines.push(small_text(failure, palette.status_error()));
    }

    lines
}

/// A data card of figures (issue 24 of spec
/// 2026-11-23-accounts-apart-from-profiles): the kit card titled `title`
/// with the muted `updated` under the title, such as when its numbers were
/// read, its `figures` split by thin rules, then the `muted` line, such as
/// what is old, and the `failure`.
pub(crate) fn figures_card<'a>(
    title: &'a str,
    updated: Option<String>,
    figures: Vec<Element<'a, AgentsIntent>>,
    muted: Option<String>,
    failure: Option<String>,
    palette: &UiPalette,
) -> Element<'a, AgentsIntent> {
    let mut body = Column::new()
        .spacing(spacing::SPACE_4)
        .push(figure_rows(figures, palette));
    if muted.is_some() || failure.is_some() {
        body = body.push(notes(muted, failure, palette));
    }

    card(title, updated, body, palette)
}

/// One figure of a usage window or of money, the same for every billing:
/// its name, when it resets and, for a stale value, when it was last
/// observed, how much is used, and the bar when it has a limit. A stale
/// value, or one that could not be retrieved, is greyed on its own row
/// (review of PR #140, point 3).
pub(crate) fn usage_figure<'a>(
    row: UsageRowViewModel,
    palette: &UiPalette,
) -> Element<'a, AgentsIntent> {
    let is_greyed = row.freshness.is_greyed();
    let explain = freshness_lines(&row.freshness, row.resets);
    let value = figure_value(row.used, is_greyed, palette);

    figure(row.name, explain, value, row.percent, is_greyed, palette)
}

/// The muted lines under the name of a figure: `resets`, then when a
/// stale value was last observed.
pub(crate) fn freshness_lines(
    freshness: &RowFreshness,
    resets: Option<String>,
) -> Vec<String> {
    resets
        .into_iter()
        .chain(freshness.stale_line().map(String::from))
        .collect()
}

/// One figure of a data card (issue 24): its name with its own muted
/// lines under it at the left, `value` at the right, and a bar `percent`
/// full under them when it has a limit; the name muted while the answer
/// is old.
pub(crate) fn figure<'a>(
    name: String,
    explain: Vec<String>,
    value: impl Into<Element<'a, AgentsIntent>>,
    percent: Option<u8>,
    is_stale: bool,
    palette: &UiPalette,
) -> Element<'a, AgentsIntent> {
    let color = if is_stale {
        palette.text_muted()
    } else {
        palette.text_strong()
    };

    let mut label = column![body_text(name, color).font(fonts::UI_MEDIUM)];
    for line in explain {
        label = label.push(small_text(line, palette.text_muted()));
    }
    let line = row![container(label).width(Length::Fill), value.into()]
        .spacing(spacing::SPACE_5)
        .align_y(Alignment::Start);

    let mut figure = column![line].spacing(spacing::SPACE_3);
    if let Some(percent) = percent {
        figure = figure.push(bar(percent, is_stale, palette));
    }

    figure.into()
}

/// The value of a figure, such as "42 % used", on one line; muted while
/// the answer is old or the value is not known.
pub(crate) fn figure_value<'a>(
    value: String,
    is_muted: bool,
    palette: &UiPalette,
) -> Element<'a, AgentsIntent> {
    let color = if is_muted {
        palette.text_muted()
    } else {
        palette.text_strong()
    };

    body_text(value, color)
        .font(fonts::UI_MEDIUM)
        .wrapping(Wrapping::None)
        .into()
}

/// A bar `percent` full, as wide as the block; muted while the answer is
/// old.
pub(crate) fn bar<'a>(
    percent: u8,
    is_stale: bool,
    palette: &UiPalette,
) -> Element<'a, AgentsIntent> {
    ProgressBar::new(f32::from(percent) / 100.0, palette)
        .fill_width()
        .muted(is_stale)
        .into()
}

/// A data card (issue 24 of spec 2026-11-23-accounts-apart-from-profiles):
/// the kit card titled `title`, with the muted `line` under the title,
/// such as when its numbers were read, and `body`.
fn card<'a>(
    title: &'a str,
    line: Option<String>,
    body: impl Into<Element<'a, AgentsIntent>>,
    palette: &UiPalette,
) -> Element<'a, AgentsIntent> {
    let mut card = Card::new(body, palette).title(title);
    if let Some(line) = line {
        card = card.line(small_text(line, palette.text_muted()));
    }

    card.into()
}

/// The figures of a data card, one under the other, split by thin rules.
fn figure_rows<'a>(
    figures: Vec<Element<'a, AgentsIntent>>,
    palette: &UiPalette,
) -> Column<'a, AgentsIntent> {
    let mut rows = Column::new().spacing(spacing::SPACE_4);
    for (index, figure) in figures.into_iter().enumerate() {
        if index > 0 {
            rows = rows.push(card::rule(CardTone::Default, palette));
        }
        rows = rows.push(figure);
    }

    rows
}
