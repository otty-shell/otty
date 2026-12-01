use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use otty_app_domain::quick_launch::{CommandSpec, NodePath, QuickLaunch};
use otty_ui_kit::components::token_field::TokenList;
use otty_ui_term::settings::Settings;
use otty_ui_tree::TreeNode;
use serde::{Deserialize, Serialize};

use crate::constants::{IMPORTED_FOLDER, SSH_DEFAULT_PORT};
use crate::errors::{LaunchError, TitleError};

/// Quick launch command type selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickLaunchType {
    /// A program on this computer.
    Custom,
    /// A connection over SSH.
    Ssh,
}

/// The launches as they are saved: the tree of folders and launches under
/// its root folder. `otty-app-quick-launch-io` reads and writes it in OTTY's
/// state database; an empty tree is the default.
///
/// # Example
///
/// ```
/// use otty_app_quick_launch::QuickLaunchFile;
///
/// let file = QuickLaunchFile::default();
///
/// assert_eq!(file.launch_count(), 0);
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuickLaunchFile {
    pub(crate) root: QuickLaunchFolder,
}

impl Default for QuickLaunchFile {
    fn default() -> Self {
        Self {
            root: QuickLaunchFolder {
                title: String::from("Root"),
                expanded: true,
                children: Vec::new(),
            },
        }
    }
}

impl QuickLaunchFile {
    /// Return the root folder, which holds the whole tree.
    pub fn root(&self) -> &QuickLaunchFolder {
        &self.root
    }

    /// Number of launches in the whole tree; folders are not counted.
    pub fn launch_count(&self) -> usize {
        self.root.launch_count()
    }

    /// The saved tree under `root`, as a store outside this crate builds it
    /// again from what it kept.
    ///
    /// # Example
    ///
    /// ```
    /// use otty_app_quick_launch::{QuickLaunchFile, QuickLaunchFolder};
    ///
    /// let root = QuickLaunchFolder::new(String::from("Root"), true, Vec::new());
    /// let file = QuickLaunchFile::with_root(root);
    ///
    /// assert_eq!(file.root().title(), "Root");
    /// ```
    pub fn with_root(root: QuickLaunchFolder) -> Self {
        Self { root }
    }

    /// This tree with the launches of `imported`, the tree of an export
    /// file, in a new open folder at the end of the top: "Imported", or
    /// "Imported (2)", "Imported (3)"… when the name is taken. Nothing of
    /// this tree changes, and a file with no launches adds no folder
    /// (issue 09 of spec 2026-11-27-plugins-on-trust).
    ///
    /// # Example
    ///
    /// ```
    /// use otty_app_quick_launch::{
    ///     QuickLaunchFile, QuickLaunchFolder, QuickLaunchNode,
    /// };
    ///
    /// let servers = QuickLaunchFolder::new("servers".into(), false, Vec::new());
    /// let file = QuickLaunchFile::with_root(QuickLaunchFolder::new(
    ///     "Root".into(),
    ///     true,
    ///     vec![QuickLaunchNode::Folder(servers)],
    /// ));
    ///
    /// let tree = QuickLaunchFile::default()
    ///     .with_imported(&file)
    ///     .with_imported(&file);
    ///
    /// let titles: Vec<&str> = tree
    ///     .root()
    ///     .children()
    ///     .iter()
    ///     .filter_map(|node| match node {
    ///         QuickLaunchNode::Folder(folder) => Some(folder.title()),
    ///         _ => None,
    ///     })
    ///     .collect();
    /// assert_eq!(titles, ["Imported", "Imported (2)"]);
    /// ```
    pub fn with_imported(mut self, imported: &QuickLaunchFile) -> Self {
        if imported.root.children.is_empty() {
            return self;
        }

        let title = self.root.free_title(IMPORTED_FOLDER);
        let folder =
            QuickLaunchFolder::new(title, true, imported.root.children.clone());

        self.root.children.push(QuickLaunchNode::Folder(folder));
        self
    }

    /// The first name that two folders or launches of one folder share, at
    /// any depth, such as in an export file edited by hand; `None` when
    /// each name is unique in its folder, as a saved tree must be.
    ///
    /// # Example
    ///
    /// ```
    /// use otty_app_quick_launch::QuickLaunchFile;
    ///
    /// assert_eq!(QuickLaunchFile::default().clashing_title(), None);
    /// ```
    pub fn clashing_title(&self) -> Option<&str> {
        self.root.clashing_title()
    }

