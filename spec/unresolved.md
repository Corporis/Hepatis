# Unresolved

- **Popup shell.** Does a GPUI `WindowKind::PopUp` window with the
  `NonactivatingPanel` style take key presses and the input method without
  activating Hepatis? If not: an AppKit shell with GPUI content, or an AppKit
  popup. Milestone 0 answers.
- **Sandbox.** Recommended on: Maccy is sandboxed and still pastes. It moves
  the data directory into the container and makes picking an app outside
  /Applications go through an open panel. Decided once milestone 0 has pasted
  from a sandboxed build.
- **Updates.** Sparkle 2, as Maccy does (an appcast to host, an EdDSA key to
  keep), or Homebrew only, as Nervi does (then "check for updates" goes).
- **Icons.** Who draws the menu bar template and the app icon, and when.
  Needed before milestone 1 is bundled.
- **Import from Maccy.** Not planned; Maccy has no such feature.
- **Branches.** Cordis and Oculi commit to `dev` and release from `master`.
  This repository has `main` only, so far.
- **Tack.** No `WORKFLOW.md` yet: with `issues: true` the bot would have
  answered every card as it was filed.
