//! The saved settings, kept in OTTY's state database (`otty-app-state`):
//! read once at start before the first frame, read again when the Settings
//! dialog opens, and written on Save. The binary opens the store once and
//! gives it to every call. Turning the saved fields into settings is the
//! store's and the settings feature's work; only when to read and write,
//! and what a failure tells, is here.

use std::sync::Arc;

use iced::Task;
use otty_app_settings::{
    SettingsData, SettingsIntent, SettingsLoad, SettingsLoadStatus,
    SettingsProblem,
};
use otty_app_state::{StateError, Store};

/// Read the saved settings from `store` at start. Nothing saved is the
/// first start; a read that fails gives the defaults too, and the problem
/// the user is told about. The default shell is `default_shell`.
///
/// # Examples
///
/// ```
/// use otty_app_state::Store;
///
/// let (saved, problem) =
///     otty_app_settings_io::read_at_start(&Store::in_memory(), "/bin/bash");
///
/// assert_eq!(saved.terminal_shell(), "/bin/bash");
/// assert!(problem.is_none());
/// ```
pub fn read_at_start(
    store: &Store,
    default_shell: &str,
) -> (SettingsData, Option<SettingsProblem>) {
    settings_at_start(store.read_settings(default_shell), default_shell)
}

/// Read the saved settings from `store` in the background, for the open
/// dialog, with `default_shell` as the default shell; the answer comes
/// back as [`SettingsIntent::ReloadLoaded`] or
/// [`SettingsIntent::ReloadFailed`].
///
/// # Examples
///
/// ```
/// use std::sync::Arc;
///
/// use otty_app_state::Store;
///
/// let read = otty_app_settings_io::read(
///     &Arc::new(Store::in_memory()),
///     String::from("/bin/bash"),
/// );
///
/// assert_eq!(read.units(), 1);
/// ```
pub fn read(store: &Arc<Store>, default_shell: String) -> Task<SettingsIntent> {
    let store = Arc::clone(store);

    Task::perform(
        async move { store.read_settings(&default_shell) },
        read_finished,
    )
}

/// Save `settings` in `store` in the background; the answer comes back as
/// [`SettingsIntent::SaveCompleted`] with what was saved, or
/// [`SettingsIntent::SaveFailed`].
///
/// # Examples
///
/// ```
/// use std::sync::Arc;
///
/// use otty_app_settings::SettingsData;
/// use otty_app_state::Store;
///
/// let write = otty_app_settings_io::write(
///     &Arc::new(Store::in_memory()),
///     SettingsData::defaults("/bin/sh"),
/// );
///
/// assert_eq!(write.units(), 1);
/// ```
pub fn write(
    store: &Arc<Store>,
    settings: SettingsData,
) -> Task<SettingsIntent> {
    let store = Arc::clone(store);

    Task::perform(
        async move { store.write_settings(&settings).map(|()| settings) },
        write_finished,
    )
}

/// What the read at start gives: the settings of `read`, or the defaults
/// with `default_shell` and the problem to tell.
fn settings_at_start(
    read: Result<SettingsLoad, StateError>,
    default_shell: &str,
) -> (SettingsData, Option<SettingsProblem>) {
    match read.map(SettingsLoad::into_parts) {
        Ok((data, SettingsLoadStatus::Invalid(message))) => {
            log::warn!("saved settings invalid: {message}");
            (data, Some(SettingsProblem::FileInvalid(message)))
        },
        Ok((data, _)) => (data, None),
        Err(err) => {
            log::warn!("settings read failed: {err}");
            let problem = SettingsProblem::ReadFailed(format!("{err}"));
            (SettingsData::defaults(default_shell), Some(problem))
        },
    }
}

fn read_finished(result: Result<SettingsLoad, StateError>) -> SettingsIntent {
    match result {
        Ok(load) => SettingsIntent::ReloadLoaded(load),
        Err(err) => SettingsIntent::ReloadFailed(format!("{err}")),
    }
}

fn write_finished(result: Result<SettingsData, StateError>) -> SettingsIntent {
    match result {
        Ok(settings) => SettingsIntent::SaveCompleted(settings),
        Err(err) => SettingsIntent::SaveFailed(format!("{err}")),
    }
}