    /// The name of the first launch over SSH on port 0, at any depth, such
    /// as in an export file edited by hand; `None` when every port is from
    /// 1 up, as a saved tree must have.
    ///
    /// # Example
    ///
    /// ```
    /// use otty_app_quick_launch::QuickLaunchFile;
    ///
    /// assert_eq!(QuickLaunchFile::default().launch_on_port_zero(), None);
    /// ```
    pub fn launch_on_port_zero(&self) -> Option<&str> {
        self.root.launch_on_port_zero()
    }

    /// Return a node by path.
    pub(crate) fn node(&self, path: &[String]) -> Option<&QuickLaunchNode> {
        let mut current = &self.root.children;
        let mut result: Option<&QuickLaunchNode> = None;

        for segment in path {
            result = current.iter().find(|n| n.title() == segment);
            match result {
                Some(QuickLaunchNode::Folder(f)) => current = &f.children,
                Some(QuickLaunchNode::Command(_)) => {},
                None => return None,
            }
        }

        result
    }

    /// Return a mutable node by path.
    pub(crate) fn node_mut(
        &mut self,
        path: &[String],
    ) -> Option<&mut QuickLaunchNode> {
        let mut current = &mut self.root.children;

        for (i, segment) in path.iter().enumerate() {
            let idx = current.iter().position(|n| n.title() == segment)?;
            if i == path.len() - 1 {
                return current.get_mut(idx);
            }
            match &mut current[idx] {
                QuickLaunchNode::Folder(f) => current = &mut f.children,
                QuickLaunchNode::Command(_) => return None,
            }
        }

        None
    }

    /// Return a folder by path.
    pub(crate) fn folder(&self, path: &[String]) -> Option<&QuickLaunchFolder> {
        if path.is_empty() {
            return Some(&self.root);
        }
        match self.node(path)? {
            QuickLaunchNode::Folder(f) => Some(f),
            QuickLaunchNode::Command(_) => None,
        }
    }

    /// Return a mutable folder by path.
    pub(crate) fn folder_mut(
        &mut self,
        path: &[String],
    ) -> Option<&mut QuickLaunchFolder> {
        if path.is_empty() {
            return Some(&mut self.root);
        }
        match self.node_mut(path)? {
            QuickLaunchNode::Folder(f) => Some(f),
            QuickLaunchNode::Command(_) => None,
        }
    }

    /// Return parent folder for a node path.
    pub(crate) fn parent_folder_mut(
        &mut self,
        path: &[String],
    ) -> Option<&mut QuickLaunchFolder> {
        if path.is_empty() {
            return None;
        }
        let parent = &path[..path.len() - 1];
        self.folder_mut(parent)
    }

    /// Every launch in the tree, folders left out, in tree order (a
    /// folder's launches come where the folder is).
    pub(crate) fn launches(&self) -> Vec<LaunchSummary<'_>> {
        let mut launches = Vec::new();

        collect_launches(&self.root, &[], &mut launches);

        launches
    }

    /// The launches directly at the top of the tree, folders and what is
    /// inside them left out, in tree order.
    pub(crate) fn top_level_launches(&self) -> Vec<LaunchSummary<'_>> {
        self.root
            .children()
            .iter()
            .filter_map(|node| match node {
                QuickLaunchNode::Command(command) => Some(LaunchSummary::new(
                    command,
                    vec![command.title().to_string()],
                )),
                QuickLaunchNode::Folder(_) => None,
            })
            .collect()
    }
}

/// One saved launch as the lists outside the tree show it, such as the
/// command palette and the New session menu: where it is in the tree, its
/// title and whether it connects over SSH.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchSummary<'a> {
    /// Path in the tree: the folder titles, then the launch title.
    path: NodePath,
    title: &'a str,
    /// The launch connects over SSH.
    is_ssh: bool,
}

impl<'a> LaunchSummary<'a> {
    /// Path in the tree: the folder titles, then the launch title. It is
    /// what [`crate::QuickLaunchIntent::LaunchNode`] runs.
    pub fn path(&self) -> &[String] {
        &self.path
    }

