use otty_agents::{
    AgentCommand, OwnLogin, ProviderEntry, ProviderId, Registry,
};

/// The open Add account dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AddAccountDialog {
    picked: Option<PickedPart>,
    is_list_open: bool,
    ready: Option<ReadyLogin>,
    error: Option<String>,
    is_starting: bool,
}

impl AddAccountDialog {
    /// The place in the registry's providers of the picked provider part;
    /// `None` when none is picked or it is no longer on.
    pub(crate) fn picked_index(&self, registry: &Registry) -> Option<usize> {
        let picked = self.picked.as_ref()?;

        registry
            .providers()
            .iter()
            .position(|entry| picked.is(entry))
    }

    /// The entry of the picked provider part, while it is on.
    pub(crate) fn picked_entry<'a>(
        &self,
        registry: &'a Registry,
    ) -> Option<&'a ProviderEntry> {
        let index = self.picked_index(registry)?;

        registry.providers().get(index)
    }

    /// Whether the list of the Provider select is open.
    pub(crate) fn is_list_open(&self) -> bool {
        self.is_list_open
    }

    /// The own login the picked part gave its command for, ready to make.
    pub(crate) fn ready(&self) -> Option<&ReadyLogin> {
        self.ready.as_ref()
    }

    /// Why the login can not be started, ready to show.
    pub(crate) fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Whether the folder of the ready own login is being made.
    pub(crate) fn is_starting(&self) -> bool {
        self.is_starting
    }

    /// Whether `login` is an own login of the picked provider part.
    pub(crate) fn is_picked_part_of(&self, login: &OwnLogin) -> bool {
        self.picked
            .as_ref()
            .is_some_and(|picked| picked.made(login))
    }

    /// A dialog with `entry` picked, if any, asked nothing yet.
    pub(crate) fn new(entry: Option<&ProviderEntry>) -> Self {
        Self {
            picked: entry.map(PickedPart::of),
            is_list_open: false,
            ready: None,
            error: None,
            is_starting: false,
        }
    }

    /// Open the list of the Provider select, or close it.
    pub(crate) fn toggle_list(&mut self) {
        self.is_list_open = !self.is_list_open;
    }

    /// Keep `ready`, the own login the picked part gave its command for;
    /// an earlier failure no longer shows.
    pub(crate) fn make_ready(&mut self, ready: ReadyLogin) {
        self.ready = Some(ready);
        self.error = None;
    }

    /// Start making the folder of the ready own login; an earlier failure
    /// no longer shows.
    pub(crate) fn start(&mut self) {
        self.is_starting = true;
        self.error = None;
    }

    /// Show `text` as why the login can not be started, and let Continue
    /// act again.
    pub(crate) fn fail(&mut self, text: String) {
        self.error = Some(text);
        self.is_starting = false;
    }

    /// The own login that was ready, as the dialog closes.
    pub(crate) fn into_ready(self) -> Option<ReadyLogin> {
        self.ready
    }
}

/// The provider part picked in the dialog: its plugin and its id.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PickedPart {
    plugin: String,
    provider: ProviderId,
}

impl PickedPart {
    /// The part of `entry`.
    fn of(entry: &ProviderEntry) -> Self {
        Self {
            plugin: entry.part().plugin().to_string(),
            provider: entry.id().clone(),
        }
    }

    /// Whether `entry` is this part.
    fn is(&self, entry: &ProviderEntry) -> bool {
        entry.id() == &self.provider && entry.part().plugin() == self.plugin
    }

    /// Whether `login` is an own login of this part.
    fn made(&self, login: &OwnLogin) -> bool {
        login.is_of(&self.plugin, &self.provider)
    }
}

/// A new own login and the login command its part gave for its folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReadyLogin {
    login: OwnLogin,
    command: AgentCommand,
}

impl ReadyLogin {
    /// The new own login.
    pub(crate) fn login(&self) -> &OwnLogin {
        &self.login
    }

    /// The agent's login command pointed at the own login's folder.
    pub(crate) fn command(&self) -> &AgentCommand {
        &self.command
    }

    /// The own login `login`, whose part gave `command` for its folder.
    pub(crate) fn new(login: OwnLogin, command: AgentCommand) -> Self {
        Self { login, command }
    }

    /// The own login and its command, to start the login.
    pub(crate) fn into_parts(self) -> (OwnLogin, AgentCommand) {
        (self.login, self.command)
    }
}
