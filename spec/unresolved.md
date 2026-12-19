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
- **Resizing.** The popup is resized as the list changes and widened for
  the preview by setting the NSWindow's frame through its animator (0.2 s),
  keeping the top edge still as Maccy does. GPUI cannot move a window, so
  this goes around it; assumed GPUI follows the frame as it animates.
- **Images.** Thumbnails are read off the main thread with the `image`
  crate (HEIC through ImageIO); every image of the history is kept in
  memory once read, the whole image too, for the preview.
- **The clear alert** is GPUI's prompt on the popup. Assumed: it shows over a
  non-activating panel. It has no "Don't ask again" box.
- **Settings window.** Hepatis is an accessory app; assumed that
  `activate` brings its settings window to the front and gives it the
  keyboard, that the pop-up menus draw over the rows below them, and that
  the open panel for choosing an app to ignore returns `.app` bundles.

- **Keeping** (spec/hooks.md). Assumed, each to watch once:
  a listen-only event tap made from the sandbox sees ⌘C once Input
  Monitoring allows it, and macOS may want Hepatis restarted after that;
  `NSUserUnixTask` runs a hook from the sandbox with the pipes given to it;
  ⌘C posted while the user still holds ⇧ of ⇧⌘C reaches the app as ⌘C, as
  the event's own flags say; ⌘Z registered as a hotkey while "Kept" shows
  is not also undone in the app in front; the note, a `PopUp` window opened
  without focus, never takes the keyboard.

## To decide

- **Keeping beyond Maccy: decided** (2026-12-18). ⌘C twice, ⇧⌘C and ⌘S
  keep a copy, and hooks decide what that means (HEP-KEEP-*). The popup
  moves to ⇧⌘V, a difference from Maccy made on purpose. Hepatis knows no
  receiver; Cerebri installs its own hook.
- **Input Monitoring in review.** The App Store may ask why a clipboard
  manager listens to keys. The answer: a listen-only tap that reads ⌘C and
  nothing else, off by a checkbox, and ⇧⌘C keeps without it.
- **Sources beyond Maccy: decided** (2026-12-18). HEP-SOURCE-* keep where a
  copy came from, for Cerebri, a difference from Maccy made on purpose. When
  two copies are one item, the latest copy's source is kept.
- **Reading a web archive in the sandbox.** It can run to tens of megabytes;
  only its main address is wanted. Whether that is cheap enough on each copy
  is to be measured.
- **Sandbox: decided, on.** Hepatis goes to the Mac App Store, so it is
  sandboxed (`bundle/Hepatis.entitlements`), as Maccy is. Its data lives in
  the container; an app for the ignore list is picked through an open panel.
- **Updates: decided, the App Store's.** No Sparkle and no "check for
  updates" in General.
- **Icons: decided.** The app icon and the menu bar icon come from the
  Hepatis logo (`assets/`).
- **Import from Maccy.** Not planned; Maccy has no such feature.
- **Branches.** Cordis and Oculi commit to `dev` and release from `master`.
  This repository has `main` only, so far.
- **Tack.** No `WORKFLOW.md` yet: with `issues: true` the bot would have
  answered every card as it was filed.