    /// Title of the launch.
    pub fn title(&self) -> &'a str {
        self.title
    }

    /// Whether the launch connects over SSH.
    pub fn is_ssh(&self) -> bool {
        self.is_ssh
    }

    /// Give up the summary for its path, to run the launch.
    pub fn into_path(self) -> NodePath {
        self.path
    }

    /// The summary of `command`, which sits at `path` in the tree.
    fn new(command: &'a QuickLaunch, path: NodePath) -> Self {
        Self {
            path,
            title: command.title(),
            is_ssh: command.is_ssh(),
        }
    }
}

/// A folder in the quick launch tree.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuickLaunchFolder {
    pub(crate) title: String,
    pub(crate) expanded: bool,
    pub(crate) children: Vec<QuickLaunchNode>,
}

impl QuickLaunchFolder {
    /// Title of the folder, unique among its siblings.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Whether the tree shows what is inside the folder.
    pub fn is_expanded(&self) -> bool {
        self.expanded
    }

    /// The folders and launches inside the folder, in tree order.
    pub fn children(&self) -> &[QuickLaunchNode] {
        &self.children
    }

    /// A folder named `title` holding `children`, open in the tree when
    /// `expanded`.
    pub fn new(
        title: String,
        expanded: bool,
        children: Vec<QuickLaunchNode>,
    ) -> Self {
        Self {
            title,
            expanded,
            children,
        }
    }

    /// Number of launches in this folder and all folders below it.
    pub(crate) fn launch_count(&self) -> usize {
        self.children
            .iter()
            .map(|node| match node {
                QuickLaunchNode::Folder(folder) => folder.launch_count(),
                QuickLaunchNode::Command(_) => 1,
            })
            .sum()
    }

    /// The first name two children of this folder share, or that two
    /// children of a folder below it share.
    fn clashing_title(&self) -> Option<&str> {
        for (index, child) in self.children.iter().enumerate() {
            let title = child.title();
            let earlier = &self.children[..index];
            if earlier.iter().any(|node| node.title() == title) {
                return Some(title);
            }
        }

        self.children.iter().find_map(|child| match child {
            QuickLaunchNode::Folder(folder) => folder.clashing_title(),
            QuickLaunchNode::Command(_) => None,
        })
    }

    /// The name of the first launch over SSH on port 0 in this folder or a
    /// folder below it.
    fn launch_on_port_zero(&self) -> Option<&str> {
        self.children.iter().find_map(|child| match child {
            QuickLaunchNode::Folder(folder) => folder.launch_on_port_zero(),
            QuickLaunchNode::Command(launch) => match launch.spec() {
                CommandSpec::Ssh { ssh } if ssh.port() == 0 => {
                    Some(launch.title())
                },
                _ => None,
            },
        })
    }

    /// Return whether a child with the given title exists.
    pub(crate) fn contains_title(&self, title: &str) -> bool {
        self.children.iter().any(|n| n.title() == title)
    }

    /// The first title no child of this folder has: `base`, or
    /// `"<base> (2)"`, `"<base> (3)"` and up when it is taken, as for the
    /// folder of an import or the copy of a duplicated launch.
    pub(crate) fn free_title(&self, base: &str) -> String {
        if !self.contains_title(base) {
            return String::from(base);
        }

        let mut number = 2;
        loop {
            let title = format!("{base} ({number})");
            if !self.contains_title(&title) {
                return title;
            }
            number += 1;
        }
    }

    /// Validate and normalize a title within this folder.
    ///
    /// Returns an error if the title is empty or duplicates an existing
    /// sibling (ignoring `exclude` which is the current title during rename).
    pub(crate) fn normalize_title(
        &self,
        raw: &str,
        exclude: Option<&str>,
    ) -> Result<String, TitleError> {
        let trimmed = raw.trim().to_string();
        if trimmed.is_empty() {
            return Err(TitleError::TitleEmpty);
        }
        let is_duplicate = self.children.iter().any(|n| {
            let title = n.title();
            title == trimmed && exclude.is_none_or(|excluded| title != excluded)
        });
        if is_duplicate {
            return Err(TitleError::TitleDuplicate);
        }
        Ok(trimmed)
    }

    /// Remove a child by title, returning the removed node.
    pub(crate) fn remove_child(
        &mut self,
        title: &str,
    ) -> Option<QuickLaunchNode> {
        let idx = self.children.iter().position(|n| n.title() == title)?;
        Some(self.children.remove(idx))
    }
}

