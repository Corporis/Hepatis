# Developing Hepatis

## Status

Early. The logic is written and tested: what is recorded, deduplication,
search, pins, every key of the popup, the item editor, text recognition in
images. The app speaks English and
Chinese (simplified and traditional). It builds on a Mac and has not been
used yet; [`spec/unresolved.md`](../spec/unresolved.md) lists what that first
run has to show, and [`spec/features.toml`](../spec/features.toml) where it
still differs from Maccy.

## Build

```bash
python3 scripts/check.py               # fmt, clippy -D warnings, tests, crate boundaries
git config core.hooksPath .githooks    # run it before every commit
cargo run -p hepatis                   # on a Mac
scripts/bundle.sh                      # target/bundle/Hepatis.app; SANDBOX=1 for the App Sandbox
```

`bundle.sh` signs ad hoc unless `SIGN_IDENTITY` names a certificate; with
`SANDBOX=1`, `PROVISIONING_PROFILE` and `INSTALLER_IDENTITY` it makes the `.pkg` for
App Store Connect. Each CI run on `main` uploads `Hepatis.zip`.

The history and `settings.toml` are in
`~/Library/Application Support/dev.corporis.hepatis`, and for a sandboxed build in
`~/Library/Containers/dev.corporis.hepatis/Data/Library/Application Support/dev.corporis.hepatis`.
Neither reads the other's: to change over, quit Hepatis and copy the folder.

## Layout

```text
crates/hepatis-core    what is recorded, search, pins, what each key does
crates/hepatis-macos   AppKit through objc2: pasteboard, paste key, screens, hooks
app/                   the GPUI popup, the menu bar icon, the shortcuts
spec/                  feature IDs, open questions, licences, hooks.md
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

## Hooks

Settings › Hooks lists the installed programs. See [the hook contract](../spec/hooks.md)
for phase names and input. Only the post-copy shortcut dispatches post-copy.

## Pictures

The README's pictures are drawn by Hepatis itself, off screen, over a sample
history: `python3 scripts/readme_media.py` (needs Pillow). It runs
`cargo run -p hepatis --features snapshot -- --snapshot <dir>`, which an agent
can also use on its own to see the popup, its preview, Settings and Settings › Hooks without opening a window. Your history, pasteboard and menu bar are never touched.
