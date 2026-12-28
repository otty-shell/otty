//! Pure helpers that format Windows `CreateProcessW` command lines,
//! Unicode environment blocks, and ConPTY dimensions.
//!
//! Kept separate from the Win32 FFI in `windows.rs` so the quoting,
//! sorting, and clamping rules run in unit tests on every host platform.

use std::ffi::{OsStr, OsString};

use crate::PtySize;

/// Build a NUL-terminated UTF-16 command line for `CreateProcessW`, quoting
/// arguments with the `CommandLineToArgvW` rules.
pub(crate) fn build_command_line(program: &str, args: &[String]) -> Vec<u16> {
    let mut wide = Vec::new();

    append_quoted_arg(&mut wide, program);
    for arg in args {
        wide.push(b' ' as u16);
        append_quoted_arg(&mut wide, arg);
    }
    wide.push(0);

    wide
}

/// Build a sorted, double-NUL-terminated UTF-16 environment block for
/// `CreateProcessW` with `CREATE_UNICODE_ENVIRONMENT`.
///
/// Variable names match case-insensitively, as Windows requires. `removals`
/// drop entries from `base`, and `overrides` replace or add entries.
pub(crate) fn build_environment_block(
    base: &[(OsString, OsString)],
    overrides: &[(String, String)],
    removals: &[String],
) -> Vec<u16> {
    let mut entries: Vec<(OsString, OsString)> = base
        .iter()
        .filter(|(key, _)| {
            !removals.iter().any(|drop| eq_env_key(key, drop))
                && !overrides.iter().any(|(name, _)| eq_env_key(key, name))
        })
        .cloned()
        .collect();

    for (key, value) in overrides {
        if let Some(existing) =
            entries.iter_mut().find(|(name, _)| eq_env_key(name, key))
        {
            existing.0 = OsString::from(key);
            existing.1 = OsString::from(value);
        } else {
            entries.push((OsString::from(key), OsString::from(value)));
        }
    }

    entries.sort_by(|(left, _), (right, _)| {
        left.to_string_lossy()
            .to_uppercase()
            .cmp(&right.to_string_lossy().to_uppercase())
    });

    if entries.is_empty() {
        return vec![0, 0];
    }

    let mut block = Vec::new();
    for (key, value) in entries {
        extend_wide(&mut block, &key);
        block.push(b'=' as u16);
        extend_wide(&mut block, &value);
        block.push(0);
    }
    block.push(0);

    block
}

/// Clamp a [`PtySize`] to valid ConPTY `(cols, rows)` `i16` coordinates
/// (`1..=i16::MAX`).
pub(crate) fn clamp_coord(size: PtySize) -> (i16, i16) {
    let cols = size.cols.clamp(1, i16::MAX as u16) as i16;
    let rows = size.rows.clamp(1, i16::MAX as u16) as i16;

    (cols, rows)
}

/// Encode `value` as NUL-terminated UTF-16 for Win32 wide APIs.
#[cfg(windows)]
pub(crate) fn encode_wide_nul(value: &OsStr) -> Vec<u16> {
    let mut wide = Vec::new();

    extend_wide(&mut wide, value);
    wide.push(0);

    wide
}

fn append_quoted_arg(wide: &mut Vec<u16>, arg: &str) {
    let needs_quotes =
        arg.is_empty() || arg.chars().any(|c| matches!(c, ' ' | '\t' | '"'));
    if !needs_quotes {
        wide.extend(arg.encode_utf16());
        return;
    }

    wide.push(b'"' as u16);
    let mut backslashes = 0usize;
    for unit in arg.encode_utf16() {
        if unit == b'\\' as u16 {
            backslashes += 1;
        } else if unit == b'"' as u16 {
            for _ in 0..backslashes * 2 + 1 {
                wide.push(b'\\' as u16);
            }
            backslashes = 0;
            wide.push(b'"' as u16);
        } else {
            for _ in 0..backslashes {
                wide.push(b'\\' as u16);
            }
            backslashes = 0;
            wide.push(unit);
        }
    }
    for _ in 0..backslashes * 2 {
        wide.push(b'\\' as u16);
    }
    wide.push(b'"' as u16);
}