/// A node in the quick launch tree (folder or command).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum QuickLaunchNode {
    /// A folder of more folders and launches.
    Folder(QuickLaunchFolder),
    /// A saved launch.
    Command(QuickLaunch),
}

impl TreeNode for QuickLaunchNode {
    fn title(&self) -> &str {
        QuickLaunchNode::title(self)
    }

    fn children(&self) -> Option<&[Self]> {
        match self {
            QuickLaunchNode::Folder(folder) => Some(folder.children()),
            QuickLaunchNode::Command(_) => None,
        }
    }

    fn expanded(&self) -> bool {
        match self {
            QuickLaunchNode::Folder(folder) => folder.is_expanded(),
            QuickLaunchNode::Command(_) => false,
        }
    }

    fn is_folder(&self) -> bool {
        matches!(self, QuickLaunchNode::Folder(_))
    }
}

impl QuickLaunchNode {
    /// Return the title of this node.
    pub(crate) fn title(&self) -> &str {
        match self {
            Self::Folder(f) => &f.title,
            Self::Command(c) => c.title(),
        }
    }

    /// Give this node a new title.
    pub(crate) fn rename(&mut self, title: String) {
        match self {
            Self::Folder(f) => f.title = title,
            Self::Command(c) => c.rename(title),
        }
    }
}

/// In-flight launch tracking info.
#[derive(Debug, Clone)]
pub(crate) struct LaunchInfo {
    pub(crate) id: u64,
    pub(crate) launch_ticks: u64,
    pub(crate) is_indicator_highlighted: bool,
    pub(crate) cancel: Arc<AtomicBool>,
}

/// Secret an SSH launch needs from the user before it can log in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SshSecretKind {
    /// Passphrase that unlocks the private key file.
    KeyPassphrase,
    /// Password of the remote account.
    Password,
}

/// Request to ask the user for an SSH secret.
///
/// # Example
///
/// ```
/// use otty_app_quick_launch::{SshSecretKind, SshSecretRequest};
///
/// let request = SshSecretRequest::new(
///     SshSecretKind::Password,
///     String::from("alice@example.com:22"),
///     false,
/// );
///
/// assert_eq!(request.target(), "alice@example.com:22");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshSecretRequest {
    kind: SshSecretKind,
    target: String,
    is_retry: bool,
}

impl SshSecretRequest {
    /// Kind of secret to ask for.
    pub fn kind(&self) -> SshSecretKind {
        self.kind
    }

    /// What the secret unlocks: the key path or `user@host:port`.
    pub fn target(&self) -> &str {
        &self.target
    }

    /// Whether the previous secret was wrong.
    pub fn is_retry(&self) -> bool {
        self.is_retry
    }

    /// Ask for a secret of `kind` that unlocks `target`; `is_retry` says
    /// the previous one was wrong.
    pub fn new(kind: SshSecretKind, target: String, is_retry: bool) -> Self {
        Self {
            kind,
            target,
            is_retry,
        }
    }
}

/// What the check before a launch found, as the binary reports it back:
/// the launch is ready, failed, needs an SSH secret, or was killed.
#[derive(Debug, Clone)]
pub enum QuickLaunchSetupOutcome {
    /// The launch can run: its terminal settings are built.
    Prepared {
        /// Place of the launch in the tree.
        path: NodePath,
        /// Id of the run, from the request.
        launch_id: u64,
        /// The launch that runs.
        command: Box<QuickLaunch>,
        /// Settings of the terminal that runs it, with its session.
        settings: Box<Settings>,
    },
    /// The launch can not run.
    Failed {
        /// Place of the launch in the tree.
        path: NodePath,
        /// Id of the run, from the request.
        launch_id: u64,
        /// The launch that failed.
        command: Box<QuickLaunch>,
        /// Why; its text is built when it is told.
        error: LaunchError,
    },
    /// The SSH launch must be retried with a secret typed by the user.
    SecretRequired {
        /// Place of the launch in the tree.
        path: NodePath,
        /// Id of the run, from the request.
        launch_id: u64,
        /// The launch that asks.
        command: Box<QuickLaunch>,
        /// What to ask for.
        request: SshSecretRequest,
    },
    /// The launch was killed before it was ready.
    Canceled {
        /// Place of the launch in the tree.
        path: NodePath,
        /// Id of the run, from the request.
        launch_id: u64,
    },
}

