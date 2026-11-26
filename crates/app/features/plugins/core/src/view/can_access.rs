//! What a part can access (issues 35, 36): the dialog "<Part> can access"
//! that Can access on the card of a part opens, with the muted line that
//! everything else is refused over a card of the groups alone, as its title
//! names the part; and the card of a part in the install and update
//! dialogs: its name, the tag of its kind and its description, a thin rule,
//! "Can access" and its groups. Both show the groups alike: one row per
//! group with a thin rule between rows, its label with one muted line of
//! what it means in a column on the left, its places on the right one per
//! line in the monospace font. The level of the part comes first, a
//! warning for Full access (issue 10 of spec 2026-11-25-agents-review).

use iced::widget::text::Wrapping;
use iced::widget::{Column, Row, column, row, svg, text};
use iced::{Alignment, Element, Length};
use otty_app_i18n::{self as i18n, Key};
use otty_app_theme::icons;
use otty_ui_kit::components::button::{Button, ButtonKind};
use otty_ui_kit::components::card::Card;
use otty_ui_kit::components::dialog::Dialog;
use otty_ui_kit::components::divider;
use otty_ui_kit::components::notice::{Notice, NoticeTone};
use otty_ui_kit::components::small_text::small_text;
use otty_ui_kit::components::tag::tag;
use otty_ui_kit::palette::UiPalette;
use otty_ui_kit::{fonts, size, spacing, typography};

use crate::event::PluginsIntent;
use crate::model::access::AccessViewModel;
use crate::model::permissions::{
    PermissionGroupViewModel, PlaceMark, PlaceViewModel,
};
use crate::model::{CanAccessDialogViewModel, PartPermissionsViewModel};

/// Width of the label column of a part card, room for "Hidden terminal"
/// and the lines of what the groups mean.
const LABEL_WIDTH: f32 = 180.0;
/// Text size of the groups, as the facts of the page (`font-size:
/// 12.5px`).
const TEXT_SIZE: f32 = 12.5;
/// Room above and below the rule between two group rows (`padding: 10px
/// 0`).
const ROW_PADDING: f32 = 10.0;
/// Gap between the places of a group.
const PLACE_GAP: f32 = 3.0;
/// Gap between a label and the line of what it means.
const MEANING_GAP: f32 = 2.0;
/// Height of the line the kind tag is centred in: the tag is 16 px high.
const TAG_LINE: f32 = 20.0;

/// The dialog "<Part> can access": the level of the part, the muted line
/// that OTTY refuses everything else, a card of the groups alone, and
/// Close.
pub(super) fn dialog<'a>(
    dialog: CanAccessDialogViewModel,
    palette: &UiPalette,
) -> Element<'a, PluginsIntent> {
    let mut body = Column::new().spacing(spacing::SPACE_4);
    if let Some(access) = dialog.access {
        body = body.push(access_note(access, palette));
    }
    let body = body
        .push(small_text(
            i18n::t(Key::PluginsCanAccessNote),
            palette.text_muted(),
        ))
        .push(card(permission_groups(dialog.groups, palette), palette));

    let close = Button::new(i18n::t(Key::ButtonClose), palette)
        .kind(ButtonKind::Secondary)
        .on_press(PluginsIntent::Back);

    Dialog::new(dialog.title, palette)
        .width(size::DIALOG_WIDE)
        .on_close(PluginsIntent::Back, i18n::t(Key::ButtonClose))
        .body(body)
        .action(close)
        .into()
}

