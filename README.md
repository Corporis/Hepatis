<p align="center">
  <img src="assets/logo.png" alt="" width="128" />
</p>

<h1 align="center">Hepatis</h1>

<p align="center">
  <strong>Clipboard history that stays on your Mac.</strong><br />
  Everything you copied, one shortcut away, and where it came from.
</p>

<p align="center">
  <a href="#get-hepatis">Get Hepatis</a> ·
  <a href="#keys">Keys</a> ·
  <a href="./LICENSE">MIT</a>
</p>

<p align="center">
  <img src="docs/media/hepatis.gif" alt="The Hepatis popup: the history, a search narrowing it, and a chart previewed with where it was copied from" width="100%" />
</p>

---

## Copy now, paste whenever

Hepatis lives in the menu bar and keeps what you copy: text, rich text, images,
files and colours. Press **⇧⌘V**, and the history opens under the pointer.
Press **⌘1** to **⌘9** for the latest copies, **Enter** to copy one back, or
**⌥Enter** to paste it straight into the app in front.

<p align="center">
  <img src="docs/media/popup.png" alt="The popup: a pinned command at the top, then recent copies of text, a chart, a link, Chinese text and a colour" width="520" />
</p>

## Keep what matters

Press **⌘C twice**, or **⇧⌘C**, and what you copied is kept: a note beside the
pointer says so, and **⌘Z** takes it back for three seconds. Keeping hands the
copy, with where it came from, to the programs you installed for it, such as
[Cerebri](https://github.com/Corporis/Cerebri), which files it in your library.

## Find it by typing

Start typing and the list narrows to what matches, exactly, fuzzily, or by
regular expression. Pin the things you paste every day to their own key, so they
are always at the top.

<p align="center">
  <img src="docs/media/search.png" alt="Typing th narrows the history to two copies, with the matches in bold" width="520" />
</p>

## See it, and see where it came from

**⌃Space** opens the preview: the whole text or image, its size, when you first
and last copied it, and how often. Its **Source** says where the copy came
from, the page in your browser, or the PDF and the page a screenshot from
[Oculi](https://github.com/Corporis/Oculi) was taken of, and opens it again
with a click.

<p align="center">
  <img src="docs/media/preview.png" alt="The preview of a chart: its source page and title, its size, and when it was copied" width="100%" />
</p>

## Private by default

- **Nothing leaves your Mac.** The history is a file on your disk, and Hepatis has no network access at all. A copy you keep goes only to the hooks you install.
- **Passwords are never recorded.** Copies that password managers mark as concealed or transient are skipped, and you can ignore any app or type.
- **Sandboxed**, as an App Store app must be.
- **Open source.** MIT, written natively in Rust with [GPUI](https://www.gpui.rs).

<p align="center">
  <img src="docs/media/settings.png" alt="Settings, General: shortcuts, search and paste behaviour" width="520" />
</p>

## Keys

| Key | Does |
|---|---|
| ⇧⌘V | Open the history (global) |
| ⌘C twice · ⇧⌘C | Keep what you copy (global) |
| ⌘S | Keep the highlighted item |
| ⌘Z | Take a keep back, while "Kept" shows |
| Type | Search |
| ⌘1 … ⌘9 | Copy that item |
| Enter · ⌥Enter | Copy · paste into the app in front |
| ⌥⇧Enter | Paste without formatting |
| ⌃Space | Show or hide the preview |
| ⌥P | Pin or unpin |
| ⌥⌫ | Delete |
| ⌥⌘⌫ | Clear the history |
| ⌘, | Settings |

## Get Hepatis

Hepatis is built from source on a Mac:

```bash
git clone https://github.com/Corporis/Hepatis && cd Hepatis
scripts/bundle.sh && open target/bundle/Hepatis.app
```

To paste into other apps, macOS asks you to allow Hepatis in **Accessibility**.
It speaks English and Chinese, simplified and traditional.

## For developers and agents

Every picture on this page is drawn by Hepatis itself, off screen, over a
sample history: `cargo run -p hepatis --features snapshot -- --snapshot <dir>`
writes the popup, its preview and Settings as PNGs, so an agent can see the
interface without a window, and `python3 scripts/readme_media.py` redraws this
page. Your history, pasteboard and menu bar are never touched. Status, building
and the roadmap are in [Developing Hepatis](docs/development.md).

Behaviour and look follow [Maccy](https://github.com/p0deje/Maccy) 2.8, read
for behaviour only; see [`spec/licenses.md`](spec/licenses.md). Hepatis belongs
to the Corporis family with [Oculi](https://github.com/Corporis/Oculi),
[Cerebri](https://github.com/Corporis/Cerebri),
[Nervi](https://github.com/Corporis/Nervi) and
[Cordis](https://github.com/Corporis/Cordis).

[MIT License](./LICENSE)