/// Target for a wizard save operation.
#[derive(Debug, Clone)]
pub(crate) enum QuickLaunchWizardSaveTarget {
    Create { parent_path: NodePath },
    Edit { path: NodePath },
}

/// Request to save a wizard form result.
#[derive(Debug, Clone)]
pub(crate) struct QuickLaunchWizardSaveRequest {
    pub(crate) tab_id: u64,
    pub(crate) target: QuickLaunchWizardSaveTarget,
    pub(crate) command: QuickLaunch,
}

/// Target for a context menu.
#[derive(Debug, Default, Clone)]
pub(crate) enum ContextMenuTarget {
    #[default]
    Background,
    Folder(NodePath),
    Command(NodePath),
}

/// Actions available in the context menu.
#[derive(Debug, Clone)]
pub enum ContextMenuAction {
    /// Open the saved launch in the launch editor.
    Edit,
    /// Rename the launch or folder in the tree.
    Rename,
    /// Copy the launch next to it.
    Duplicate,
    /// Remove the launch.
    Remove,
    /// Delete the folder with what is in it.
    Delete,
    /// Name a new folder.
    CreateFolder,
    /// Open the launch editor for a new launch.
    CreateCommand,
    /// Stop a launch that is being prepared.
    Kill,
}

/// Kind of inline edit operation.
#[derive(Debug, Clone)]
pub(crate) enum InlineEditKind {
    CreateFolder { parent_path: NodePath },
    Rename { path: NodePath },
}

/// Drop target for a drag operation.
#[derive(Debug, Clone)]
pub(crate) enum DropTarget {
    Root,
    Folder(NodePath),
}

/// Editor mode.
#[derive(Debug, Clone)]
pub(crate) enum WizardMode {
    Create { parent_path: NodePath },
    Edit { path: NodePath },
}

/// Local command editor options.
#[derive(Debug, Clone, Default)]
pub(crate) struct CommandLaunchOptions {
    program: String,
    args: TokenList,
    env: Vec<(String, String)>,
    working_directory: String,
}

impl CommandLaunchOptions {
    pub(crate) fn program(&self) -> &str {
        &self.program
    }

    pub(crate) fn args(&self) -> &[String] {
        self.args.tokens()
    }

    /// Arguments together with the text typed for the next one.
    pub(crate) fn args_list(&self) -> &TokenList {
        &self.args
    }

    pub(crate) fn env(&self) -> &[(String, String)] {
        &self.env
    }

    pub(crate) fn working_directory(&self) -> &str {
        &self.working_directory
    }

    pub(crate) fn set_program(&mut self, value: String) {
        self.program = value;
    }

    pub(crate) fn set_working_directory(&mut self, value: String) {
        self.working_directory = value;
    }

    pub(crate) fn set_args(&mut self, value: Vec<String>) {
        self.args = TokenList::new(value);
    }

    pub(crate) fn set_envs(&mut self, value: Vec<(String, String)>) {
        self.env = value;
    }

    pub(crate) fn set_arg_input(&mut self, value: String) {
        self.args.set_input(value);
    }

    pub(crate) fn submit_arg(&mut self) {
        self.args.submit();
    }

    pub(crate) fn backspace_arg(&mut self) {
        self.args.backspace();
    }

    pub(crate) fn remove_arg(&mut self, index: usize) {
        self.args.remove(index);
    }

    pub(crate) fn add_env(&mut self) {
        self.env.push((String::new(), String::new()));
    }

    pub(crate) fn remove_env(&mut self, index: usize) {
        if index < self.env.len() {
            self.env.remove(index);
        }
    }

    pub(crate) fn update_env_key(&mut self, index: usize, value: String) {
        if let Some(pair) = self.env.get_mut(index) {
            pair.0 = value;
        }
    }

    pub(crate) fn update_env_value(&mut self, index: usize, value: String) {
        if let Some(pair) = self.env.get_mut(index) {
            pair.1 = value;
        }
    }
}

/// SSH command editor options.
#[derive(Debug, Clone)]
pub(crate) struct SshLaunchOptions {
    host: String,
    port: String,
    user: String,
    identity_file: String,
    extra_args: TokenList,
}

impl Default for SshLaunchOptions {
    fn default() -> Self {
        Self {
            host: String::new(),
            port: SSH_DEFAULT_PORT.to_string(),
            user: String::new(),
            identity_file: String::new(),
            extra_args: TokenList::default(),
        }
    }
}

