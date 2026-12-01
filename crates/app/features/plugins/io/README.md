# otty-app-plugins-io

The I/O of Plugins mode: it opens the installed plugins, whose records OTTY
keeps in its state database with the last catalog of the registry it read,
reads the catalog again, finds, installs, updates, reloads and removes
plugins through `otty-plugin-releases` on a thread of its own, and turns the
answers into the mode's intents. It also opens the repository of a plugin
in the browser through `otty-app-browser`. It keeps the logs and the
health of the running plugins and of the plugin process, which change in
the background, and sends the mode plain snapshots of them. OTTY installs
no plugin by itself.

It is apart from `otty-app-plugins` so that the mode itself never touches
the network or the disk.
