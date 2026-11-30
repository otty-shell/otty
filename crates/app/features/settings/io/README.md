# otty-app-settings-io

The I/O of the settings: it reads and writes the saved settings in OTTY's
state database and turns the answers into the settings feature's intents.
It also runs Export and Import of the Settings dialog: it opens the
system's own save and open dialogs and writes or reads the export file,
which holds the settings, the launches and the pinned modes.

It is apart from `otty-app-settings` so that the feature itself stays free of
the database, the file dialogs and background work.
