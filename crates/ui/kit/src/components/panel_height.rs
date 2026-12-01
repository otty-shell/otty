//! `PanelStack`: the sections of a side panel one under the other, sharing
//! its height.
//!
//! A side panel stacks sections such as Sessions and Launches. A closed
//! section takes only its header. Open sections take the height of their
//! content while everything fits. When it does not fit, the open sections
//! share the free height: each gets an equal share, but a section whose
//! content is smaller than its share keeps only its content height and
//! leaves the rest to the others. Each section scrolls inside its share.

use iced::widget::{Column, container, responsive};
use iced::{Element, Length};

use super::{divider, panel_section};
use crate::palette::UiPalette;
use crate::size;

/// Builder of the sections of a [`PanelStack`], called each time the panel
/// is laid out.
type SectionsView<'a, Message> =
    Box<dyn Fn() -> Vec<StackedSection<'a, Message>> + 'a>;

/// The [`PanelSection`]s of a side panel one under the other, a line
/// between each two, sharing the height of the panel as the module says.
/// The last section takes all the height left under the others, so its
/// empty area still takes presses and drops.
///
/// The height of the panel is known only while it is laid out, so the
/// sections come from a builder called each time.
///
/// [`PanelSection`]: panel_section::PanelSection
///
/// # Example
///
/// ```
/// use iced::Element;
/// use iced::widget::text;
/// use otty_ui_kit::components::panel_height::{PanelStack, StackedSection};
/// use otty_ui_kit::palette::UiPalette;
///
/// let palette = UiPalette::otty_dark();
/// let panel: Element<'_, ()> = PanelStack::new(
///     || {
///         vec![
///             StackedSection::new(text("Sessions"), 120.0, true),
///             StackedSection::new(text("Launches"), 60.0, true),
///         ]
///     },
///     &palette,
/// )
/// .into();
/// ```
pub struct PanelStack<'a, Message> {
    sections: SectionsView<'a, Message>,
    palette: UiPalette,
}

impl<'a, Message> PanelStack<'a, Message> {
    /// Creates a stack of the sections `sections` builds, top to bottom.
    pub fn new(
        sections: impl Fn() -> Vec<StackedSection<'a, Message>> + 'a,
        palette: &UiPalette,
    ) -> Self {
        Self {
            sections: Box::new(sections),
            palette: palette.clone(),
        }
    }
}

impl<'a, Message: 'a> From<PanelStack<'a, Message>> for Element<'a, Message> {
    fn from(value: PanelStack<'a, Message>) -> Self {
        let palette = value.palette;
        let build = value.sections;

        responsive(move |panel| {
            let sections = build();
            let sizes: Vec<SectionHeight> = sections
                .iter()
                .map(|section| {
                    SectionHeight::panel_section(
                        section.content_height,
                        section.is_open,
                    )
                })
                .collect();
            let lines = sections.len().saturating_sub(1) as f32 * size::LINE;
            let heights =
                share_panel_height((panel.height - lines).max(0.0), &sizes);

            let last = sections.len().saturating_sub(1);
            let mut stack =
                Column::new().width(Length::Fill).height(Length::Fill);
            for (index, (section, height)) in
                sections.into_iter().zip(heights).enumerate()
            {
                if index > 0 {
                    stack = stack.push(divider::horizontal(&palette));
                }
                let slot = container(section.view).width(Length::Fill);
                let slot = if index == last {
                    slot.height(Length::Fill)
                } else {
                    slot.height(height).clip(true)
                };
                stack = stack.push(slot);
            }

            stack.into()
        })
        .into()
    }
}

/// One section of a [`PanelStack`]: what it draws, the height of its body
/// and whether it is open.
pub struct StackedSection<'a, Message> {
    view: Element<'a, Message>,
    content_height: f32,
    is_open: bool,
}

