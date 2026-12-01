# otty-app-state

Everything the OTTY app remembers lives in one SQLite database,
`state.db` in the app's data folder: the settings, the saved launches, the
pinned modes, the installed plugins, what Agents mode keeps about profiles
and accounts, and the list prices. This crate owns that file: it opens it,
brings its schema up to date, and reads and writes each group of tables in
one transaction. The features keep their own plain values; the store turns
them into rows and back, and no SQL leaves the crate. It also makes the file
of Export and Import, with the settings, the launches and the pinned modes,
and saves an import in one transaction.

It is one crate and not SQL in each io crate because the tables link across
features (an account belongs to an installed plugin) and the owner wants one
interface to OTTY's state. Only the io crates of the features and the binary
may depend on it.
