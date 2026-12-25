//! Resolving the user's home folder from the process environment.

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

/// Return the user's home folder from the current process environment:
/// on Windows, `USERPROFILE`, then `HOMEDRIVE` + `HOMEPATH`, then `HOME`;
/// elsewhere, `HOME`. Empty values are ignored.
///
/// # Example
///
/// ```
/// let _home = otty_app_login_shell::user_home();
/// ```
pub fn user_home() -> Option<PathBuf> {
    resolve_user_home(
        cfg!(windows),
        std::env::var_os("HOME").as_deref(),
        std::env::var_os("USERPROFILE").as_deref(),
        std::env::var_os("HOMEDRIVE").as_deref(),
        std::env::var_os("HOMEPATH").as_deref(),
    )
}

/// Resolve the user's home folder from explicit environment values so both
/// Unix and Windows precedence rules are tested on every platform.
fn resolve_user_home(
    is_windows: bool,
    home: Option<&OsStr>,
    user_profile: Option<&OsStr>,
    home_drive: Option<&OsStr>,
    home_path: Option<&OsStr>,
) -> Option<PathBuf> {
    if is_windows {
        if let Some(profile) = non_empty_path(user_profile) {
            return Some(profile);
        }

        if let (Some(drive), Some(path)) = (
            home_drive.filter(|value| !value.is_empty()),
            home_path.filter(|value| !value.is_empty()),
        ) {
            let mut joined = OsString::from(drive);
            joined.push(path);
            return Some(PathBuf::from(joined));
        }
    }

    non_empty_path(home)
}

/// Return `value` as a path when it is set and non-empty.
fn non_empty_path(value: Option<&OsStr>) -> Option<PathBuf> {
    value.filter(|v| !v.is_empty()).map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_prefers_userprofile_then_homedrive_homepath_then_home() {
        let from_profile = resolve_user_home(
            true,
            Some(OsStr::new(r"E:\home")),
            Some(OsStr::new(r"C:\Users\alice")),
            Some(OsStr::new("D:")),
            Some(OsStr::new(r"\Users\bob")),
        );
        let from_drive = resolve_user_home(
            true,
            Some(OsStr::new(r"E:\home")),
            Some(OsStr::new("")),
            Some(OsStr::new("D:")),
            Some(OsStr::new(r"\Users\bob")),
        );
        let from_home = resolve_user_home(
            true,
            Some(OsStr::new(r"E:\home")),
            None,
            Some(OsStr::new("D:")),
            None,
        );
        let missing = resolve_user_home(true, None, None, None, None);

        assert_eq!(from_profile, Some(PathBuf::from(r"C:\Users\alice")));
        assert_eq!(from_drive, Some(PathBuf::from(r"D:\Users\bob")));
        assert_eq!(from_home, Some(PathBuf::from(r"E:\home")));
        assert_eq!(missing, None);
    }

    #[test]
    fn unix_reads_only_non_empty_home() {
        let from_home = resolve_user_home(
            false,
            Some(OsStr::new("/home/alice")),
            Some(OsStr::new(r"C:\Users\alice")),
            Some(OsStr::new("D:")),
            Some(OsStr::new(r"\Users\bob")),
        );
        let empty_home = resolve_user_home(
            false,
            Some(OsStr::new("")),
            Some(OsStr::new(r"C:\Users\alice")),
            None,
            None,
        );

        assert_eq!(from_home, Some(PathBuf::from("/home/alice")));
        assert_eq!(empty_home, None);
    }
}
