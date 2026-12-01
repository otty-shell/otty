# otty-app-plugins

Plugins mode of the OTTY app without I/O: the installed plugins in the
left panel with a search by name, and in the main area the page of the
selected plugin with a switch for each part and its health. It adds
plugins from the catalog of the registry, which it asks for each time
the mode opens, or from a local folder, shows why the catalog yanked or blocked an
installed version, shows the install dialog with each part and the warning
that a plugin gets full access to the computer, and runs the daily
update check, whose updates install on their own. Settings and the links and needs of Agents mode open it.

It fills the left panel, the main area and the mode overlays. It must not
touch the network or the disk itself: `otty-app-plugins-io` installs,
updates and removes plugins. It must not depend on the agents feature or
`otty-agents`: it lists the parts of any domain.
