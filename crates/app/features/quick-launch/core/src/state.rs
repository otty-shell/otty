use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use iced::Point;
use otty_app_domain::exit_behavior::ExitBehavior;
use otty_app_domain::quick_launch::{CommandSpec, NodePath, QuickLaunch};
use otty_ui_kit::components::context_menu::MenuPlace;

use crate::types::{
    CommandLaunchOptions, ContextMenuTarget, DropTarget, InlineEditKind,
    LaunchInfo, QuickLaunchFile, QuickLaunchType, SshLaunchOptions,
    SshSecretRequest, WizardMode, WizardOptions,
};

/// Core state for the quick launch tree and interactions.
#[derive(Debug, Clone)]
pub(crate) struct QuickLaunchState {
    data: QuickLaunchFile,
    dirty: bool,
    persist_in_flight: bool,
    /// Whether the last save failed, so the tree on screen is not saved.
    /// The save is not tried again on ticks; the next edit saves the whole
    /// tree. The user is told only about the first failure of a run.
    persist_failing: bool,
    selected_path: Option<NodePath>,
    hovered_path: Option<NodePath>,
    pressed_path: Option<NodePath>,
    launching: HashMap<NodePath, LaunchInfo>,
    canceled_launches: Vec<u64>,
    next_launch_id: u64,
    blink_nonce: u64,
    context_menu: Option<ContextMenuState>,
    inline_edit: Option<InlineEditState>,
    drag: Option<DragState>,
    drop_target: Option<DropTarget>,
    cursor: Point,
    wizard: WizardState,
    secret_prompt: Option<SecretPromptState>,
}

impl Default for QuickLaunchState {
    fn default() -> Self {
        Self {
            data: QuickLaunchFile::default(),
            dirty: false,
            persist_in_flight: false,
            persist_failing: false,
            selected_path: None,
            hovered_path: None,
            pressed_path: None,
            launching: HashMap::new(),
            canceled_launches: Vec::new(),
            next_launch_id: 1,
            blink_nonce: 0,
            context_menu: None,
            inline_edit: None,
            drag: None,
            drop_target: None,
            cursor: Point::ORIGIN,
            wizard: WizardState::default(),
            secret_prompt: None,
        }
    }
}

impl QuickLaunchState {
    pub(crate) fn with_data(data: QuickLaunchFile) -> Self {
        Self {
            data,
            ..Default::default()
        }
    }

    pub(crate) fn data(&self) -> &QuickLaunchFile {
        &self.data
    }

    pub(crate) fn data_mut(&mut self) -> &mut QuickLaunchFile {
        &mut self.data
    }

    pub(crate) fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub(crate) fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    pub(crate) fn is_persist_in_flight(&self) -> bool {
        self.persist_in_flight
    }

    /// Start a save of the tree as it is now. An edit made while the save
    /// runs marks the tree dirty again, so the next tick saves it after.
    pub(crate) fn begin_persist(&mut self) {
        self.persist_in_flight = true;
        self.dirty = false;
    }

    /// Add `imported`, the launches of an imported file, in a new folder at
    /// the end of the top of the tree on screen, unsaved edits included,
    /// and save it as any edit is saved. The rows the user had keep their
    /// places, so selection and hover stay right.
    pub(crate) fn add_imported(&mut self, imported: &QuickLaunchFile) {
        let tree = std::mem::take(&mut self.data);
        self.data = tree.with_imported(imported);

        self.dirty = true;
    }

    pub(crate) fn complete_persist(&mut self) {
        self.persist_in_flight = false;
        self.persist_failing = false;
    }

    /// End a failed save. It is not tried again on ticks, which would fail
    /// the same way (a second OTTY only reads state.db); the next edit
    /// saves the whole tree. Return whether this is the first failure since
    /// the last good save, the one to log and tell the user about.
    pub(crate) fn fail_persist(&mut self) -> bool {
        self.persist_in_flight = false;

        let is_first = !self.persist_failing;
        self.persist_failing = true;

        is_first
    }

    pub(crate) fn selected_path(&self) -> Option<&NodePath> {
        self.selected_path.as_ref()
    }

