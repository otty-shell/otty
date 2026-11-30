# otty-app-settings-io

The I/O of the settings: it reads and writes the saved settings in OTTY's
state database and turns the answers into the settings feature's intents.

It is apart from `otty-app-settings` so that the feature itself stays free of
the database and of background work.
