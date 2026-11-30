# otty-app-modes-io

The I/O of the modes: it reads and writes the pinned modes in OTTY's state
database and turns the answers into the modes feature's intents.

It is apart from `otty-app-modes` so that the feature itself stays free of
the database and of background work.