/// A part in the install or update dialog as a kit card: its name,
/// the tag of its kind, its mark in the update dialog and its
/// description; then, unless the new version no longer has it, a thin
/// rule, its level and "Can access" when the part asks for something, and
/// its groups.
pub(super) fn part_card<'a>(
    part: PartPermissionsViewModel,
    palette: &UiPalette,
) -> Card<'a, PluginsIntent> {
    let mut title = row![
        text(part.name)
            .font(fonts::UI_SEMIBOLD)
            .color(palette.text_strong()),
        kind_tag(part.kind, palette),
    ]
    .spacing(spacing::SPACE_3)
    .align_y(Alignment::Center);
    if let Some(mark) = part.mark {
        title = title.push(small_text(mark, palette.status_warn()));
    }
    let mut head = column![title].spacing(spacing::SPACE_1);
    if let Some(description) = part.description {
        head = head.push(small_text(description, palette.text_muted()));
    }

    let mut content = column![head].spacing(spacing::SPACE_4);
    if !part.is_removed {
        let mut access =
            column![divider::horizontal(palette)].spacing(spacing::SPACE_3);
        if let Some(level) = part.access {
            access = access.push(access_note(level, palette));
        }
        if !part.groups.is_empty() {
            access = access.push(
                text(i18n::t(Key::PluginsCanAccess))
                    .size(TEXT_SIZE)
                    .font(fonts::UI_SEMIBOLD)
                    .color(palette.text_strong()),
            );
        }
        access = access.push(permission_groups(part.groups, palette));
        content = content.push(access);
    }

    card(content, palette)
}

/// The kind of a part, such as "Agent", as a small tag centred on the line
/// of the part's name.
pub(super) fn kind_tag<'a>(
    kind: &str,
    palette: &UiPalette,
) -> Element<'a, PluginsIntent> {
    tag(kind.to_string(), TAG_LINE, palette)
}

/// The level of a part over its permissions: Full access as a warning,
/// marked new when an update brings it; Limited as a muted line.
fn access_note<'a>(
    access: AccessViewModel,
    palette: &UiPalette,
) -> Element<'a, PluginsIntent> {
    if !access.is_full {
        return small_text(access.note, palette.text_muted()).into();
    }

    let notice = Notice::new(
        access.note,
        svg::Handle::from_memory(icons::NOTICE_WARN),
        palette,
    )
    .tone(NoticeTone::Warn);
    if !access.is_new {
        return notice.into();
    }

    column![new_mark(palette), notice]
        .spacing(spacing::SPACE_1)
        .into()
}

/// "new", as an update marks what it asks for.
fn new_mark<'a>(palette: &UiPalette) -> Element<'a, PluginsIntent> {
    text(i18n::t(Key::PluginsMarkNew))
        .size(typography::CAPTION.size())
        .font(fonts::UI_SEMIBOLD)
        .color(palette.status_warn())
        .into()
}

/// `content` on the kit card, with no title.
fn card<'a>(
    content: impl Into<Element<'a, PluginsIntent>>,
    palette: &UiPalette,
) -> Card<'a, PluginsIntent> {
    Card::new(content, palette)
}

/// The groups of a part, each label with what it means under it, or "Asks
/// for no permissions" when there are none.
fn permission_groups<'a>(
    groups: Vec<PermissionGroupViewModel>,
    palette: &UiPalette,
) -> Element<'a, PluginsIntent> {
    if groups.is_empty() {
        return small_text(
            i18n::t(Key::PluginsNoPermissions),
            palette.text_muted(),
        )
        .into();
    }

    // A thin rule between the rows, so a label, what it means and its
    // places read as one block.
    let mut rows = Column::new().spacing(ROW_PADDING);
    for (index, group) in groups.into_iter().enumerate() {
        if index > 0 {
            rows = rows.push(divider::horizontal(palette));
        }
        rows = rows.push(group_row(group, palette));
    }

    rows.into()
}

/// One group: its label and what it means on the left, its places on the
/// right.
fn group_row<'a>(
    group: PermissionGroupViewModel,
    palette: &UiPalette,
) -> Element<'a, PluginsIntent> {
    let mut label = column![
        text(group.label)
            .size(TEXT_SIZE)
            .font(fonts::UI)
            .color(palette.text_body())
    ]
    .spacing(MEANING_GAP)
    .width(LABEL_WIDTH);
    label = label.push(
        text(group.meaning)
            .size(typography::CAPTION.size())
            .font(fonts::UI)
            .color(palette.text_muted()),
    );

    let mut places = Column::new().spacing(PLACE_GAP).width(Length::Fill);
    for place in group.places {
        places = places.push(place_line(place, palette));
    }

    row![label, places].spacing(spacing::SPACE_4).into()
}

