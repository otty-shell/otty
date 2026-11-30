//! The tree of saved launches: a row of `launch_node` for each folder and
//! launch, under its parent in its place among the siblings, and the
//! command of a launch in `launch_command` or `launch_ssh`. The root folder
//! is the one row with no parent. Arguments and variables are only ever
//! read and written whole, so they are JSON columns.

use std::collections::HashMap;

use otty_app_domain::exit_behavior::ExitBehavior;
use otty_app_domain::quick_launch::{
    CommandSpec, CustomCommand, EnvVar, QuickLaunch, SshCommand,
};
use otty_app_quick_launch::{
    QuickLaunchFile, QuickLaunchFolder, QuickLaunchNode,
};
use rusqlite::Connection;

use crate::error::{StateError, bad_row, json_column};

/// The table of the commands on this computer.
const COMMAND_TABLE: &str = "launch_command";
/// The table of the connections over SSH.
const SSH_TABLE: &str = "launch_ssh";

/// A row of `launch_node`.
struct NodeRow {
    id: i64,
    parent_id: Option<i64>,
    kind: String,
    title: String,
    expanded: bool,
}

/// The rows of the three tables, taken out as the tree is built.
struct Tree {
    /// The rows under each folder, in their places.
    children: HashMap<i64, Vec<NodeRow>>,
    /// The command of each launch on this computer, by node.
    commands: HashMap<i64, (CommandSpec, ExitBehavior)>,
    /// The command of each launch over SSH, by node.
    connections: HashMap<i64, (CommandSpec, ExitBehavior)>,
}

impl Tree {
    /// The folder of the row `row` with everything below it.
    fn folder_of(
        &mut self,
        row: NodeRow,
    ) -> Result<QuickLaunchFolder, StateError> {
        let children = self.children_of(row.id)?;

        Ok(QuickLaunchFolder::new(row.title, row.expanded, children))
    }

    /// The folders and launches under the node `id`, in their places.
    fn children_of(
        &mut self,
        id: i64,
    ) -> Result<Vec<QuickLaunchNode>, StateError> {
        let rows = self.children.remove(&id).unwrap_or_default();

        let mut nodes = Vec::with_capacity(rows.len());
        for row in rows {
            nodes.push(self.node_of(row)?);
        }

        Ok(nodes)
    }

    /// The folder or launch of the row `row`.
    fn node_of(&mut self, row: NodeRow) -> Result<QuickLaunchNode, StateError> {
        let command = match row.kind.as_str() {
            "folder" => {
                return Ok(QuickLaunchNode::Folder(self.folder_of(row)?));
            },
            "ssh" => self.connections.remove(&row.id),
            _ => self.commands.remove(&row.id),
        };

        let Some((spec, exit_behavior)) = command else {
            return Err(bad_row(
                "launch_node",
                format!(
                    "the {} launch {:?} has no command",
                    row.kind, row.title
                ),
            ));
        };
        let launch = QuickLaunch::new(row.title, spec, exit_behavior);
        Ok(QuickLaunchNode::Command(launch))
    }
}

/// The saved tree; an empty tree when none was saved.
pub(crate) fn read(
    connection: &Connection,
) -> Result<QuickLaunchFile, StateError> {
    let mut nodes = read_nodes(connection)?;
    let commands = read_commands(connection)?;
    let connections = read_connections(connection)?;

    let Some(root_at) = nodes.iter().position(|node| node.parent_id.is_none())
    else {
        return Ok(QuickLaunchFile::default());
    };
    let root = nodes.remove(root_at);
    let mut children = HashMap::<i64, Vec<NodeRow>>::new();
    for node in nodes {
        if let Some(parent_id) = node.parent_id {
            children.entry(parent_id).or_default().push(node);
        }
    }

    let mut tree = Tree {
        children,
        commands,
        connections,
    };
    let root = tree.folder_of(root)?;
    Ok(QuickLaunchFile::with_root(root))
}

/// Save `launches` in place of the saved tree.
pub(crate) fn write(
    connection: &Connection,
    launches: &QuickLaunchFile,
) -> Result<(), StateError> {
    let root = launches.root();

    // The commands and the folders below the root go with it.
    connection.execute("DELETE FROM launch_node", [])?;

    let root_id = insert_node(
        connection,
        None,
        0,
        "folder",
        root.title(),
        root.is_expanded(),
    )?;
    insert_children(connection, root_id, root.children())
}