    pub(crate) fn set_selected_path(&mut self, path: Option<NodePath>) {
        self.selected_path = path;
    }

    pub(crate) fn clear_selected_path(&mut self) {
        self.selected_path = None;
    }

    pub(crate) fn hovered_path(&self) -> Option<&NodePath> {
        self.hovered_path.as_ref()
    }

    pub(crate) fn set_hovered_path(&mut self, path: Option<NodePath>) {
        self.hovered_path = path;
    }

    pub(crate) fn pressed_path(&self) -> Option<&NodePath> {
        self.pressed_path.as_ref()
    }

    pub(crate) fn set_pressed_path(&mut self, path: Option<NodePath>) {
        self.pressed_path = path;
    }

    pub(crate) fn clear_pressed_path(&mut self) {
        self.pressed_path = None;
    }

    pub(crate) fn cursor(&self) -> Point {
        self.cursor
    }

    pub(crate) fn set_cursor(&mut self, position: Point) {
        self.cursor = position;
    }

    pub(crate) fn context_menu(&self) -> Option<&ContextMenuState> {
        self.context_menu.as_ref()
    }

    pub(crate) fn context_menu_cloned(&self) -> Option<ContextMenuState> {
        self.context_menu.clone()
    }

    pub(crate) fn set_context_menu(&mut self, menu: Option<ContextMenuState>) {
        self.context_menu = menu;
    }

    pub(crate) fn clear_context_menu(&mut self) {
        self.context_menu = None;
    }

    pub(crate) fn inline_edit(&self) -> Option<&InlineEditState> {
        self.inline_edit.as_ref()
    }

    pub(crate) fn inline_edit_mut(&mut self) -> Option<&mut InlineEditState> {
        self.inline_edit.as_mut()
    }

    pub(crate) fn set_inline_edit(&mut self, edit: Option<InlineEditState>) {
        self.inline_edit = edit;
    }

    pub(crate) fn clear_inline_edit(&mut self) {
        self.inline_edit = None;
    }

    pub(crate) fn take_inline_edit(&mut self) -> Option<InlineEditState> {
        self.inline_edit.take()
    }

    pub(crate) fn drag(&self) -> Option<&DragState> {
        self.drag.as_ref()
    }

    pub(crate) fn drag_mut(&mut self) -> Option<&mut DragState> {
        self.drag.as_mut()
    }

    pub(crate) fn set_drag(&mut self, drag: Option<DragState>) {
        self.drag = drag;
    }

    pub(crate) fn take_drag(&mut self) -> Option<DragState> {
        self.drag.take()
    }

    pub(crate) fn clear_drag(&mut self) {
        self.drag = None;
    }

    pub(crate) fn drop_target(&self) -> Option<&DropTarget> {
        self.drop_target.as_ref()
    }

    pub(crate) fn set_drop_target(&mut self, target: Option<DropTarget>) {
        self.drop_target = target;
    }

    pub(crate) fn take_drop_target(&mut self) -> Option<DropTarget> {
        self.drop_target.take()
    }

    pub(crate) fn clear_drop_target(&mut self) {
        self.drop_target = None;
    }

    pub(crate) fn launching(&self) -> &HashMap<NodePath, LaunchInfo> {
        &self.launching
    }

    pub(crate) fn launching_mut(
        &mut self,
    ) -> &mut HashMap<NodePath, LaunchInfo> {
        &mut self.launching
    }

    pub(crate) fn has_active_launches(&self) -> bool {
        !self.launching.is_empty()
    }

    pub(crate) fn is_launching(&self, path: &NodePath) -> bool {
        self.launching.contains_key(path)
    }

    pub(crate) fn launch_info(&self, path: &[String]) -> Option<&LaunchInfo> {
        self.launching.get(path)
    }

    pub(crate) fn begin_launch(
        &mut self,
        path: NodePath,
        cancel: Arc<AtomicBool>,
    ) -> u64 {
        let id = self.next_launch_id;
        self.next_launch_id += 1;
        self.launching.insert(
            path,
            LaunchInfo {
                id,
                launch_ticks: 0,
                is_indicator_highlighted: false,
                cancel,
            },
        );
        id
    }

