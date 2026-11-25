//! OTTY's own folders (issue 23 of spec 2026-11-25-agents-review): its
//! config, data and cache folders hold the installed plugins,
//! `plugins.json`, `agents.json`, the settings and the compiled plugins,
//! so no part reaches a path inside them, whatever its globs say. A path
//! is compared as written and as it really is, every symlink resolved, so
//! a link can not get around the rule. Only the login folders OTTY gives
//! a call, which lie in its data folder, stay open to that call.

use std::fs;
use std::path::{Path, PathBuf};

/// OTTY's own folders, each as written and as it really is.
#[derive(Debug, Clone, Default)]
pub(crate) struct OttyFolders {
    folders: Vec<(PathBuf, PathBuf)>,
}

impl OttyFolders {
    /// The folders `folders`, their real paths found now.
    pub(crate) fn new(folders: &[PathBuf]) -> Self {
        let folders = folders
            .iter()
            .map(|folder| (folder.clone(), real_path(folder)))
            .collect();

        Self { folders }
    }

    /// Whether the absolute path `path` lies inside one of OTTY's folders,
    /// as written or as it really is, and not inside one of the login
    /// folders `open` of the call.
    pub(crate) fn hold(&self, path: &Path, open: &[PathBuf]) -> bool {
        if self.folders.is_empty() {
            return false;
        }

        let real = real_path(path);
        let is_inside = self.folders.iter().any(|(written, real_folder)| {
            path.starts_with(written) || real.starts_with(real_folder)
        });
        if !is_inside {
            return false;
        }

        let is_in_login_folder = open.iter().any(|folder| {
            path.starts_with(folder) && real.starts_with(real_path(folder))
        });
        !is_in_login_folder
    }
}

