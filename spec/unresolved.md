# Unresolved

## To see on a Mac

The app is built on a Mac in CI; none of this has been watched running. Each
is an assumption the code makes.

- **Popup shell.** A GPUI `WindowKind::PopUp` window is a non-activating
  panel at pop-up level. Assumed: it takes the keyboard and the input method
  without activating Hepatis, so the app in front gets the paste. If not: an
  AppKit panel with GPUI content.
- **Paste timing.** ⌘V is posted 50 ms after the popup closes. Maccy posts at
  once; whether the delay is needed, or too short, is not known.
- **Resizing.** The popup is resized as the list changes. Maccy keeps the top
  edge still and animates for 0.2 s; here the edge that stays is whichever
  GPUI's `resize` keeps, and nothing animates.
- **The clear alert** is GPUI's prompt on the popup. Assumed: it shows over a
  non-activating panel. It has no "Don't ask again" box.
- **Menu bar icon position.** The popup opens under the pointer's x, just
  below the menu bar, not from the icon's own frame.
- **Settings window.** Hepatis is an accessory app; assumed that
  `activate` brings its settings window to the front and gives it the
  keyboard, that the pop-up menus draw over the rows below them, and that
  the open panel for choosing an app to ignore returns `.app` bundles.
- **V on other layouts.** The paste key is key code 9. Maccy looks up where V
  is on the current layout (Dvorak).

## To decide

- **Sandbox.** Recommended on: Maccy is sandboxed and still pastes. It moves
  the data directory into the container and makes picking an app outside
  /Applications go through an open panel.
- **Updates.** Sparkle 2, as Maccy does (an appcast to host, an EdDSA key to
  keep), or Homebrew only, as Nervi does (then "check for updates" goes).
- **Icons.** The menu bar icon is a placeholder drawn in code; there is no
  app icon. Who draws them, and when.
- **Import from Maccy.** Not planned; Maccy has no such feature.
- **Branches.** Cordis and Oculi commit to `dev` and release from `master`.
  This repository has `main` only, so far.
- **Tack.** No `WORKFLOW.md` yet: with `issues: true` the bot would have
  answered every card as it was filed.