impl<'a, Message> StackedSection<'a, Message> {
    /// Creates a section that draws `view`, usually a [`PanelSection`],
    /// whose body is `content_height` high while it `is_open`.
    ///
    /// [`PanelSection`]: panel_section::PanelSection
    pub fn new(
        view: impl Into<Element<'a, Message>>,
        content_height: f32,
        is_open: bool,
    ) -> Self {
        Self {
            view: view.into(),
            content_height,
            is_open,
        }
    }
}

/// Header and content height of one section, as input to
/// [`share_panel_height`].
#[derive(Debug, Clone, Copy, PartialEq)]
struct SectionHeight {
    header: f32,
    content: f32,
    is_open: bool,
}

impl SectionHeight {
    /// Creates the size of a section: the `header` height that always
    /// shows, the `content` height shown only while the section is open,
    /// and whether it is open. Negative heights count as zero.
    fn new(header: f32, content: f32, is_open: bool) -> Self {
        Self {
            header: header.max(0.0),
            content: content.max(0.0),
            is_open,
        }
    }

    /// Creates the size of a [`PanelSection`] whose body is `content` high.
    ///
    /// [`PanelSection`]: panel_section::PanelSection
    fn panel_section(content: f32, is_open: bool) -> Self {
        let header = if is_open {
            panel_section::HEADER_HEIGHT + panel_section::BODY_GAP
        } else {
            panel_section::HEADER_HEIGHT
        };

        Self::new(header, content, is_open)
    }
}

/// Returns the height of each section in `sections`, top to bottom, when
/// they share `available` height. With 400 pixels and two sections with
/// 40 pixel headers, one 600 and one 100 high, there are 320 free pixels:
/// the second keeps its 100 and the first gets the other 220.
fn share_panel_height(available: f32, sections: &[SectionHeight]) -> Vec<f32> {
    let headers: f32 = sections.iter().map(|section| section.header).sum();
    let mut free = (available - headers).max(0.0);
    let mut bodies: Vec<Option<f32>> = sections
        .iter()
        .map(|section| if section.is_open { None } else { Some(0.0) })
        .collect();

    loop {
        let waiting: Vec<usize> = (0..sections.len())
            .filter(|&index| bodies[index].is_none())
            .collect();
        if waiting.is_empty() {
            break;
        }

        let share = free / waiting.len() as f32;
        let small: Vec<usize> = waiting
            .iter()
            .copied()
            .filter(|&index| sections[index].content <= share)
            .collect();

        if small.is_empty() {
            for index in waiting {
                bodies[index] = Some(share);
            }
            break;
        }
        for index in small {
            let content = sections[index].content;
            bodies[index] = Some(content);
            free -= content;
        }
    }

    sections
        .iter()
        .zip(bodies)
        .map(|(section, body)| section.header + body.unwrap_or(0.0))
        .collect()
}

#[cfg(test)]
mod tests {
    use iced::widget::text;
    use iced_test::simulator;

    use super::*;

    /// A panel 400 high with a first section whose body is `first` high
    /// and a second one whose body is 900 high.
    fn stack(first: f32) -> Element<'static, ()> {
        let palette = UiPalette::otty_dark();

