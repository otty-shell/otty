# otty-app-quick-launch-io

The I/O of quick launch: it reads and writes the saved launches in OTTY's
state database, checks a launch before it runs (programs, folders, key
files, the SSH login), and turns the answers into the quick launch feature's
intents.

It is apart from `otty-app-quick-launch` so that the feature itself stays
free of disk and program access.
