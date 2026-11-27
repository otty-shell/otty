# otty-app-login-shell

How the OTTY app runs a program through the user's login shell, so a
program installed by a version manager is found: the arguments that run a
script in a login and interactive shell, the quoting of a word for it, the
script that replaces the shell with a program, whether a file can be run
as a program, and the wait for a program with a time limit.

It is a separate crate, out of `otty-app-shell`, because the plugin
process starts the plugins' programs this way too and must not depend on
`iced`, which `otty-app-shell` needs for its background work.
