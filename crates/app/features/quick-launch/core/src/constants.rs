/// Default SSH port.
pub(crate) const SSH_DEFAULT_PORT: u16 = 22;
/// The folder the launches of an import go in. Like the " copy" of a
/// duplicated launch it is a title in the user's tree, so it stays as it
/// is whatever the language.
pub(crate) const IMPORTED_FOLDER: &str = "Imported";
/// How often the launches tick while a launch runs or a save waits, in
/// milliseconds: the running rows blink and a changed tree is saved.
pub(crate) const QUICK_LAUNCHES_TICK_MS: u64 = 200;