/// One place: muted words before it, its name in the monospace font (or
/// its words), muted words after it, and in the update dialog "new" or
/// "no longer"; under it a warning in the warning colour, such as that a
/// key file is also read whole.
fn place_line<'a>(
    place: PlaceViewModel,
    palette: &UiPalette,
) -> Element<'a, PluginsIntent> {
    let color = match place.mark {
        Some(PlaceMark::New) => palette.status_warn(),
        Some(PlaceMark::NoLonger) => palette.text_muted(),
        None => palette.text_body(),
    };
    let muted = |words: String| {
        text(words)
            .size(TEXT_SIZE)
            .font(fonts::UI)
            .color(palette.text_muted())
    };

    let mut line = Row::new()
        .spacing(spacing::SPACE_2)
        .align_y(Alignment::Center);
    line = line.push(
        text(place.text)
            .size(TEXT_SIZE)
            .font(fonts::MONO)
            .color(color)
            .wrapping(Wrapping::WordOrGlyph),
    );
    if let Some(note) = place.note {
        line = line.push(muted(note));
    }
    match place.mark {
        Some(PlaceMark::New) => {
            line = line.push(new_mark(palette));
        },
        Some(PlaceMark::NoLonger) => {
            line = line.push(
                text(i18n::t(Key::PluginsMarkNoLonger))
                    .size(typography::CAPTION.size())
                    .font(fonts::UI)
                    .color(palette.text_muted()),
            );
        },
        _ => {},
    }

    let line = line.wrap().vertical_spacing(2.0);
    let Some(warning) = place.warning else {
        return line.into();
    };

    column![
        line,
        text(warning)
            .size(TEXT_SIZE)
            .font(fonts::UI)
            .color(palette.status_warn()),
    ]
    .spacing(MEANING_GAP)
    .into()
}

#[cfg(test)]
mod tests {
    use iced_test::simulator;

    use super::*;
    use crate::model::permissions::PermissionGroup;

    fn place(text: &str, mark: Option<PlaceMark>) -> PlaceViewModel {
        PlaceViewModel {
            group: PermissionGroup::Files,
            text: String::from(text),
            note: None,
            warning: None,
            profiles_of: None,
            mark,
        }
    }

    fn part(groups: Vec<PermissionGroupViewModel>) -> PartPermissionsViewModel {
        PartPermissionsViewModel {
            name: String::from("Example Cloud"),
            kind: "Provider",
            description: Some(String::from(
                "Reads the limits of Example Cloud accounts.",
            )),
            mark: None,
            is_removed: false,
            access: None,
            groups,
        }
    }

    fn sites() -> PermissionGroupViewModel {
        PermissionGroupViewModel {
            label: i18n::t(Key::PluginsGroupSites).to_string(),
            meaning: String::from("Sends requests only to these"),
            places: vec![PlaceViewModel {
                group: PermissionGroup::Sites,
                ..place("api.example.com", None)
            }],
        }
    }

