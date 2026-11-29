# otty-agents-plugins

The agent and provider parts of OTTY plugins as the agents and providers
of `otty-agents`: it calls the parts through the plugin process, turns
what they answer into the types of `otty-agents`, and gives them OTTY's
list prices. The reads of accounts, usage, bills and OTTY's own logins go
through it.

It is a separate crate so that `otty-agents` and Agents core, which use
only the data of the agents, build without the plugin engine. Only the
Agents io crate may depend on it (`deny.toml`). It must not depend on
`iced` or on any crate under `crates/app/`.
