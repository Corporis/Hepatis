# Hepatis

Clipboard history for macOS, native on Rust + GPUI. Behaviour follows Maccy
2.8.0 (MIT, read for behaviour only — never copy its code or icons), without
Shortcuts. Look follows the Corporis design language (`cordis-ui` tokens).

## Layout
- `crates/hepatis-core` — no platform API, no UI toolkit: what is recorded,
  deduplication, eviction, search. Unit-tested, runs on Linux.
- `crates/hepatis-macos` — AppKit through objc2: pasteboard, panel, paste,
  permissions. Appears in milestone 0. `unsafe` only here, per module, with
  SAFETY notes.
- `app/` — the GPUI app: popup, settings, menu bar. Appears in milestone 1.
- `spec/` — feature IDs against Maccy, unresolved questions, licences.

## Rules
- `python3 scripts/check.py` passes before every commit (`git config core.hooksPath .githooks`).
- GPUI stays on zed tag v1.32.0, the same as Cordis and Oculi.
- `hepatis-core` never depends on gpui or objc2; the gate checks it.
- No empty crates; a crate appears when it has work.
- A feature is done when its `spec/features.toml` entry says so, with evidence.
- Bundle id `dev.corporis.hepatis`; the private pasteboard type is
  `dev.corporis.hepatis.self`.
- Work is tracked as issues under the milestones M0–M3; a milestone opens
  when the one before it has passed its gate.
