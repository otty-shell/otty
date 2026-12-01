# otty-app-login-shell

The environment of the user's login shell, which the OTTY app starts
programs with, so a program installed by a version manager is found. OTTY
asks the login shell once for its environment by having it run OTTY's own
binary with `--print-env`, keeps one copy for the home folder and one for
each project folder, asks again only when a program or a variable is
missing, and then starts every program directly, with no shell between.

It is a separate crate, out of `otty-app-shell`, because the plugin
process asks for the environment and starts the plugins' programs the same
way, and must not depend on `iced`, which `otty-app-shell` needs for its
background work.
