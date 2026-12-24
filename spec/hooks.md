# Clipboard hooks

Open Settings › Hooks › Open Folder. Install executable files in
`~/Library/Application Scripts/dev.corporis.hepatis/`. The file name is
the phase alone or the phase followed by a dot and a name, such as
`post-copy.archive`. Scripts run in filename order through NSUserUnixTask,
outside the app sandbox. Only install scripts you trust.

| Phase | Trigger |
| --- | --- |
| `pre-copy` | Before Hepatis writes a copy from its popup |
| `post-copy` | Only the post-copy shortcut (default ⇧⌘C), for the current accepted clipboard item |
| `pre-paste` | Before Hepatis prepares a paste from history |
| `post-paste` | After Hepatis posts the paste keystroke to the foreground app |

⇧⌘V opens history. Ordinary copies and repeated ⌘C never run post-copy.
The shortcut does not simulate another copy or fall back to an older row.
Hepatis cannot intercept the internal copy or paste operations of other apps.

## Input

Each script receives one JSON object on stdin.

```json
{
  "version": 1,
  "event": "post-copy",
  "intent": "explicit",
  "triggered_at": "2026-12-18T10:00:00Z",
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

- `intent` is `explicit` for these actions.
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
- `source`: the `dev.corporis.source` record the copy carried, as it came, or `null`.

Fields may be added in a later version 1; a receiver ignores what it does
not know.

## Completion

Exit 0 for success. A failed or timed-out pre hook cancels that operation.
Post hooks run in the background. To request a retry, exit nonzero with
`retry` as the last stdout line. The timeout is 30 seconds. Pending runs
retain their payload across restarts and history clearing. Settings › Hooks
lists recent deliveries and allows retry or discard.
