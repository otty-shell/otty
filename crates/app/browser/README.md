# otty-app-browser

Opens a web page in the user's browser with the system's opener: `xdg-open`
on Linux, `open` on macOS.

It is a separate crate because Agents mode, Plugins mode and Containers mode
all open pages, and one opener is easier to keep safe than three. It opens
only a `WebPage` of `otty-app-domain`, an `http` or `https` address with a
host, so a `file:` path, another program's address or an argument of the
opener never reaches it.
