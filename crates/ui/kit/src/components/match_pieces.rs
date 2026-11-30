//! Splitting a title into the pieces a search matched and the rest, so the
//! command palette and the tag search draw the matched pieces in their own
//! look.

use std::ops::Range;

/// Splits `title` into pieces at the edges of `ranges`. Each piece says
/// whether it is part of a match.
pub(super) fn title_pieces<'t>(
    title: &'t str,
    ranges: &[Range<usize>],
) -> Vec<(&'t str, bool)> {
    let mut pieces = Vec::new();
    let mut start = 0;

    for range in ranges {
        if start < range.start {
            pieces.push((&title[start..range.start], false));
        }
        pieces.push((&title[range.clone()], true));
        start = range.end;
    }
    if start < title.len() {
        pieces.push((&title[start..], false));
    }

    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Byte ranges written as `(start, end)` pairs.
    type Spans = &'static [(usize, usize)];
    /// Title pieces and whether each one is part of a match.
    type Pieces = &'static [(&'static str, bool)];

    #[test]
    fn given_ranges_when_title_split_then_pieces_cover_the_title() {
        // (title, ranges as (start, end) bytes, expected pieces)
        let cases: [(&str, Spans, Pieces); 5] = [
            ("laptop", &[], &[("laptop", false)]),
            ("laptop", &[(0, 2)], &[("la", true), ("ptop", false)]),
            (
                "htop on laptop",
                &[(8, 10)],
                &[("htop on ", false), ("la", true), ("ptop", false)],
            ),
            (
                "banana",
                &[(1, 3), (3, 5)],
                &[("b", false), ("an", true), ("an", true), ("a", false)],
            ),
            (
                "Сервер Продакшн",
                &[(13, 21)],
                &[("Сервер ", false), ("Прод", true), ("акшн", false)],
            ),
        ];

        for (title, spans, expected) in cases {
            let ranges: Vec<Range<usize>> =
                spans.iter().map(|(start, end)| *start..*end).collect();

            assert_eq!(title_pieces(title, &ranges), expected, "{title:?}");
        }
    }
}
