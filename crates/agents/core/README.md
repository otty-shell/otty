# otty-agents

The generic agent logic of OTTY: how profiles, sessions, limits, tokens,
their money and accounts are found, added up and checked, with no agent
or provider named in its code. The agents and providers themselves are read
by the parts of plugins, which `otty-agents-plugins` calls through the
plugin process; this crate holds what those parts answer as the app shows
it (walking files, adding up tokens and their money, "format changed", the
registry), and the list prices the agent parts price the tokens at.
Unlike the `core` crates of the app's features, this crate reads the
agents' files.

It is a separate crate so that this knowledge stays apart from the window
and from the plugin engine: Agents core uses it and builds without
wasmtime. It must not depend on `iced`, on any crate under `crates/app/`,
on `otty-plugin-host` or on `otty-plugin-process`, and it reads no
environment variables itself: the app passes in what it read.