/// Every row of `launch_node`, each folder's children in their places.
fn read_nodes(connection: &Connection) -> Result<Vec<NodeRow>, StateError> {
    let mut statement = connection.prepare(
        "SELECT id, parent_id, kind, title, expanded FROM launch_node
         ORDER BY parent_id, position",
    )?;

    let rows = statement
        .query_map([], |row| {
            Ok(NodeRow {
                id: row.get(0)?,
                parent_id: row.get(1)?,
                kind: row.get(2)?,
                title: row.get(3)?,
                expanded: row.get(4)?,
            })
        })?
        .collect::<Result<_, _>>()?;

    Ok(rows)
}

/// The commands on this computer, by node.
fn read_commands(
    connection: &Connection,
) -> Result<HashMap<i64, (CommandSpec, ExitBehavior)>, StateError> {
    let mut statement = connection.prepare(
        "SELECT node_id, program, args, env, working_directory, exit_behavior
         FROM launch_command",
    )?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, String>(5)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let mut commands = HashMap::with_capacity(rows.len());
    for (node_id, program, args, env, working_directory, exit_behavior) in rows
    {
        let env = json_column::<Vec<[String; 2]>>(COMMAND_TABLE, "env", &env)?
            .into_iter()
            .map(|[key, value]| EnvVar::new(key, value))
            .collect();
        let custom = CustomCommand::new(
            program,
            json_column(COMMAND_TABLE, "args", &args)?,
            env,
            working_directory,
        );

        let spec = CommandSpec::Custom { custom };
        let exit_behavior = exit_behavior_of(COMMAND_TABLE, &exit_behavior)?;
        commands.insert(node_id, (spec, exit_behavior));
    }

    Ok(commands)
}

/// The connections over SSH, by node.
fn read_connections(
    connection: &Connection,
) -> Result<HashMap<i64, (CommandSpec, ExitBehavior)>, StateError> {
    let mut statement = connection.prepare(
        "SELECT node_id, host, port, user, identity_file, extra_args, exit_behavior
         FROM launch_ssh",
    )?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, u16>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let mut connections = HashMap::with_capacity(rows.len());
    for (node_id, host, port, user, identity_file, extra_args, exit_behavior) in
        rows
    {
        let ssh = SshCommand::new(
            host,
            port,
            user,
            identity_file,
            json_column(SSH_TABLE, "extra_args", &extra_args)?,
        );

        let spec = CommandSpec::Ssh { ssh };
        let exit_behavior = exit_behavior_of(SSH_TABLE, &exit_behavior)?;
        connections.insert(node_id, (spec, exit_behavior));
    }

    Ok(connections)
}

/// Insert the folders and launches `children` of the node `parent_id`, in
/// their places, with everything below them.
fn insert_children(
    connection: &Connection,
    parent_id: i64,
    children: &[QuickLaunchNode],
) -> Result<(), StateError> {
    for (position, child) in (0_i64..).zip(children) {
        match child {
            QuickLaunchNode::Folder(folder) => {
                let id = insert_node(
                    connection,
                    Some(parent_id),
                    position,
                    "folder",
                    folder.title(),
                    folder.is_expanded(),
                )?;
                insert_children(connection, id, folder.children())?;
            },
            QuickLaunchNode::Command(launch) => {
                insert_launch(connection, parent_id, position, launch)?;
            },
        }
    }

    Ok(())
}

/// Insert the launch `launch` at `position` under the node `parent_id`.
fn insert_launch(
    connection: &Connection,
    parent_id: i64,
    position: i64,
    launch: &QuickLaunch,
) -> Result<(), StateError> {
    let exit_behavior = launch.exit_behavior().storage_name();

    match launch.spec() {
        CommandSpec::Ssh { ssh } => {
            let id = insert_node(
                connection,
                Some(parent_id),
                position,
                "ssh",
                launch.title(),
                false,
            )?;
            connection.execute(
                "INSERT INTO launch_ssh
                 (node_id, host, port, user, identity_file, extra_args, exit_behavior)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                (
                    id,
                    ssh.host(),
                    ssh.port(),
                    ssh.user(),
                    ssh.identity_file(),
                    serde_json::to_string(ssh.extra_args())?,
                    exit_behavior,
                ),
            )?;
        },
        CommandSpec::Custom { custom } => {
            let id = insert_node(
                connection,
                Some(parent_id),
                position,
                "command",
                launch.title(),
                false,
            )?;
            let env: Vec<[&str; 2]> = custom
                .env()
                .iter()
                .map(|variable| [variable.key(), variable.value()])
                .collect();
            connection.execute(
                "INSERT INTO launch_command
                 (node_id, program, args, env, working_directory, exit_behavior)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                (
                    id,
                    custom.program(),
                    serde_json::to_string(custom.args())?,
                    serde_json::to_string(&env)?,
                    custom.working_directory(),
                    exit_behavior,
                ),
            )?;
        },
    }

    Ok(())
}