    /// Issue 36: the dialog of a part says that only this is open to it,
    /// then shows its groups alone, no name, kind or description, as its
    /// title names the part: each group with what it means and its
    /// places. Close closes it.
    #[test]
    fn the_can_access_dialog_shows_the_line_and_the_groups() {
        let palette = UiPalette::otty_dark();
        let vm = CanAccessDialogViewModel {
            title: String::from("Example Cloud can access"),
            access: None,
            groups: vec![sites()],
        };
        let mut ui = simulator(dialog(vm, &palette));

        let note = ui
            .find(i18n::t(Key::PluginsCanAccessNote))
            .expect("the line")
            .bounds();
        let label = ui
            .find(i18n::t(Key::PluginsGroupSites))
            .expect("the label")
            .bounds();
        let meaning = ui
            .find("Sends requests only to these")
            .expect("what it means")
            .bounds();
        let host = ui.find("api.example.com").expect("the host").bounds();

        assert!(ui.find("Example Cloud can access").is_ok());
        assert!(ui.find("Example Cloud").is_err());
        assert!(ui.find("Provider").is_err());
        assert!(ui.find(i18n::t(Key::PluginsCanAccess)).is_err());
        assert!(note.y < label.y);
        assert!(meaning.y > label.y && (meaning.x - label.x).abs() < 1.0);
        assert!(label.x < host.x);
        let _ = ui.click(i18n::t(Key::ButtonClose));
        let sent: Vec<PluginsIntent> = ui.into_messages().collect();
        assert!(matches!(sent.as_slice(), [PluginsIntent::Back]));
    }

    /// Issue 24 of spec 2026-11-23-accounts-apart-from-profiles: a part in
    /// the install and update dialogs is the kit card.
    #[test]
    fn the_card_of_a_part_in_a_dialog_is_a_kit_card() {
        let palette = UiPalette::otty_dark();

        let card: Card<'_, PluginsIntent> = part_card(part(vec![]), &palette);
        let mut ui = simulator(iced::widget::container(card).width(500));

        let name = ui.find("Example Cloud").expect("the name").bounds();
        assert!((name.x - spacing::SPACE_5).abs() < 0.5, "{name:?}");
    }

    /// Issue 35, 36: in the install and update dialogs a part shows its
    /// kind and description, "Can access" titles the groups, each label
    /// beside its places, the update marks after a place.
    #[test]
    fn the_card_of_a_part_marks_what_an_update_changes() {
        let palette = UiPalette::otty_dark();
        let groups = vec![PermissionGroupViewModel {
            label: i18n::t(Key::PluginsGroupFiles).to_string(),
            meaning: i18n::t(Key::PluginsGroupFilesMeaning).to_string(),
            places: vec![
                place("~/.x/**", None),
                place("~/.y/**", Some(PlaceMark::New)),
                place("~/.z/**", Some(PlaceMark::NoLonger)),
            ],
        }];
        let mut ui = simulator(part_card(part(groups), &palette));

        let title = ui
            .find(i18n::t(Key::PluginsCanAccess))
            .expect("the title")
            .bounds();
        let label = ui
            .find(i18n::t(Key::PluginsGroupFiles))
            .expect("the label")
            .bounds();
        let first = ui.find("~/.x/**").expect("a place").bounds();
        let second = ui.find("~/.y/**").expect("a place").bounds();

        assert!(ui.find("Provider").is_ok());
        assert!(
            ui.find("Reads the limits of Example Cloud accounts.")
                .is_ok()
        );
        assert!(ui.find("~/.z/**").is_ok());
        assert!(ui.find(i18n::t(Key::PluginsMarkNew)).is_ok());
        assert!(ui.find(i18n::t(Key::PluginsMarkNoLonger)).is_ok());
        assert!(title.y < label.y);
        assert!(label.x < first.x);
        assert!((label.y - first.y).abs() < 1.0, "{label:?} {first:?}");
        assert!(first.y < second.y);
    }

    /// A part that asks for nothing says so, with no "Can access".
    #[test]
    fn a_part_with_no_permission_says_so() {
        let palette = UiPalette::otty_dark();
        let mut ui = simulator(part_card(part(Vec::new()), &palette));

        assert!(ui.find(i18n::t(Key::PluginsNoPermissions)).is_ok());
        assert!(ui.find(i18n::t(Key::PluginsCanAccess)).is_err());
    }

