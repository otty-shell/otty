# otty-app-background

Runs a piece of the app's work on a thread of its own, so a slow disk,
server, shell or compile never holds up the window, and answers with what
the work gave, or with a fallback answer when the thread could not start or
ended without one. A work may also send the steps it reaches while it runs.

It is a separate crate because the io crates of Agents mode and Plugins mode
and the shell helper `otty-app-shell` all need it and may not depend on each
other, and the plain helper crates start no background work.