        container(PanelStack::new(
            move || {
                vec![
                    StackedSection::new(text("first"), first, true),
                    StackedSection::new(text("second"), 900.0, true),
                ]
            },
            &palette,
        ))
        .height(400)
        .into()
    }

    #[test]
    fn a_small_first_section_keeps_its_height_and_the_last_one_starts_under_it()
    {
        let mut ui = simulator(stack(100.0));

        let second = ui.find("second").expect("second section").bounds();

        let first_height =
            panel_section::HEADER_HEIGHT + panel_section::BODY_GAP + 100.0;
        assert_eq!(second.y, first_height + size::LINE);
    }

    #[test]
    fn two_big_sections_split_the_panel_less_the_line() {
        let mut ui = simulator(stack(900.0));

        let second = ui.find("second").expect("second section").bounds();

        assert_eq!(second.y, (400.0 - size::LINE) / 2.0 + size::LINE);
    }

    #[test]
    fn given_the_example_heights_when_shared_then_the_small_one_keeps_its_content()
     {
        let sessions = SectionHeight::new(40.0, 600.0, true);
        let launches = SectionHeight::new(40.0, 100.0, true);

        let heights = share_panel_height(400.0, &[sessions, launches]);

        assert_eq!(heights, vec![260.0, 140.0]);
    }

    /// Header height used by the table rows.
    const H: f32 = 40.0;

    /// One table row: name, available height, `(content, is_open)` of each
    /// section, expected heights.
    type Case = (&'static str, f32, Vec<(f32, bool)>, Vec<f32>);

    #[test]
    fn given_sections_when_height_shared_then_each_gets_its_expected_height() {
        let cases: Vec<Case> = vec![
            (
                "everything fits: open sections take their content",
                1000.0,
                vec![(100.0, true), (200.0, true)],
                vec![140.0, 240.0],
            ),
            (
                "closed sections take only their header",
                1000.0,
                vec![(100.0, false), (200.0, true)],
                vec![40.0, 240.0],
            ),
            (
                "all closed: headers only",
                1000.0,
                vec![(100.0, false), (200.0, false)],
                vec![40.0, 40.0],
            ),
            (
                "both too big: equal shares",
                480.0,
                vec![(900.0, true), (900.0, true)],
                vec![240.0, 240.0],
            ),
            (
                "small section keeps its content, the big one gets the rest",
                480.0,
                vec![(100.0, true), (900.0, true)],
                vec![140.0, 340.0],
            ),
            (
                "big section first, small one second",
                480.0,
                vec![(900.0, true), (100.0, true)],
                vec![340.0, 140.0],
            ),
            (
                "content exactly the share: keeps it",
                480.0,
                vec![(200.0, true), (900.0, true)],
                vec![240.0, 240.0],
            ),
            (
                "too big next to a closed section: takes all free height",
                480.0,
                vec![(900.0, true), (100.0, false)],
                vec![440.0, 40.0],
            ),
            (
                "three sections: small ones fill first, rest to the big one",
                420.0,
                vec![(50.0, true), (100.0, true), (1000.0, true)],
                vec![90.0, 140.0, 190.0],
            ),
            (
                "three sections: two big ones split what the small one left",
                420.0,
                vec![(50.0, true), (1000.0, true), (1000.0, true)],
                vec![90.0, 165.0, 165.0],
            ),
            (
                "less height than the headers: headers only",
                50.0,
                vec![(100.0, true), (100.0, true)],
                vec![40.0, 40.0],
            ),
            (
                "open section with no content: header only",
                480.0,
                vec![(0.0, true), (900.0, true)],
                vec![40.0, 440.0],
            ),
            ("no sections", 480.0, vec![], vec![]),
        ];

        for (case, available, sections, expected) in cases {
            let sections: Vec<SectionHeight> = sections
                .into_iter()
                .map(|(content, is_open)| {
                    SectionHeight::new(H, content, is_open)
                })
                .collect();

            let heights = share_panel_height(available, &sections);

            assert_eq!(heights, expected, "{case}");
        }
    }

    #[test]
    fn given_negative_heights_when_created_then_they_count_as_zero() {
        let section = SectionHeight::new(-5.0, -10.0, true);

        assert_eq!(section, SectionHeight::new(0.0, 0.0, true));
    }

    #[test]
    fn given_panel_section_when_sized_then_open_header_includes_body_gap() {
        let open = SectionHeight::panel_section(100.0, true);
        let closed = SectionHeight::panel_section(100.0, false);

        assert_eq!(
            open,
            SectionHeight::new(
                panel_section::HEADER_HEIGHT + panel_section::BODY_GAP,
                100.0,
                true
            )
        );
        assert_eq!(
            closed,
            SectionHeight::new(panel_section::HEADER_HEIGHT, 100.0, false)
        );
    }
}