    pub(crate) fn remove_launch(
        &mut self,
        path: &[String],
    ) -> Option<LaunchInfo> {
        self.launching.remove(path)
    }

    pub(crate) fn cancel_launch(&mut self, path: &[String]) {
        if let Some(info) = self.launching.get(path) {
            info.cancel.store(true, Ordering::Relaxed);
            self.canceled_launches.push(info.id);
        }
    }

    pub(crate) fn take_canceled_launch(&mut self, launch_id: u64) -> bool {
        if let Some(pos) = self
            .canceled_launches
            .iter()
            .position(|&id| id == launch_id)
        {
            self.canceled_launches.remove(pos);
            true
        } else {
            false
        }
    }

    pub(crate) fn blink_nonce(&self) -> u64 {
        self.blink_nonce
    }

    pub(crate) fn advance_blink_nonce(&mut self) {
        self.blink_nonce = self.blink_nonce.wrapping_add(1);
    }

    #[cfg(test)]
    pub(crate) fn set_blink_nonce_for_tests(&mut self, value: u64) {
        self.blink_nonce = value;
    }

    pub(crate) fn wizard(&self) -> &WizardState {
        &self.wizard
    }

    pub(crate) fn wizard_mut(&mut self) -> &mut WizardState {
        &mut self.wizard
    }

    pub(crate) fn secret_prompt(&self) -> Option<&SecretPromptState> {
        self.secret_prompt.as_ref()
    }

    pub(crate) fn secret_prompt_mut(
        &mut self,
    ) -> Option<&mut SecretPromptState> {
        self.secret_prompt.as_mut()
    }

    pub(crate) fn open_secret_prompt(&mut self, prompt: SecretPromptState) {
        self.secret_prompt = Some(prompt);
    }

    pub(crate) fn close_secret_prompt(&mut self) {
        self.secret_prompt = None;
    }

    pub(crate) fn take_secret_prompt(&mut self) -> Option<SecretPromptState> {
        self.secret_prompt.take()
    }

    /// Return whether an overlay of the launches is open: the context menu,
    /// the SSH secret prompt or the inline edit.
    pub(crate) fn has_overlay(&self) -> bool {
        self.context_menu.is_some()
            || self.secret_prompt.is_some()
            || self.inline_edit.is_some()
    }
}

/// Dialog that asks for an SSH passphrase or password and then relaunches
/// the quick launch with it.
#[derive(Clone)]
pub(crate) struct SecretPromptState {
    path: NodePath,
    command: Box<QuickLaunch>,
    request: SshSecretRequest,
    value: String,
    input_id: iced::widget::Id,
}

impl SecretPromptState {
    /// What secret to ask for and why.
    pub(crate) fn request(&self) -> &SshSecretRequest {
        &self.request
    }

    /// Title of the launch that asks for the secret.
    pub(crate) fn launch_title(&self) -> &str {
        self.command.title()
    }

    /// Account the launch logs in as, such as `ubuntu@192.168.1.20`.
    pub(crate) fn account(&self) -> String {
        self.command.ssh_account().unwrap_or_default()
    }

    /// Secret typed so far.
    pub(crate) fn value(&self) -> &str {
        &self.value
    }

    /// Widget id of the secret input, used to focus it.
    pub(crate) fn input_id(&self) -> &iced::widget::Id {
        &self.input_id
    }

    /// Ask for `request` before running `command`, the launch at `path`.
    pub(crate) fn new(
        path: NodePath,
        command: Box<QuickLaunch>,
        request: SshSecretRequest,
    ) -> Self {
        Self {
            path,
            command,
            request,
            value: String::new(),
            input_id: iced::widget::Id::unique(),
        }
    }

    pub(crate) fn set_value(&mut self, value: String) {
        self.value = value;
    }

    /// Consume the prompt into the launch it belongs to and the typed secret.
    pub(crate) fn into_launch(self) -> (NodePath, QuickLaunch, String) {
        (self.path, *self.command, self.value)
    }
}

/// Hide the typed secret so it never reaches logs.
impl std::fmt::Debug for SecretPromptState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SecretPromptState")
            .field("path", &self.path)
            .field("request", &self.request)
            .field("value", &"<redacted>")
            .finish()
    }
}

