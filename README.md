# Hepatis

**Clipboard history that stays on your Mac.**

Hepatis lives in the menu bar and keeps what you copy: text, rich text, images
and files. Press **⇧⌘C**, type to search, press Enter to copy an item back or
⌥Enter to paste it. Copies marked as passwords are never recorded.

Behaviour follows [Maccy](https://github.com/p0deje/Maccy) 2.8, without
Shortcuts. Hepatis is a native rewrite in Rust and [GPUI](https://www.gpui.rs),
drawn in the Corporis design language shared with
[Cordis](https://github.com/Corporis/Cordis),
[Nervi](https://github.com/Corporis/Nervi) and
[Oculi](https://github.com/Corporis/Oculi).

## Status

Milestone 0, technical validation. There is no app yet: the repository holds
the workspace, the commit gate and the first piece of `hepatis-core`.

## Build

```bash
python3 scripts/check.py               # fmt, clippy -D warnings, tests, crate boundaries
git config core.hooksPath .githooks    # run it before every commit
```

## Layout

```text
crates/hepatis-core   history logic; no platform API, no UI toolkit
spec/                 feature IDs, open questions, licences
scripts/check.py      the gate every commit passes
```

`crates/hepatis-macos` (AppKit through objc2) and `app/` (the GPUI app) appear
when they have work.

## Roadmap

0. **Validation**: a non-activating panel that takes keys, paste from the
   sandbox, the input method in the search field.
1. MVP: text and images, exact search, copy and paste.
2. Parity with Maccy 2.8: formats, search modes, pins, preview, ignore lists,
   settings.
3. Performance, localisation, accessibility, signing and release.

Each card is an issue under its milestone.

## License

MIT. Maccy (MIT) was read for behaviour; none of its code, assets or icons is
copied here. See [`spec/licenses.md`](spec/licenses.md).