impl SshLaunchOptions {
    pub(crate) fn host(&self) -> &str {
        &self.host
    }

    pub(crate) fn port(&self) -> &str {
        &self.port
    }

    pub(crate) fn user(&self) -> &str {
        &self.user
    }

    pub(crate) fn identity_file(&self) -> &str {
        &self.identity_file
    }

    pub(crate) fn extra_args(&self) -> &[String] {
        self.extra_args.tokens()
    }

    /// Extra arguments together with the text typed for the next one.
    pub(crate) fn extra_args_list(&self) -> &TokenList {
        &self.extra_args
    }

    pub(crate) fn set_host(&mut self, value: String) {
        self.host = value;
    }

    pub(crate) fn set_port(&mut self, value: String) {
        self.port = value;
    }

    pub(crate) fn set_user(&mut self, value: String) {
        self.user = value;
    }

    pub(crate) fn set_identity_file(&mut self, value: String) {
        self.identity_file = value;
    }

    pub(crate) fn set_extra_args(&mut self, value: Vec<String>) {
        self.extra_args = TokenList::new(value);
    }

    pub(crate) fn set_extra_arg_input(&mut self, value: String) {
        self.extra_args.set_input(value);
    }

    pub(crate) fn submit_extra_arg(&mut self) {
        self.extra_args.submit();
    }

    pub(crate) fn backspace_extra_arg(&mut self) {
        self.extra_args.backspace();
    }

    pub(crate) fn remove_extra_arg(&mut self, index: usize) {
        self.extra_args.remove(index);
    }
}

/// Wizard editor options variant.
#[derive(Debug, Clone)]
pub(crate) enum WizardOptions {
    Custom(CommandLaunchOptions),
    Ssh(SshLaunchOptions),
}

impl WizardOptions {
    pub(crate) fn command_type(&self) -> QuickLaunchType {
        match self {
            Self::Custom(_) => QuickLaunchType::Custom,
            Self::Ssh(_) => QuickLaunchType::Ssh,
        }
    }
}

