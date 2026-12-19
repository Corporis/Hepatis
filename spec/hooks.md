# Keeping a copy, and hooks

**A copy that matters is kept with one gesture; what keeping does is up to
the programs the user installs.** Hepatis knows none of them. Decided by the
owner on 2026-12-18 (HEP-KEEP-*; not in Maccy).

## Keeping

| Gesture | Keeps |
|---|---|
| ⌘C twice within 0.4 s, anywhere | what that copy put on the pasteboard |
| ⇧⌘C, anywhere | presses ⌘C for the user, then keeps what it copied; if nothing new was copied, the latest copy |
| ⌘S in the popup | the highlighted item |

While the popup shortcut was Maccy's ⇧⌘C, it is ⇧⌘V here, so that ⇧⌘C can
keep. A settings file from before this change that still holds ⇧⌘C for the
popup is moved to ⇧⌘V once.

⌘C twice is seen through a listen-only event tap that looks at ⌘C and
nothing else, which needs Input Monitoring. Two pasteboard changes alone
are not enough: some apps clear the pasteboard before writing to it, so one
copy changes it twice. Without the permission, ⇧⌘C and ⌘S still keep.
Copies Hepatis presses itself are marked and not counted.

A kept copy shows "Kept" beside the pointer for 3 seconds with its title.
⌘Z in that time takes it back: nothing has run yet. ⌘Z is a system-wide
shortcut only while that note shows. A kept item carries a mark in the
popup.

## Hooks

Hooks are executable files in
`~/Library/Application Scripts/dev.corporis.hepatis/`, the folder macOS gives
a sandboxed app for scripts the user installs: Hepatis can run what is
there but cannot write there, so every hook was put there by the user or
by another app they asked. A hook runs as the user, outside Hepatis's
sandbox. Settings › Keep lists them and opens the folder.

Every hook runs once for each kept copy, one after another, in the order of
their names. Files whose names start with `.` are skipped.

**In.** Standard input holds one JSON object:

```json
{
  "version": 1,
  "event": "keep",
  "intent": "explicit",
  "kept_at": "2026-12-18T10:00:00Z",
  "key": "hepatis-3f1c…",
  "item": {
    "kind": "text",
    "title": "The first line, as the popup shows it",
    "application": "com.apple.Safari",
    "first_copied_at": "2026-12-18T09:58:12Z",
    "last_copied_at": "2026-12-18T10:00:00Z",
    "number_of_copies": 2,
    "text": "Everything that was copied, as plain text",
    "image": null,
    "files": [],
    "source": { "client": "oculi", "captured_at": "…", "url": "https://…" }
  }
}
```

- `intent`: `explicit` when the user chose to keep it (every gesture above),
  `automatic` when a rule did (none yet).
- `key`: the same for every copy of the same content, so a receiver that saw
  it already can tell.
- `kind`: `file` when the copy holds files, else `image` when it holds an
  image, else `link` when its whole text is one web address, else `text`.
  A colour is `text`.
- `text`: the plain text, or the text of the rich text when there is no
  plain text. `null` when there is none.
- `image`: `{ "uti": "public.png", "base64": "…" }`, the first of PNG, JPEG,
  HEIC and TIFF the copy holds.
- `files`: absolute paths of the files copied.
- `source`: the `dev.corporis.source` record the copy carried (Cerebri's
  `NewSource`), as it came, or `null`.

Fields may be added in a later version 1; a receiver ignores what it does
not know.

**Out.** Exit 0 when done. To be tried again later, print `retry` as the
last line of standard output and exit with any other status: Hepatis tries
again after 10 s, 30 s, 1 min, 5 min, 15 min and then every hour, also after
a restart, until it succeeds or the user discards it. Any other failure is
shown in Settings with the last line of standard error, and not tried
again. Hepatis stops waiting for a hook after 30 s and counts that as a
retry.

## What Hepatis keeps about it

The kept time on the item, and for every hook run what was sent, its state
(waiting, done, failed) and the last message. Clearing the history leaves
runs that are still waiting; they carry their own copy of what they send.
