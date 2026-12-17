# Hepatis

**Clipboard history that stays on your Mac.**

Hepatis lives in the menu bar and keeps what you copy: text, rich text, images
and files. Press **⇧⌘C**, type to search, press Enter to copy an item back or
⌥Enter to paste it. Copies marked as passwords are never recorded.

Behaviour and look follow [Maccy](https://github.com/p0deje/Maccy) 2.8,
without Shortcuts: the same popup, the same keys. Hepatis is a native rewrite
in Rust and [GPUI](https://www.gpui.rs), beside
[Cordis](https://github.com/Corporis/Cordis),
[Nervi](https://github.com/Corporis/Nervi) and
[Oculi](https://github.com/Corporis/Oculi).

## Status

Early. The logic is written and tested: what is recorded, deduplication,
search, pins, every key of the popup, the item editor, text recognition in
images. The app is sandboxed for the Mac App Store and speaks English and
Chinese (simplified and traditional). It builds on a Mac and has not been
used yet; [`spec/unresolved.md`](spec/unresolved.md) lists what that first
run has to show, and [`spec/features.toml`](spec/features.toml) where it
still differs from Maccy.

## Build

```bash
python3 scripts/check.py               # fmt, clippy -D warnings, tests, crate boundaries
git config core.hooksPath .githooks    # run it before every commit
cargo run -p hepatis                   # on a Mac
scripts/bundle.sh                      # target/bundle/Hepatis.app, sandboxed
```

`bundle.sh` signs ad hoc unless `SIGN_IDENTITY` names a certificate; with
`PROVISIONING_PROFILE` and `INSTALLER_IDENTITY` it makes the `.pkg` for
App Store Connect. Each CI run on `main` uploads `Hepatis.zip`.

The history and `settings.toml` are in
`~/Library/Containers/dev.corporis.hepatis/Data/Library/Application Support/dev.corporis.hepatis`
for the sandboxed app, and in `~/Library/Application Support/dev.corporis.hepatis`
under `cargo run`.

## Layout

```text
crates/hepatis-core    what is recorded, search, pins, what each key does
crates/hepatis-macos   AppKit through objc2: pasteboard, paste key, screens
app/                   the GPUI popup, the menu bar icon, the shortcut
spec/                  feature IDs, open questions, licences
scripts/check.py       the gate every commit passes
```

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