/// Insert a row of `launch_node` and return its id.
fn insert_node(
    connection: &Connection,
    parent_id: Option<i64>,
    position: i64,
    kind: &str,
    title: &str,
    expanded: bool,
) -> Result<i64, StateError> {
    connection.execute(
        "INSERT INTO launch_node (parent_id, position, kind, title, expanded)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        (parent_id, position, kind, title, expanded),
    )?;

    Ok(connection.last_insert_rowid())
}

/// The behavior kept under `name` in a row of `table`.
fn exit_behavior_of(
    table: &'static str,
    name: &str,
) -> Result<ExitBehavior, StateError> {
    ExitBehavior::from_storage_name(name)
        .ok_or_else(|| bad_row(table, format!("{name:?} is no exit behavior")))
}

#[cfg(test)]
mod tests {
    use otty_app_testing::temp_dir::TempDir;

    use super::*;
    use crate::testing::{
        folder, json_of, launches_with, local_launch, ssh_launch, store_in,
    };

    #[test]
    fn a_saved_tree_is_read_back_the_same() {
        let temp = TempDir::new("state-launches");
        let store = store_in(&temp);
        let launches = launches_with(vec![
            local_launch("List", "ls"),
            folder(
                "Servers",
                true,
                vec![
                    ssh_launch("Laptop", 22, Some("alice")),
                    folder("Old", false, vec![ssh_launch("Box", 2222, None)]),
                ],
            ),
            folder("Empty", false, Vec::new()),
            local_launch("Top", "top"),
        ]);

        store
            .write_quick_launches(&launches)
            .expect("the tree is saved");
        let read = store.read_quick_launches().expect("the tree is read");

        assert_eq!(json_of(&read), json_of(&launches));
        assert_eq!(read.launch_count(), 4);
    }

    #[test]
    fn a_new_tree_replaces_the_saved_one() {
        let temp = TempDir::new("state-launches-replace");
        let store = store_in(&temp);
        store
            .write_quick_launches(&launches_with(vec![
                local_launch("List", "ls"),
                folder("Servers", true, vec![ssh_launch("Laptop", 22, None)]),
            ]))
            .expect("the first tree is saved");
        let second = launches_with(vec![local_launch("Top", "top")]);

        store
            .write_quick_launches(&second)
            .expect("the second tree is saved");

        let read = store.read_quick_launches().expect("the tree is read");
        let commands: i64 = store
            .connection()
            .query_row("SELECT count(*) FROM launch_ssh", [], |row| row.get(0))
            .expect("the rows are counted");
        assert_eq!(json_of(&read), json_of(&second));
        assert_eq!(commands, 0);
    }

    #[test]
    fn no_saved_tree_is_an_empty_tree() {
        let temp = TempDir::new("state-launches-missing");
        let store = store_in(&temp);

        let read = store.read_quick_launches().expect("the tree is read");

        assert_eq!(json_of(&read), json_of(&QuickLaunchFile::default()));
    }

    #[test]
    fn two_siblings_with_one_title_are_refused() {
        let temp = TempDir::new("state-launches-siblings");
        let store = store_in(&temp);
        let twins = launches_with(vec![
            local_launch("List", "ls"),
            local_launch("List", "exa"),
        ]);

        let failed = store.write_quick_launches(&twins);

        assert!(matches!(failed, Err(StateError::Sqlite(_))), "{failed:?}");
    }

    #[test]
    fn a_port_outside_the_ports_is_refused() {
        let temp = TempDir::new("state-launches-port");
        let store = store_in(&temp);
        let launches = launches_with(vec![ssh_launch("Server", 0, None)]);

        let failed = store.write_quick_launches(&launches);
        let raw = store.connection().execute(
            "INSERT INTO launch_ssh (node_id, host, port, exit_behavior)
             VALUES ((SELECT id FROM launch_node LIMIT 1), 'h', 70000, 'close')",
            [],
        );

        assert!(matches!(failed, Err(StateError::Sqlite(_))), "{failed:?}");
        assert!(raw.is_err(), "{raw:?}");
    }

    /// Review 5: arguments that are JSON but no list are a bad row of the
    /// table that keeps them.
    #[test]
    fn arguments_that_are_no_list_name_their_table() {
        let temp = TempDir::new("state-launches-bad-args");
        let store = store_in(&temp);
        store
            .write_quick_launches(&launches_with(vec![local_launch(
                "List", "ls",
            )]))
            .expect("the tree is saved");
        store
            .connection()
            .execute("UPDATE launch_command SET args = '\"-la\"'", [])
            .expect("the arguments are spoiled");

        let read = store.read_quick_launches();

        assert!(
            matches!(
                &read,
                Err(StateError::BadRow { table: "launch_command", detail })
                    if detail.starts_with("args: ")
            ),
            "{read:?}"
        );
    }
}
