# Licences

Hepatis is MIT. Maccy is MIT too; it was still read only as a description of
behaviour (which key does what, what is recorded, the popup's measures and
strings, the default settings). No Maccy source, asset or icon is copied into
this repository. The fuzzy search follows the Bitap scoring that Maccy gets
from the Fuse library, written again from the description of the algorithm.
The menu bar icon and the magnifying glass are drawn in this repository.

| Dependency | Licence | Used for |
|---|---|---|
| gpui, gpui_platform (as in Zed v1.33.0) | Apache-2.0 | the popup |
| objc2, objc2-foundation, objc2-app-kit | MIT | pasteboard, screens, accent colour |
| tray-icon | MIT OR Apache-2.0 | the menu bar icon |
| global-hotkey | MIT OR Apache-2.0 | the popup shortcut |
| async-channel | MIT OR Apache-2.0 | events into the app |
| rusqlite (SQLite: public domain) | MIT | the history file |
| image | MIT OR Apache-2.0 | thumbnails |
| raw-window-handle | MIT OR Apache-2.0 OR Zlib | the popup's NSView |
| regex | MIT OR Apache-2.0 | regexp search, ignore rules |
| serde, toml | MIT OR Apache-2.0 | settings.toml |
| sha2 | MIT OR Apache-2.0 | comparing contents |
| thiserror | MIT OR Apache-2.0 | errors |
