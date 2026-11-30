# otty-app-settings

The settings feature of the OTTY app without I/O: its state, decisions and
views. It is the Settings dialog for the language, the terminal shell and
editor, how panes split, the theme, the way to Plugins mode, and Export and
Import of the settings, the launches and the pinned modes. It decides which
settings an import takes. Reading and writing the saved settings and the
export file lives in `otty-app-settings-io`.

It fills the overlays. It must not touch files itself.