#[cfg(test)]
mod tests {
    use otty_app_i18n::Locale;
    use otty_app_settings::LanguageSetting;
    use otty_app_testing::task::task_outputs;
    use otty_app_theme::theme::BuiltinTheme;

    use super::*;

    /// The system shell the binary would read from `SHELL`.
    const DEFAULT_SHELL: &str = "/usr/bin/otty-test-default-shell";

    /// Settings that differ from the defaults in every field.
    fn changed() -> SettingsData {
        let mut settings = SettingsData::defaults(DEFAULT_SHELL);
        settings.set_terminal_shell(String::from("/bin/zsh"));
        settings.set_terminal_editor(String::from("vim"));
        settings.set_theme(BuiltinTheme::OttyLight);
        settings.set_language(LanguageSetting::Fixed(Locale::ZhCn));
        settings
    }

    /// Nothing saved is the first start: the defaults, and nothing to
    /// tell.
    #[test]
    fn at_start_nothing_saved_gives_the_defaults_and_tells_nothing() {
        let (saved, problem) =
            read_at_start(&Store::in_memory(), DEFAULT_SHELL);

        assert_eq!(saved, SettingsData::defaults(DEFAULT_SHELL));
        assert_eq!(problem, None);
    }

    /// A read that fails gives the defaults and the problem with its
    /// reason: the next save writes over what is saved.
    #[test]
    fn at_start_a_failed_read_gives_the_defaults_and_a_problem() {
        let failed = Err(StateError::Damaged(String::from("page 3")));

        let (saved, problem) = settings_at_start(failed, DEFAULT_SHELL);

        let reason = format!("{}", StateError::Damaged(String::from("page 3")));
        assert_eq!(saved, SettingsData::defaults(DEFAULT_SHELL));
        assert_eq!(problem, Some(SettingsProblem::ReadFailed(reason)));
    }

    /// The save of the dialog is read back at the next start and when the
    /// dialog opens again.
    #[test]
    fn saved_settings_are_read_back_the_same() {
        let store = Arc::new(Store::in_memory());

        let saved = task_outputs(write(&store, changed()));
        let reread = task_outputs(read(&store, String::from(DEFAULT_SHELL)));
        let (at_start, problem) = read_at_start(&store, DEFAULT_SHELL);

        assert!(matches!(
            saved.as_slice(),
            [SettingsIntent::SaveCompleted(settings)] if *settings == changed()
        ));
        assert!(matches!(
            reread.as_slice(),
            [SettingsIntent::ReloadLoaded(load)]
                if load.clone().into_parts().0 == changed()
        ));
        assert_eq!(at_start, changed());
        assert_eq!(problem, None);
    }

    #[test]
    fn a_failed_read_reaches_the_feature_with_its_reason() {
        let reason = format!("{}", StateError::ReadOnly);

        assert!(matches!(
            read_finished(Err(StateError::ReadOnly)),
            SettingsIntent::ReloadFailed(message) if message == reason
        ));
    }

    #[test]
    fn a_failed_write_reaches_the_feature_with_its_reason() {
        let reason = format!("{}", StateError::ReadOnly);

        assert!(matches!(
            write_finished(Err(StateError::ReadOnly)),
            SettingsIntent::SaveFailed(message) if message == reason
        ));
    }

    #[test]
    fn a_finished_read_reaches_the_feature() {
        assert!(matches!(
            read_finished(Ok(SettingsLoad::missing(DEFAULT_SHELL))),
            SettingsIntent::ReloadLoaded(_)
        ));
    }

    /// Kept for the status the feature reads: a load that says its saved
    /// settings were broken tells the user, with the defaults.
    #[test]
    fn at_start_broken_saved_settings_tell_the_problem() {
        let broken = SettingsLoad::new(
            SettingsData::defaults(DEFAULT_SHELL),
            SettingsLoadStatus::Invalid(String::from("not JSON")),
        );

        let (_, problem) = settings_at_start(Ok(broken), DEFAULT_SHELL);

        assert_eq!(
            problem,
            Some(SettingsProblem::FileInvalid(String::from("not JSON")))
        );
    }
}
