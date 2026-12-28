<p align="center"><img src="assets/logo.svg" width="96" alt="FastFind logo"></p>

<h1 align="center">FastFind</h1>

<p align="center"><b>Find and preview PSD, AI and EPS files instantly, without opening Adobe.</b><br>A file search app for Windows 11, written in Rust.</p>

<p align="center">
  <a href="https://github.com/letuananhhcontact-source/fastfind/releases/latest"><b>Download for Windows 11</b></a> &nbsp;|&nbsp; <a href="README.vi.md">Tiếng Việt</a>
</p>

<p align="center"><img src="assets/demo.gif" width="860" alt="Typing two words in FastFind, a Photoshop poster appears in the preview and is zoomed in"></p>

## Why

A client calls and needs last month's poster. You remember roughly what it was called, but not which drive it is on. File Explorer crawls through the folders, then shows five files with nearly the same name and blank icons. You open Photoshop, wait, and it is the wrong file.

FastFind removes that wait. Type a few letters, see the file, see what is inside it.

## What it does

- **Searches every drive at once.** Internal, USB and mapped network drives share one search box, and results update as you type.
- **Shows what is inside.** Hover over a file or select it, and the content appears on the right. The PSD reader is built in, so Photoshop is not needed. Illustrator files saved with PDF content open without Illustrator.
- **Has a preview you can work with.** Zoom, pan, rotate, go full screen. PDF, Illustrator and EPS artwork stays sharp when you zoom in.
- **Drags straight into other apps.** Drop one file, or hundreds, into a chat, an email or a design app. FastFind draws the picture that follows the cursor itself, so it stays smooth even when the other app is busy.
- **Forgives how you type.** Words can come in any order and can match the folder name instead of the file name. Accents are optional: `cafe` finds `Café`.
- **Puts the likely file first.** System and app clutter is pushed down. Filter by type, size, date and drive.
- **Stays on your PC.** The index sits next to the app. FastFind has no feature that sends file names or contents anywhere.

> On a test PC with more than 1.7 million files and folders, searches took about 0.02 to 0.3 seconds.

## Compared with File Explorer

| | File Explorer | FastFind |
|---|---|---|
| Search all drives | Fast where Windows has indexed, crawls elsewhere | Every drive is kept in memory |
| Search network drives | Usually crawls over the network each time | From memory, after the first scan |
| Preview Photoshop, Illustrator, EPS | Needs extra software | Built in (EPS needs Ghostscript) |
| Zoom and pan in the preview | Depends on the file type | Images, design files, PDF and Office |
| Open from anywhere | Open a window, click the search box | One shortcut |
| Search text **inside** files | **Yes**, where indexed | Not yet |
| Rename, delete, move files | **Yes** | Not yet. "Show in folder" takes you to Explorer |

FastFind does not replace File Explorer. It handles finding and looking; Explorer still handles managing files.

## Install

Download `FastFind.exe` from [Releases](https://github.com/letuananhhcontact-source/fastfind/releases/latest), put it in its own folder and open it. There is no installer. The index and settings are saved next to the app, and the first run needs a little time to scan your drives.

The file is not code-signed yet, so Windows SmartScreen may show a warning the first time.

The app follows your Windows language: Vietnamese on Vietnamese systems, English everywhere else. You can switch in the **⋯** menu.

- **Full EPS preview:** install Ghostscript or PDF24 (which includes it). Without either, FastFind shows the thumbnail stored in the file, if there is one.
- **Network folder without a drive letter:** click **Add location** in the sidebar and paste its path.

## What it can preview

| Group | File types |
|---|---|
| Design | Photoshop (.psd, .psb), Illustrator (.ai), EPS, PS; embedded thumbnails in CDR, INDD, Sketch, Figma, Procreate, XD |
| Documents | PDF, Word, Excel, PowerPoint, CSV, Markdown, text and source code |
| Images | JPG, PNG, WebP, GIF, SVG, AVIF, TIFF, HEIC and camera RAW |
| Video, audio | MP4, MOV, WebM, MKV, MP3, WAV, FLAC, M4A |
| Other | Fonts; file lists inside ZIP, RAR, 7Z |

Some types, such as HEIC, video and archives, depend on the decoders in your copy of Windows.

## Search syntax

| Type | To get |
|---|---|
| `summer poster` | Both words, in the file name or its folder names |
| `"summer poster"` | The exact phrase |
| `poster !old` | "poster", without names containing "old" |
| `*.pdf` | All PDF files |
| `ext:psd;ai` | Only these extensions |
| `size:>100mb` | Larger than 100 MB |
| `D: invoice` | Only on drive D |
| `folder: 2026` | Only folders |

## Shortcuts

| Keys | Action |
|---|---|
| `Ctrl+Alt+F` | Open FastFind from anywhere (`Ctrl+Shift+Space` if another app has taken it) |
| `Ctrl+Enter` | Show in folder |
| `Ctrl+C` / `Ctrl+Shift+C` | Copy file / copy path |
| `Ctrl+P` / `Ctrl+B` | Show or hide the preview / the sidebar |
| `Space` | Full screen preview |
| `Ctrl` + scroll | Zoom |
| `Shift` + scroll, `Alt` + arrows | Pan |
| `Ctrl` + `+`, `-`, `0` | Zoom in, zoom out, fit to view |
| `F5` | Rescan drives |

## Known limits

- It searches file and folder names only, not the text inside files.
- For a PSD saved without its merged image, FastFind combines the layers itself. Layer effects and adjustment layers are not drawn yet.
- A very heavy EPS can take 15 to 30 seconds the first time. After that it is much faster.
- The index lives in memory: about 350 to 500 MB of RAM on a test PC with more than 1.7 million items.

## Build from source

You need Windows 11, [Rust](https://rustup.rs) and the Visual Studio C++ build tools with the Windows SDK. WebView2 comes with Windows 11.

```powershell
git clone https://github.com/letuananhhcontact-source/fastfind.git
cd fastfind
cargo build --release --bin FastFind
```

The app is at `target\release\FastFind.exe`.

```powershell
cargo test --lib                          # run the tests
cargo build --profile fast --bin FastFind # quicker builds while editing
FastFind.exe --tag=dev --only=D:\Samples --lang=en  # separate test copy that reads one folder
```

| Path | What is there |
|---|---|
| `src/engine.rs`, `src/volume.rs` | In-memory index, scanning and watching drives |
| `src/search.rs`, `src/fold.rs` | Query parsing, ranking, accent handling |
| `src/preview/` | A reader for each file type |
| `src/gui.rs`, `src/server.rs` | The Windows shell and the bridge to the interface |
| `src/app/` | Drag and drop, the Explorer menu, opening and copying files |
| `src/lang.rs`, `ui/lang.js` | Interface language: each text is written in both languages, side by side |
| `ui/` | The interface, shown in WebView2 |

## Feedback

Found a bug, or a file that does not preview? Open an [issue](https://github.com/letuananhhcontact-source/fastfind/issues). If FastFind saves you time, a star helps other people find it.

Made by LE TUAN ANH ([@letuananhhcontact-source](https://github.com/letuananhhcontact-source)). [MIT license](LICENSE).