/// Active context menu state.
#[derive(Debug, Default, Clone)]
pub(crate) struct ContextMenuState {
    target: ContextMenuTarget,
    /// The pointer when the menu opened and the main area it stays inside.
    place: MenuPlace,
}

impl ContextMenuState {
    pub(crate) fn target(&self) -> ContextMenuTarget {
        self.target.clone()
    }

    pub(crate) fn place(&self) -> MenuPlace {
        self.place
    }

    pub(crate) fn with_target(mut self, target: ContextMenuTarget) -> Self {
        self.target = target;
        self
    }

    pub(crate) fn with_place(mut self, place: MenuPlace) -> Self {
        self.place = place;
        self
    }
}

/// Active inline edit state.
#[derive(Debug, Clone)]
pub(crate) struct InlineEditState {
    pub(crate) kind: InlineEditKind,
    pub(crate) value: String,
    pub(crate) error: Option<String>,
    pub(crate) id: iced::widget::Id,
}

/// Active drag state.
#[derive(Debug, Clone)]
pub(crate) struct DragState {
    pub(crate) source: NodePath,
    pub(crate) origin: Point,
    pub(crate) active: bool,
}

/// Wizard editor states keyed by tab id, and the tab in front.
#[derive(Debug, Default, Clone)]
pub(crate) struct WizardState {
    editors: HashMap<u64, WizardEditorState>,
    /// The tab in front, as the tabs reported it; the main area shows its
    /// editor.
    front_tab_id: Option<u64>,
}

impl WizardState {
    pub(crate) fn editor(&self, tab_id: u64) -> Option<&WizardEditorState> {
        self.editors.get(&tab_id)
    }

    /// The tab in front, whether it has an editor or not.
    pub(crate) fn front_tab_id(&self) -> Option<u64> {
        self.front_tab_id
    }

    /// Remember the tab in front: the editor of a new tab, a tab the user
    /// activated, or the tab left in front after one closed.
    pub(crate) fn set_front_tab(&mut self, tab_id: Option<u64>) {
        self.front_tab_id = tab_id;
    }

    pub(crate) fn editor_mut(
        &mut self,
        tab_id: u64,
    ) -> Option<&mut WizardEditorState> {
        self.editors.get_mut(&tab_id)
    }

    pub(crate) fn initialize_create(&mut self, tab_id: u64, parent: NodePath) {
        self.editors.insert(tab_id, WizardEditorState::new(parent));
    }

    pub(crate) fn initialize_edit(
        &mut self,
        tab_id: u64,
        path: NodePath,
        command: &QuickLaunch,
    ) {
        self.editors
            .insert(tab_id, WizardEditorState::from_command(path, command));
    }

    pub(crate) fn remove_tab(&mut self, tab_id: u64) {
        self.editors.remove(&tab_id);
    }
}

/// Runtime state for a quick launch editor tab.
#[derive(Debug, Clone)]
pub(crate) struct WizardEditorState {
    mode: WizardMode,
    title: String,
    options: WizardOptions,
    exit_behavior: ExitBehavior,
    error: Option<String>,
}

impl WizardEditorState {
    /// Build state for creating a command in the target folder.
    pub(crate) fn new(parent_path: NodePath) -> Self {
        Self {
            mode: WizardMode::Create { parent_path },
            title: String::new(),
            options: WizardOptions::Custom(CommandLaunchOptions::default()),
            exit_behavior: ExitBehavior::default(),
            error: None,
        }
    }

