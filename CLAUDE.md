# Hepatis

Clipboard history for macOS, native on Rust + GPUI. Behaviour and look both
follow Maccy 2.8.0 (MIT, read for behaviour only — never copy its code or
icons), without Shortcuts: the same popup layout, measures, strings, keys.

## Layout
- `crates/hepatis-core` — no platform API, no UI toolkit: what is recorded,
  deduplication, eviction, search, and the `App` controller, which takes
  events (a key, a click, a copy) and returns effects. Every rule of what a
  key does lives and is tested here, on Linux.
- `crates/hepatis-macos` — AppKit through objc2: pasteboard, paste key,
  screens. `unsafe` only here, per module, with SAFETY notes. Empty off macOS.
- `app/` — the GPUI app: draws the popup from the core's state, carries out
  its effects, owns the menu bar icon and the shortcut. macOS only.
- `spec/` — feature IDs against Maccy, unresolved questions, licences.

## Rules
- `python3 scripts/check.py` passes before every commit (`git config core.hooksPath .githooks`).
- The app compiles only on a Mac; CI's macOS job builds it. From Linux,
  `cargo check --target aarch64-apple-darwin -p hepatis` type-checks it once
  an empty `stitched_shaders.metal` exists in gpui_apple's build output.
- A behaviour that differs from Maccy is a bug unless `spec/` says why.
- GPUI stays on the commit Zed v1.33.0 is built with, the same as Cordis and Oculi.
- `hepatis-core` never depends on gpui or objc2; the gate checks it.
- No empty crates; a crate appears when it has work.
- A feature is done when its `spec/features.toml` entry says so, with evidence.
- Bundle id `dev.corporis.hepatis`; the private pasteboard type is
  `dev.corporis.hepatis.self`.
- Work is tracked as issues under the milestones M0–M3; a milestone opens
  when the one before it has passed its gate.
