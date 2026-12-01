//! The rule for the licence of a plugin in the registry: an SPDX
//! expression made only of well-known open source licences, so the code a
//! person reviews may be read, built and shared.

/// The SPDX ids of the open source licences a plugin may use.
const OPEN_SOURCE_LICENSES: [&str; 16] = [
    "Apache-2.0",
    "MIT",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "ISC",
    "MPL-2.0",
    "Zlib",
    "Unlicense",
    "GPL-2.0-only",
    "GPL-2.0-or-later",
    "GPL-3.0-only",
    "GPL-3.0-or-later",
    "LGPL-2.1-or-later",
    "LGPL-3.0-or-later",
    "AGPL-3.0-only",
    "AGPL-3.0-or-later",
];

/// Whether `expression` is an SPDX expression of open source licences
/// only: ids of the list joined by `OR` or `AND`, with parentheses
/// allowed, such as `MIT OR Apache-2.0`.
///
/// ```
/// use otty_plugin_registry::is_open_source_license;
///
/// assert!(is_open_source_license("MIT OR Apache-2.0"));
/// assert!(!is_open_source_license("LicenseRef-Proprietary"));
/// ```
pub fn is_open_source_license(expression: &str) -> bool {
    let spaced = expression.replace('(', " ( ").replace(')', " ) ");
    let tokens: Vec<&str> = spaced.split_whitespace().collect();

    let mut position = 0;
    is_expression(&tokens, &mut position) && position == tokens.len()
}

/// Whether the tokens from `position` start with an expression: a term,
/// then `AND` or `OR` and a term, any number of times. `position` moves
/// past it.
fn is_expression(tokens: &[&str], position: &mut usize) -> bool {
    if !is_term(tokens, position) {
        return false;
    }

    while matches!(tokens.get(*position), Some(&"AND" | &"OR")) {
        *position += 1;
        if !is_term(tokens, position) {
            return false;
        }
    }

    true
}

/// Whether the tokens from `position` start with a term: a licence of the
/// list, or an expression in parentheses. `position` moves past it.
fn is_term(tokens: &[&str], position: &mut usize) -> bool {
    let Some(token) = tokens.get(*position) else {
        return false;
    };
    *position += 1;

    if *token != "(" {
        return OPEN_SOURCE_LICENSES.contains(token);
    }

    let inner = is_expression(tokens, position);
    let closed = tokens.get(*position) == Some(&")");
    *position += 1;

    inner && closed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_expression_of_open_source_licences_is_accepted() {
        for expression in [
            "Apache-2.0",
            "MIT OR Apache-2.0",
            "MIT AND Zlib",
            "(MIT OR Apache-2.0) AND BSD-3-Clause",
            "GPL-3.0-or-later OR (MPL-2.0 AND (ISC))",
        ] {
            assert!(is_open_source_license(expression), "{expression}");
        }
    }

    #[test]
    fn other_licences_and_broken_expressions_are_refused() {
        for expression in [
            "",
            "Proprietary",
            "MIT OR Proprietary",
            "mit",
            "MIT or Apache-2.0",
            "GPL-2.0",
            "Apache-2.0 WITH LLVM-exception",
            "MIT OR",
            "(MIT",
            "MIT)",
            "MIT Apache-2.0",
            "()",
        ] {
            assert!(!is_open_source_license(expression), "{expression:?}");
        }
    }
}