    /// Build state from an existing command.
    pub(crate) fn from_command(path: NodePath, command: &QuickLaunch) -> Self {
        match command.spec() {
            CommandSpec::Custom { custom } => {
                let mut options = CommandLaunchOptions::default();
                options.set_program(custom.program().to_string());
                options.set_working_directory(
                    custom.working_directory().unwrap_or_default().to_string(),
                );
                options.set_args(custom.args().to_vec());
                options.set_envs(
                    custom
                        .env()
                        .iter()
                        .map(|env| {
                            (env.key().to_string(), env.value().to_string())
                        })
                        .collect(),
                );

                Self {
                    mode: WizardMode::Edit { path },
                    title: command.title().to_string(),
                    options: WizardOptions::Custom(options),
                    exit_behavior: command.exit_behavior(),
                    error: None,
                }
            },
            CommandSpec::Ssh { ssh } => {
                let mut options = SshLaunchOptions::default();
                options.set_host(ssh.host().to_string());
                options.set_port(ssh.port().to_string());
                options.set_user(ssh.user().unwrap_or_default().to_string());
                options.set_identity_file(
                    ssh.identity_file().unwrap_or_default().to_string(),
                );
                options.set_extra_args(ssh.extra_args().to_vec());

                Self {
                    mode: WizardMode::Edit { path },
                    title: command.title().to_string(),
                    options: WizardOptions::Ssh(options),
                    exit_behavior: command.exit_behavior(),
                    error: None,
                }
            },
        }
    }

    pub(crate) fn mode(&self) -> &WizardMode {
        &self.mode
    }

    pub(crate) fn title(&self) -> &str {
        &self.title
    }

    pub(crate) fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub(crate) fn command_type(&self) -> QuickLaunchType {
        self.options.command_type()
    }

    /// What the launched tab does once its process exits.
    pub(crate) fn exit_behavior(&self) -> ExitBehavior {
        self.exit_behavior
    }

    pub(crate) fn is_create_mode(&self) -> bool {
        matches!(self.mode, WizardMode::Create { .. })
    }

    pub(crate) fn set_title(&mut self, value: String) {
        self.title = value;
    }

    pub(crate) fn set_error(&mut self, value: String) {
        self.error = Some(value);
    }

    pub(crate) fn clear_error(&mut self) {
        self.error = None;
    }

    pub(crate) fn set_exit_behavior(&mut self, value: ExitBehavior) {
        self.exit_behavior = value;
    }

    pub(crate) fn set_command_type(&mut self, command_type: QuickLaunchType) {
        if self.command_type() == command_type {
            return;
        }
        self.options = match command_type {
            QuickLaunchType::Custom => {
                WizardOptions::Custom(CommandLaunchOptions::default())
            },
            QuickLaunchType::Ssh => {
                WizardOptions::Ssh(SshLaunchOptions::default())
            },
        };
    }

    pub(crate) fn custom(&self) -> Option<&CommandLaunchOptions> {
        match &self.options {
            WizardOptions::Custom(custom) => Some(custom),
            _ => None,
        }
    }

    pub(crate) fn ssh(&self) -> Option<&SshLaunchOptions> {
        match &self.options {
            WizardOptions::Ssh(ssh) => Some(ssh),
            _ => None,
        }
    }

    pub(crate) fn set_program(&mut self, value: String) {
        if let Some(custom) = self.custom_mut() {
            custom.set_program(value);
        }
    }

    pub(crate) fn set_working_directory(&mut self, value: String) {
        if let Some(custom) = self.custom_mut() {
            custom.set_working_directory(value);
        }
    }

    pub(crate) fn set_arg_input(&mut self, value: String) {
        if let Some(custom) = self.custom_mut() {
            custom.set_arg_input(value);
        }
    }

    pub(crate) fn submit_arg(&mut self) {
        if let Some(custom) = self.custom_mut() {
            custom.submit_arg();
        }
    }

    pub(crate) fn backspace_arg(&mut self) {
        if let Some(custom) = self.custom_mut() {
            custom.backspace_arg();
        }
    }

    pub(crate) fn remove_arg(&mut self, index: usize) {
        if let Some(custom) = self.custom_mut() {
            custom.remove_arg(index);
        }
    }

    pub(crate) fn add_env(&mut self) {
        if let Some(custom) = self.custom_mut() {
            custom.add_env();
        }
    }

    pub(crate) fn remove_env(&mut self, index: usize) {
        if let Some(custom) = self.custom_mut() {
            custom.remove_env(index);
        }
    }

    pub(crate) fn update_env_key(&mut self, index: usize, value: String) {
        if let Some(custom) = self.custom_mut() {
            custom.update_env_key(index, value);
        }
    }

    pub(crate) fn update_env_value(&mut self, index: usize, value: String) {
        if let Some(custom) = self.custom_mut() {
            custom.update_env_value(index, value);
        }
    }

