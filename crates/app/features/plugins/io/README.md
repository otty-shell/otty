# otty-app-plugins-io

The I/O of Plugins mode: it opens the installed plugins in
`plugins.json`, finds, installs, updates, reloads and removes plugins
through `otty-plugin-releases` on a thread of its own, and turns the
answers into the mode's intents. It also opens the repository of a plugin
in the browser through `otty-app-browser`. OTTY installs no plugin by itself.

It is apart from `otty-app-plugins` so that the mode itself never touches
the network or the disk.