/// Add the launches of `folder` (at tree path `folder_path`) and of every
/// folder below it to `launches`, in tree order.
fn collect_launches<'a>(
    folder: &'a QuickLaunchFolder,
    folder_path: &[String],
    launches: &mut Vec<LaunchSummary<'a>>,
) {
    for node in folder.children() {
        let mut path = folder_path.to_vec();
        path.push(node.title().to_string());

        match node {
            QuickLaunchNode::Folder(child) => {
                collect_launches(child, &path, launches);
            },
            QuickLaunchNode::Command(command) => {
                launches.push(LaunchSummary::new(command, path));
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use otty_app_domain::exit_behavior::ExitBehavior;
    use otty_app_domain::quick_launch::{
        CommandSpec, CustomCommand, SshCommand,
    };

    use super::*;

    fn local_command(title: &str) -> QuickLaunchNode {
        QuickLaunchNode::Command(QuickLaunch::new(
            String::from(title),
            CommandSpec::Custom {
                custom: CustomCommand::new(
                    String::from("bash"),
                    Vec::new(),
                    Vec::new(),
                    None,
                ),
            },
            ExitBehavior::Close,
        ))
    }

    fn ssh_command(title: &str) -> QuickLaunchNode {
        QuickLaunchNode::Command(QuickLaunch::new(
            String::from(title),
            CommandSpec::Ssh {
                ssh: SshCommand::new(
                    String::from("example.com"),
                    22,
                    None,
                    None,
                    Vec::new(),
                ),
            },
            ExitBehavior::Close,
        ))
    }

    #[test]
    fn given_nested_folders_when_counting_launches_then_folders_are_not_counted()
     {
        let mut file = QuickLaunchFile::default();
        file.root.children = vec![
            local_command("shell"),
            QuickLaunchNode::Folder(QuickLaunchFolder {
                title: String::from("Servers"),
                expanded: false,
                children: vec![
                    ssh_command("prod"),
                    QuickLaunchNode::Folder(QuickLaunchFolder {
                        title: String::from("Empty"),
                        expanded: true,
                        children: Vec::new(),
                    }),
                    local_command("logs"),
                ],
            }),
        ];

        assert_eq!(file.launch_count(), 3);
    }

    fn folder(title: &str, children: Vec<QuickLaunchNode>) -> QuickLaunchNode {
        QuickLaunchNode::Folder(QuickLaunchFolder {
            title: String::from(title),
            expanded: false,
            children,
        })
    }

    fn path(segments: &[&str]) -> NodePath {
        segments
            .iter()
            .map(|segment| String::from(*segment))
            .collect()
    }

    #[test]
    fn launches_walk_the_tree_in_order_and_skip_folders() {
        let mut data = QuickLaunchFile::default();
        data.root.children = vec![
            local_command("htop"),
            folder(
                "servers",
                vec![
                    ssh_command("laptop"),
                    folder("prod", vec![ssh_command("storage")]),
                ],
            ),
            folder("empty", Vec::new()),
            local_command("logs"),
        ];

        let launches = data.launches();

        assert_eq!(
            launches,
            vec![
                LaunchSummary {
                    path: path(&["htop"]),
                    title: "htop",
                    is_ssh: false,
                },
                LaunchSummary {
                    path: path(&["servers", "laptop"]),
                    title: "laptop",
                    is_ssh: true,
                },
                LaunchSummary {
                    path: path(&["servers", "prod", "storage"]),
                    title: "storage",
                    is_ssh: true,
                },
                LaunchSummary {
                    path: path(&["logs"]),
                    title: "logs",
                    is_ssh: false,
                },
            ]
        );
    }

    #[test]
    fn top_level_launches_leave_out_folders_and_what_is_inside_them() {
        let mut data = QuickLaunchFile::default();
        data.root.children = vec![
            local_command("htop"),
            folder("servers", vec![ssh_command("laptop")]),
            ssh_command("router"),
        ];

        let launches = data.top_level_launches();

        assert_eq!(
            launches,
            vec![
                LaunchSummary {
                    path: path(&["htop"]),
                    title: "htop",
                    is_ssh: false,
                },
                LaunchSummary {
                    path: path(&["router"]),
                    title: "router",
                    is_ssh: true,
                },
            ]
        );
    }

    #[test]
    fn given_empty_file_when_counting_launches_then_count_is_zero() {
        assert_eq!(QuickLaunchFile::default().launch_count(), 0);
    }

    #[test]
    fn given_empty_title_when_normalizing_then_error_is_returned() {
        let folder = QuickLaunchFolder {
            title: String::from("Root"),
            expanded: true,
            children: Vec::new(),
        };
        assert!(folder.normalize_title("  ", None).is_err());
    }

    #[test]
    fn given_duplicate_title_when_normalizing_then_error_is_returned() {
        let folder = QuickLaunchFolder {
            title: String::from("Root"),
            expanded: true,
            children: vec![QuickLaunchNode::Command(QuickLaunch::new(
                String::from("Run"),
                CommandSpec::Custom {
                    custom: CustomCommand::new(
                        String::from("bash"),
                        Vec::new(),
                        Vec::new(),
                        None,
                    ),
                },
                ExitBehavior::Close,
            ))],
        };
        assert!(folder.normalize_title("Run", None).is_err());
    }

    #[test]
    fn given_rename_same_title_when_normalizing_then_title_is_accepted() {
        let folder = QuickLaunchFolder {
            title: String::from("Root"),
            expanded: true,
            children: vec![QuickLaunchNode::Command(QuickLaunch::new(
                String::from("Run"),
                CommandSpec::Custom {
                    custom: CustomCommand::new(
                        String::from("bash"),
                        Vec::new(),
                        Vec::new(),
                        None,
                    ),
                },
                ExitBehavior::Close,
            ))],
        };
        assert!(folder.normalize_title("Run", Some("Run")).is_ok());
    }

    #[test]
    fn given_valid_json_when_deserialized_then_structure_is_correct() {
        let json = serde_json::json!({
            "root": {
                "title": "Root",
                "expanded": true,
                "children": [
                    {
                        "kind": "Command",
                        "title": "Run",
                        "spec": {
                            "type": "Custom",
                            "custom": {
                                "program": "bash",
                                "args": [],
                                "env": [],
                                "working_directory": null
                            }
                        }
                    }
                ]
            }
        });

        let data: QuickLaunchFile =
            serde_json::from_value(json).expect("should deserialize");
        assert_eq!(data.root.children.len(), 1);
        assert_eq!(data.root.children[0].title(), "Run");
    }

    #[test]
    fn given_quick_launch_file_when_serialized_then_round_trips() {
        let data = QuickLaunchFile {
            root: QuickLaunchFolder {
                title: String::from("Root"),
                expanded: true,
                children: vec![local_command("Run")],
            },
        };
        let json = serde_json::to_string(&data).expect("should serialize");
        let parsed: QuickLaunchFile =
            serde_json::from_str(&json).expect("should deserialize");
        assert_eq!(parsed.root.children.len(), 1);
    }

    /// The titles at the top of `file`, in tree order.
    fn top_titles(file: &QuickLaunchFile) -> Vec<&str> {
        file.root
            .children
            .iter()
            .map(QuickLaunchNode::title)
            .collect()
    }

    /// Issue 09 of spec 2026-11-27-plugins-on-trust: the launches of an
    /// import go in a new open folder "Imported" at the end of the top;
    /// the user's own launches stay as they are.
    #[test]
    fn imported_launches_go_in_a_folder_imported_beside_the_own_ones() {
        let mut own = QuickLaunchFile::default();
        own.root.children = vec![local_command("htop")];
        let mut file = QuickLaunchFile::default();
        file.root.children =
            vec![ssh_command("router"), folder("servers", Vec::new())];

        let tree = own.with_imported(&file);

        assert_eq!(top_titles(&tree), ["htop", "Imported"]);
        let Some(QuickLaunchNode::Folder(imported)) = tree.root.children.last()
        else {
            panic!("the import should be a folder");
        };
        assert!(imported.is_expanded());
        let titles: Vec<&str> = imported
            .children
            .iter()
            .map(QuickLaunchNode::title)
            .collect();
        assert_eq!(titles, ["router", "servers"]);
    }

    /// A second import gets "Imported (2)", a third "Imported (3)".
    #[test]
    fn a_later_import_gets_the_next_free_name() {
        let mut file = QuickLaunchFile::default();
        file.root.children = vec![local_command("htop")];

        let tree = QuickLaunchFile::default()
            .with_imported(&file)
            .with_imported(&file)
            .with_imported(&file);

        assert_eq!(
            top_titles(&tree),
            ["Imported", "Imported (2)", "Imported (3)"]
        );
    }

    /// A launch of the user's own named "Imported" keeps its name.
    #[test]
    fn an_own_launch_named_imported_keeps_its_name() {
        let mut own = QuickLaunchFile::default();
        own.root.children = vec![local_command("Imported")];
        let mut file = QuickLaunchFile::default();
        file.root.children = vec![local_command("htop")];

        let tree = own.with_imported(&file);

        assert_eq!(top_titles(&tree), ["Imported", "Imported (2)"]);
    }

    /// A file with no launches adds no empty folder.
    #[test]
    fn a_file_with_no_launches_adds_nothing() {
        let mut own = QuickLaunchFile::default();
        own.root.children = vec![local_command("htop")];

        let tree = own.with_imported(&QuickLaunchFile::default());

        assert_eq!(top_titles(&tree), ["htop"]);
    }

    /// Review 5: a tree, such as the one of an export file edited by hand,
    /// with two nodes of one name in one folder, at any depth, names it;
    /// the same name in two folders is no clash.
    #[test]
    fn a_name_used_twice_in_one_folder_is_a_clash() {
        let mut fine = QuickLaunchFile::default();
        fine.root.children = vec![
            local_command("htop"),
            folder("servers", vec![local_command("htop")]),
        ];
        let mut deep = QuickLaunchFile::default();
        deep.root.children = vec![folder(
            "servers",
            vec![ssh_command("router"), folder("router", Vec::new())],
        )];

        assert_eq!(fine.clashing_title(), None);
        assert_eq!(deep.clashing_title(), Some("router"));
    }

    /// Review 5: the first free title of a folder is the base itself, or
    /// the base with the first number from 2 that no child has.
    #[test]
    fn the_first_free_title_numbers_from_two() {
        let empty =
            QuickLaunchFolder::new(String::from("servers"), true, Vec::new());
        let taken = QuickLaunchFolder::new(
            String::from("servers"),
            true,
            vec![local_command("htop"), local_command("htop (2)")],
        );

        assert_eq!(empty.free_title("htop"), "htop");
        assert_eq!(taken.free_title("htop"), "htop (3)");
        assert_eq!(taken.free_title("top"), "top");
    }
}