    pub(crate) fn set_host(&mut self, value: String) {
        if let Some(ssh) = self.ssh_mut() {
            ssh.set_host(value);
        }
    }

    pub(crate) fn set_user(&mut self, value: String) {
        if let Some(ssh) = self.ssh_mut() {
            ssh.set_user(value);
        }
    }

    pub(crate) fn set_port(&mut self, value: String) {
        if let Some(ssh) = self.ssh_mut() {
            ssh.set_port(value);
        }
    }

    pub(crate) fn set_identity_file(&mut self, value: String) {
        if let Some(ssh) = self.ssh_mut() {
            ssh.set_identity_file(value);
        }
    }

    pub(crate) fn set_extra_arg_input(&mut self, value: String) {
        if let Some(ssh) = self.ssh_mut() {
            ssh.set_extra_arg_input(value);
        }
    }

    pub(crate) fn submit_extra_arg(&mut self) {
        if let Some(ssh) = self.ssh_mut() {
            ssh.submit_extra_arg();
        }
    }

    pub(crate) fn backspace_extra_arg(&mut self) {
        if let Some(ssh) = self.ssh_mut() {
            ssh.backspace_extra_arg();
        }
    }

    pub(crate) fn remove_extra_arg(&mut self, index: usize) {
        if let Some(ssh) = self.ssh_mut() {
            ssh.remove_extra_arg(index);
        }
    }

    /// Turn text typed in the argument fields but not yet confirmed with
    /// Enter into arguments, so Save does not drop it.
    pub(crate) fn commit_pending_args(&mut self) {
        self.submit_arg();
        self.submit_extra_arg();
    }

    fn custom_mut(&mut self) -> Option<&mut CommandLaunchOptions> {
        match &mut self.options {
            WizardOptions::Custom(custom) => Some(custom),
            _ => None,
        }
    }

    fn ssh_mut(&mut self) -> Option<&mut SshLaunchOptions> {
        match &mut self.options {
            WizardOptions::Ssh(ssh) => Some(ssh),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use otty_app_domain::quick_launch::SshCommand;

    use super::*;
    use crate::constants::SSH_DEFAULT_PORT;

    #[test]
    fn given_default_state_when_created_then_not_dirty() {
        let state = QuickLaunchState::default();
        assert!(!state.is_dirty());
        assert!(!state.is_persist_in_flight());
    }

    #[test]
    fn given_new_editor_when_created_then_tab_closes_on_exit_by_default() {
        let editor = WizardEditorState::new(vec![]);

        assert_eq!(editor.exit_behavior(), ExitBehavior::Close);
    }

    #[test]
    fn given_saved_command_when_editing_then_exit_behavior_is_loaded() {
        let command = QuickLaunch::new(
            String::from("Deploy"),
            CommandSpec::Ssh {
                ssh: SshCommand::new(
                    String::from("example.com"),
                    22,
                    None,
                    None,
                    Vec::new(),
                ),
            },
            ExitBehavior::CloseOnSuccess,
        );

        let editor = WizardEditorState::from_command(
            vec![String::from("Deploy")],
            &command,
        );

        assert_eq!(editor.exit_behavior(), ExitBehavior::CloseOnSuccess);
    }

    #[test]
    fn given_chosen_exit_behavior_when_switching_command_type_then_choice_is_kept()
     {
        let mut editor = WizardEditorState::new(vec![]);
        editor.set_exit_behavior(ExitBehavior::KeepOpen);

        editor.set_command_type(QuickLaunchType::Ssh);

        assert_eq!(editor.exit_behavior(), ExitBehavior::KeepOpen);
    }

    #[test]
    fn given_create_editor_when_switching_command_type_then_options_reset() {
        let mut editor = WizardEditorState::new(vec![]);
        editor.set_program(String::from("bash"));
        editor.set_command_type(QuickLaunchType::Ssh);
        assert_eq!(editor.command_type(), QuickLaunchType::Ssh);
        assert!(editor.custom().is_none());
        let ssh = editor.ssh().expect("ssh options should exist");
        assert_eq!(ssh.port(), SSH_DEFAULT_PORT.to_string());
    }
}
