# otty-app-plugin-host

The plugin process of the OTTY app: OTTY's own binary started as
`otty --plugin-host` runs every plugin and all host operations here, and
talks to the window over its stdin and stdout. It sets the plugin engine
up with the app's way of starting the plugins' programs and hidden
terminals: through the user's login shell.

It is a separate crate so the process loads no window, GPU or font code:
it must not depend on `iced`, directly or through another crate. The
binary only reads the flag and calls it before the window starts.