fn eq_env_key(existing: &OsStr, target: &str) -> bool {
    existing.to_string_lossy().eq_ignore_ascii_case(target)
}

fn extend_wide(out: &mut Vec<u16>, value: &OsStr) {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;

        out.extend(value.encode_wide());
    }

    #[cfg(not(windows))]
    {
        out.extend(value.to_string_lossy().encode_utf16());
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::*;
    use crate::PtySize;

    fn decode_wide(wide: &[u16]) -> String {
        assert_eq!(wide.last(), Some(&0), "must be NUL-terminated");
        String::from_utf16(&wide[..wide.len() - 1]).expect("valid UTF-16")
    }

    fn decode_env_block(block: &[u16]) -> Vec<String> {
        assert!(block.len() >= 2, "must end with double NUL");
        assert_eq!(&block[block.len() - 2..], &[0, 0]);
        if block == [0, 0] {
            return Vec::new();
        }
        block[..block.len() - 2]
            .split(|&unit| unit == 0)
            .map(|entry| String::from_utf16(entry).expect("valid UTF-16"))
            .collect()
    }

    #[test]
    fn plain_program_and_args_are_space_separated() {
        let wide = build_command_line(
            "cmd.exe",
            &[String::from("/c"), String::from("echo"), String::from("hi")],
        );

        assert_eq!(decode_wide(&wide), "cmd.exe /c echo hi");
    }

    #[test]
    fn args_with_spaces_empty_quotes_and_backslashes_follow_windows_rules() {
        let wide = build_command_line(
            r"C:\Program Files\PowerShell\7\pwsh.exe",
            &[
                String::from(""),
                String::from("hello world"),
                String::from(r#"say "hi""#),
                String::from(r"C:\trailing dir\"),
                String::from(r#"a\"b"#),
            ],
        );

        assert_eq!(
            decode_wide(&wide),
            concat!(
                r#""C:\Program Files\PowerShell\7\pwsh.exe" "#,
                r#""" "#,
                r#""hello world" "#,
                r#""say \"hi\"" "#,
                r#""C:\trailing dir\\" "#,
                r#""a\\\"b""#,
            )
        );
    }

    #[test]
    fn env_block_overrides_and_removes_case_insensitively_and_sorts() {
        let base = vec![
            (OsString::from("SystemRoot"), OsString::from(r"C:\Windows")),
            (OsString::from("Path"), OsString::from(r"C:\old")),
            (OsString::from("DROP_ME"), OsString::from("1")),
            (OsString::from("alpha"), OsString::from("keep")),
        ];
        let overrides = vec![
            (String::from("PATH"), String::from(r"C:\new")),
            (String::from("TERM"), String::from("xterm-256color")),
        ];
        let removals = vec![String::from("drop_me")];

        let block = build_environment_block(&base, &overrides, &removals);

        assert_eq!(
            decode_env_block(&block),
            vec![
                "alpha=keep",
                r"PATH=C:\new",
                r"SystemRoot=C:\Windows",
                "TERM=xterm-256color",
            ]
        );
    }

    #[test]
    fn empty_env_block_has_double_nul_terminator() {
        let block = build_environment_block(&[], &[], &[]);

        assert_eq!(block, vec![0, 0]);
        assert!(decode_env_block(&block).is_empty());
    }

    #[test]
    fn clamp_coord_bounds_rows_and_cols_for_conpty() {
        assert_eq!(
            clamp_coord(PtySize {
                rows: 0,
                cols: 0,
                cell_width: 0,
                cell_height: 0,
            }),
            (1, 1)
        );
        assert_eq!(
            clamp_coord(PtySize {
                rows: 40,
                cols: 120,
                cell_width: 8,
                cell_height: 16,
            }),
            (120, 40)
        );
        assert_eq!(
            clamp_coord(PtySize {
                rows: u16::MAX,
                cols: u16::MAX,
                cell_width: 0,
                cell_height: 0,
            }),
            (i16::MAX, i16::MAX)
        );
    }
}
