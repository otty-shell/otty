//! The columns of the sessions table, in the order it shows them, each
//! with its title, the key of its tag search, its share of the width and
//! its least width. The table, its cells, its sort and its search all take
//! the order from here, so a moved column moves everywhere at once.

use otty_app_i18n::Key;

/// The key of the Title column in the tag search.
pub(crate) const TITLE_KEY: &str = "title";
/// The key of the Profile column in the tag search.
pub(crate) const PROFILE_KEY: &str = "profile";
/// The key of the Agent column in the tag search.
pub(crate) const AGENT_KEY: &str = "agent";

/// A column of the sessions table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SessionColumn {
    /// The title of the session.
    Title,
    /// Its profile, with the icon of its agent.
    Profile,
    /// Its agent.
    Agent,
    /// How long ago it changed.
    Updated,
}

impl SessionColumn {
    /// Every column, in the order the table shows them.
    pub(crate) const ALL: [Self; 4] =
        [Self::Title, Self::Profile, Self::Agent, Self::Updated];

    /// Its position in the table.
    pub(crate) const fn index(self) -> usize {
        self as usize
    }

    /// Its title.
    pub(crate) fn title(self) -> Key {
        match self {
            Self::Title => Key::AgentsColumnTitle,
            Self::Profile => Key::AgentsProfile,
            Self::Agent => Key::AgentsAgent,
            Self::Updated => Key::AgentsColumnUpdated,
        }
    }

    /// Its key in the tag search; `None` for Updated, which is not
    /// searched.
    pub(crate) fn search_key(self) -> Option<&'static str> {
        match self {
            Self::Title => Some(TITLE_KEY),
            Self::Profile => Some(PROFILE_KEY),
            Self::Agent => Some(AGENT_KEY),
            Self::Updated => None,
        }
    }

    /// Its share of the width of the table.
    pub(crate) fn share(self) -> u16 {
        match self {
            Self::Title => 5,
            Self::Profile | Self::Agent => 2,
            Self::Updated => 1,
        }
    }

    /// Its least width in pixels, which keeps its title and a typical
    /// value readable: "Coder (Work)" with the agent icon in Profile, "12
    /// min ago" in Updated. The four least widths and the "⋯" column (36
    /// px) fit the sessions card of the smallest screen, 528 px inside the
    /// page and the card padding, so the table never scrolls sideways
    /// itself (issue 38, issue 25 of spec
    /// 2026-11-23-accounts-apart-from-profiles): below that width the
    /// whole page scrolls sideways, as every screen does.
    pub(crate) fn min_width(self) -> u16 {
        match self {
            Self::Title => 166,
            Self::Profile => 130,
            Self::Agent => 100,
            Self::Updated => 96,
        }
    }

    /// The column at `index`; `None` past the last one.
    pub(crate) fn at(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_column_is_found_at_its_own_index() {
        for (index, column) in SessionColumn::ALL.into_iter().enumerate() {
            assert_eq!(column.index(), index);
            assert_eq!(SessionColumn::at(index), Some(column));
        }
        assert_eq!(SessionColumn::at(SessionColumn::ALL.len()), None);
    }

    #[test]
    fn the_least_widths_and_the_menu_column_fit_the_smallest_card() {
        let least: u16 = SessionColumn::ALL
            .iter()
            .map(|column| column.min_width())
            .sum();

        assert!(least + 36 <= 528, "{least}");
    }
}