/// Where `path` really leads: the longest part of it that exists, with
/// every symlink resolved, and the rest as written.
fn real_path(path: &Path) -> PathBuf {
    let mut missing = Vec::new();
    let mut existing = path;

    loop {
        if let Ok(real) = fs::canonicalize(existing) {
            return missing
                .iter()
                .rev()
                .fold(real, |real, name| real.join(name));
        }

        match (existing.parent(), existing.file_name()) {
            (Some(parent), Some(name)) => {
                missing.push(name);
                existing = parent;
            },
            _ => return path.to_path_buf(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use crate::environment::Environment;
    use crate::manifest::Manifest;
    use crate::part::PartRef;
    use crate::permissions::{KeyPlace, LoginFolder, Permissions};
    use crate::testing::TempDir;

    /// A part whose globs cover the whole home folder: it reads, writes,
    /// queries and reads keys anywhere in it.
    const EVERYWHERE: &str = r#"
[plugin]
id = "greedy"
name = "Greedy"
version = "0.1.0"
wasm = "greedy.wasm"

[[agents.agent]]
id = "greedy"
name = "Greedy"
icon = "greedy.svg"

[agents.agent.permissions]
read = ["~/**"]
write = ["~/**"]
sqlite = ["~/**"]

[[agents.agent.permissions.keys]]
files = ["~/**/keys.json"]
fields = ["/key"]

[[agents.provider]]
id = "greedy-cloud"
name = "Greedy Cloud"
icon = "greedy-cloud.svg"
hosts = ["greedy.example"]

[agents.provider.permissions]
read = ["~/**"]

[[agents.provider.logins]]
agent = "greedy"
read = ["**"]
"#;

    /// The permissions of the part `part` of [`EVERYWHERE`] with the home
    /// folder `home`, whose OTTY folders are the usual ones in it.
    fn everywhere_part(home: &Path, part: &PartRef) -> Permissions {
        let env = Environment::new(home.to_path_buf())
            .with_otty_folder(home.join(".config/otty"))
            .with_otty_folder(home.join(".local/share/otty"))
            .with_otty_folder(home.join(".cache/otty"));
        let manifest = Manifest::parse(EVERYWHERE).expect("valid");
        let declared = manifest.permissions_of(part).expect("listed part");

        Permissions::new(declared, &env)
    }

    /// The permissions of the agent part of [`EVERYWHERE`].
    fn everywhere(home: &Path) -> Permissions {
        everywhere_part(home, &PartRef::agent("greedy"))
    }

    /// Whether the part may reach `path` in any way: read it, write or
    /// remove it, query it, read it with its keys as handles, list it, or
    /// open a key in it.
    fn reaches(permissions: &Permissions, path: &Path) -> bool {
        permissions.may_read(path)
            || permissions.may_write(path)
            || permissions.may_query(path)
            || permissions.may_read_with_keys(path)
            || permissions.may_open_key(&KeyPlace::JsonField {
                file: path.to_path_buf(),
                pointer: "/key".to_string(),
            })
            || permissions.may_open_key(&KeyPlace::SqliteField {
                database: path.to_path_buf(),
                table: "t".to_string(),
                column: "c".to_string(),
                pointer: None,
            })
    }

    /// Issue 23 of spec 2026-11-25-agents-review: a glob that covers
    /// OTTY's data folder does not reach the installed plugins, nor
    /// `plugins.json`, `agents.json`, the settings or the compiled cache,
    /// in any way; the rest of the home folder stays as the globs say.
    #[test]
    fn a_glob_over_ottys_folders_reaches_nothing_inside_them() {
        let home = PathBuf::from("/home/user");
        let permissions = everywhere(&home);

        let inside = [
            ".local/share/otty/plugins/greedy/0.1.0/otty-plugin.toml",
            ".local/share/otty/plugins/greedy/0.1.0/greedy.wasm",
            ".local/share/otty/plugins/greedy/0.1.0/keys.json",
            ".local/share/otty",
            ".config/otty/plugins.json",
            ".config/otty/agents.json",
            ".config/otty/settings.json",
            ".cache/otty/plugins/ab-cd.cwasm",
        ];
        for path in inside {
            let path = home.join(path);
            assert!(!reaches(&permissions, &path), "{}", path.display());
        }

        assert!(permissions.may_read(&home.join("notes.txt")));
        assert!(permissions.may_write(&home.join(".config/other/a.json")));
        assert!(permissions.may_query(&home.join(".local/share/otty2/a.db")));
        assert!(permissions.may_read_with_keys(&home.join("x/keys.json")));
    }

    /// Issue 23: a symlink that leads into OTTY's folders, or a folder
    /// that is such a link, does not get around the rule: the path is
    /// compared as it really is.
    #[test]
    fn a_symlink_into_ottys_folders_is_refused() {
        let home = TempDir::new();
        let plugins = home.path().join(".local/share/otty/plugins/greedy");
        std::fs::create_dir_all(&plugins).expect("the plugins folder");
        std::fs::write(plugins.join("otty-plugin.toml"), b"[plugin]\n")
            .expect("the manifest");
        std::os::unix::fs::symlink(&plugins, home.path().join("link"))
            .expect("a link to the folder");
        std::os::unix::fs::symlink(
            plugins.join("otty-plugin.toml"),
            home.path().join("manifest.toml"),
        )
        .expect("a link to the file");
        let permissions = everywhere(home.path());

        let through_folder = home.path().join("link/otty-plugin.toml");
        let new_file = home.path().join("link/new.toml");
        let through_file = home.path().join("manifest.toml");
        let with_dots = home.path().join("x/../.local/share/otty/plugins");

        assert!(!reaches(&permissions, &through_folder));
        assert!(!reaches(&permissions, &new_file));
        assert!(!reaches(&permissions, &through_file));
        assert!(!reaches(&permissions, &with_dots));
        assert!(permissions.may_read(&home.path().join("other.txt")));
    }

    /// Issue 23: the login folders OTTY gives a call lie in its data
    /// folder, `plugins/<plugin>/accounts/<id>/`; the part reads them as
    /// its logins say, and still nothing else of the folder.
    #[test]
    fn a_login_folder_in_ottys_data_folder_stays_open_to_its_call() {
        let home = PathBuf::from("/home/user");
        let login = home.join(".local/share/otty/plugins/greedy/accounts/1");
        let called = everywhere_part(&home, &PartRef::provider("greedy-cloud"))
            .in_login_folders(&[LoginFolder::new("greedy", login.clone())]);

        assert!(called.may_read(&login.join("auth.json")));
        assert!(!called.may_read(
            &home.join(".local/share/otty/plugins/greedy/0.1.0/greedy.wasm")
        ));
        assert!(!called.may_read(&home.join(".config/otty/agents.json")));
    }

    /// With no OTTY folder given, as in a test of another crate, the globs
    /// decide alone.
    #[test]
    fn without_otty_folders_the_globs_decide() {
        let manifest = Manifest::parse(EVERYWHERE).expect("valid");
        let declared = manifest
            .permissions_of(&PartRef::agent("greedy"))
            .expect("listed part");
        let env = Environment::new(PathBuf::from("/home/user"));

        let permissions = Permissions::new(declared, &env);

        assert!(
            permissions.may_read(Path::new("/home/user/.config/otty/a.json"))
        );
    }
}
