# otty-app-agents

Agents mode of the OTTY app without I/O: the profiles of the coding agents
the plugin parts read, the projects their sessions ran in, the sessions of
the selected project, and "Continue" and "New session", which ask for a
terminal tab that runs the agent in the project folder. Next to the
profiles, and with no link to them, it shows the accounts the provider
parts find, and Add account, which makes OTTY's own login with an agent's
login command in a terminal tab. A command a plugin part asks for that its
manifest does not allow opens no tab: it shows as a need on the page the
press came from, with a notification that opens that page.

It fills the left panel (the accounts, the profiles and the projects), the
main area and the left side of the status bar. It must not read files or start programs
itself: `otty-app-agents-io` reads the profiles, the accounts and the
sessions, and the binary opens the tab.