    /// A part the new version no longer has shows its name and mark only.
    #[test]
    fn a_removed_part_shows_no_groups() {
        let palette = UiPalette::otty_dark();
        let removed = PartPermissionsViewModel {
            mark: Some("no longer in the plugin"),
            is_removed: true,
            ..part(Vec::new())
        };
        let mut ui = simulator(part_card(removed, &palette));

        assert!(ui.find("no longer in the plugin").is_ok());
        assert!(ui.find(i18n::t(Key::PluginsNoPermissions)).is_err());
    }

    fn full(is_new: bool) -> AccessViewModel {
        AccessViewModel {
            label: "Full access",
            note: "Full access: this part runs programs on your computer",
            is_full: true,
            is_new,
        }
    }

    /// Issue 10 of spec 2026-11-25-agents-review: the level of a part is
    /// the first thing of its permissions, before "Can access".
    #[test]
    fn the_card_of_a_part_says_its_level_first() {
        let palette = UiPalette::otty_dark();
        let shown = PartPermissionsViewModel {
            access: Some(full(false)),
            ..part(vec![sites()])
        };
        let mut ui = simulator(part_card(shown, &palette));

        let note = ui
            .find("Full access: this part runs programs on your computer")
            .expect("the note")
            .bounds();
        let title = ui
            .find(i18n::t(Key::PluginsCanAccess))
            .expect("the title")
            .bounds();

        assert!(note.y < title.y);
        assert!(ui.find(i18n::t(Key::PluginsMarkNew)).is_err());
    }

    /// Issue 10: an update that brings Full access marks its note new; a
    /// Limited part says so in a muted line.
    #[test]
    fn full_access_an_update_brings_is_marked_new() {
        let palette = UiPalette::otty_dark();
        let brought = PartPermissionsViewModel {
            access: Some(full(true)),
            ..part(vec![sites()])
        };
        let limited = PartPermissionsViewModel {
            access: Some(AccessViewModel {
                label: "Limited",
                note: "Limited: only what is listed below",
                is_full: false,
                is_new: false,
            }),
            ..part(vec![sites()])
        };

        let mut new_ui = simulator(part_card(brought, &palette));
        let mut limited_ui = simulator(part_card(limited, &palette));

        assert!(new_ui.find(i18n::t(Key::PluginsMarkNew)).is_ok());
        assert!(
            limited_ui
                .find("Limited: only what is listed below")
                .is_ok()
        );
    }

    /// Issue 10: the Can access dialog says the level over the line that
    /// everything else is refused.
    #[test]
    fn the_can_access_dialog_says_the_level_first() {
        let palette = UiPalette::otty_dark();
        let vm = CanAccessDialogViewModel {
            title: String::from("Example Cloud can access"),
            access: Some(full(false)),
            groups: vec![sites()],
        };
        let mut ui = simulator(dialog(vm, &palette));

        let note = ui
            .find("Full access: this part runs programs on your computer")
            .expect("the note")
            .bounds();
        let line = ui
            .find(i18n::t(Key::PluginsCanAccessNote))
            .expect("the line")
            .bounds();

        assert!(note.y < line.y);
    }

    /// Issue 10: a key place a `read` mask also covers shows its warning
    /// under it.
    #[test]
    fn a_warning_shows_under_its_place() {
        let palette = UiPalette::otty_dark();
        let groups = vec![PermissionGroupViewModel {
            label: i18n::t(Key::PluginsGroupLogins).to_string(),
            meaning: i18n::t(Key::PluginsGroupLoginsMeaning).to_string(),
            places: vec![PlaceViewModel {
                warning: Some(String::from("This file is also read whole")),
                ..place("~/.x/x.db", None)
            }],
        }];
        let mut ui = simulator(part_card(part(groups), &palette));

        let place = ui.find("~/.x/x.db").expect("the place").bounds();
        let warning = ui
            .find("This file is also read whole")
            .expect("the warning")
            .bounds();

        assert!(warning.y > place.y);
    }
}
