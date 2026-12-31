<p align="center"><img src="assets/icon-128.png" width="104" alt="Velina logo"></p>

<h1 align="center">Velina</h1>

<p align="center"><b>A PDF and comic reader for Linux that only reads.</b><br>
Written in Rust. <i>Velina</i> is Italian for tissue paper: so thin that you see through it.</p>

<p align="center">
  <a href="https://github.com/echidistanti/velina/releases/latest"><img src="https://img.shields.io/github/v/release/echidistanti/velina?label=version&color=0f6e66" alt="Latest release"></a>
  <a href="https://github.com/echidistanti/velina/releases"><img src="https://img.shields.io/github/downloads/echidistanti/velina/total?label=downloads&color=0f6e66" alt="Total downloads"></a>
  <a href="https://github.com/echidistanti/velina/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/echidistanti/velina/ci.yml?branch=main&label=CI&color=0f6e66" alt="CI status"></a>
  <img src="https://img.shields.io/badge/Linux-0f6e66" alt="Linux">
  <img src="https://img.shields.io/badge/Rust-GPUI-0f6e66" alt="Built with Rust and GPUI">
  <a href="#author--license"><img src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-0f6e66" alt="MIT or Apache 2.0 license"></a>
</p>

<p align="center">
  <img src="docs/window.png" alt="A book open on two pages, with its contents on the left and a word found in the text">
</p>

<div align="center">

### Download

| | Velina 0.1.1 |
| --- | --- |
| **Linux, AppImage** | [Velina-0.1.1-x86_64.AppImage](https://github.com/echidistanti/velina/releases/download/v0.1.1/Velina-0.1.1-x86_64.AppImage) |
| **Windows** | coming soon |
| **macOS** | coming soon |

[All releases](https://github.com/echidistanti/velina/releases) · [How to install it](#install) · [Keys](#keys)

</div>

> [!NOTE]
> **Windows and macOS are next.** Velina starts on Linux; the versions for the other two will follow shortly.

<table align="center">
  <tr>
    <td align="center" width="25%"><h3>3</h3>formats<br><sub>PDF, CBZ and CBR</sub></td>
    <td align="center" width="25%"><h3>3</h3>lights for the page<br><sub>normal, sepia and night</sub></td>
    <td align="center" width="25%"><h3>1</h3>key for the page alone<br><sub>F5, for a presentation</sub></td>
    <td align="center" width="25%"><h3>0</h3>changes to your files<br><sub>what you save is always a copy</sub></td>
  </tr>
</table>

## Forms, filled on the page

Type where the form wants it, go on with <kbd>Tab</kbd>, undo with <kbd>Ctrl</kbd>+<kbd>Z</kbd>, and save a copy. A date or a number written the wrong way is told at once, and the usual totals add up by themselves.

<p align="center">
  <img src="docs/form.png" width="80%" alt="A form being filled in the dark theme, with the choices of a field open">
</p>

## Why Velina

- **It opens at once.** Pages are drawn as you reach them, and a comic is read one page at a time however big the file is.
- **It remembers.** Every file opens again where you left it, with its zoom, its layout and its rotation.
- **Two pages side by side.** With the cover on its own if you like, as a book or a comic wants.
- **Contents and thumbnails.** In a column on the left, one key away.
- **Links and the way back.** Follow a link to a note, to a page or to the web, which tells its address first; <kbd>Alt</kbd>+<kbd>←</kbd> takes you back where you were.
- **Find, select, copy.** All the matches are marked as the text is read.
- **Rotation.** Turn a scan the right way up, and save a copy that stays so.
- **Protected files.** It asks for the password, and never writes it down.
- **English and Italian.** The window follows the light or dark look of the system.

## How it treats your files

Velina never writes in the file you open. *Save as* makes a new one, reads it back, and only then puts it in its place; it refuses to go over the original. Links that would open a file of the computer or start a program do nothing.

What it does not do: notes, signatures, printing. In forms it does not run JavaScript, so sums and formats made with the usual functions work and scripts of the author's own do not. Forms made for Adobe Reader alone (dynamic XFA) cannot be filled. Filling or turning a signed PDF may make its signature invalid in the copy.

## Install

Velina is one file. Make it executable and open it:

```sh
chmod +x Velina-*.AppImage
./Velina-*.AppImage
```

[Gear Lever](https://github.com/mijorus/gearlever) can add it to the menu and keep it up to date, with the `.zsync` file beside it on the release. It is published only here, on [GitHub Releases](https://github.com/echidistanti/velina/releases).

**Requirements:** Linux, 64 bit, as recent as Ubuntu 22.04, with Vulkan or OpenGL.

## Keys

| | |
| --- | --- |
| <kbd>Ctrl</kbd>+<kbd>O</kbd> | Open |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>S</kbd> | Save a copy, filled and turned as it is |
| <kbd>Tab</kbd>, <kbd>Enter</kbd> | From one field or link to the next, and into it |
| <kbd>Ctrl</kbd>+<kbd>Z</kbd>, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Z</kbd> | Undo and redo what was written in a form |
| <kbd>Space</kbd>, <kbd>Page Down</kbd>, <kbd>Page Up</kbd> | Read on, and back |
| <kbd>Ctrl</kbd>+wheel, <kbd>Ctrl</kbd>+<kbd>+</kbd>, <kbd>Ctrl</kbd>+<kbd>-</kbd> | Zoom |
| <kbd>Ctrl</kbd>+<kbd>0</kbd>, <kbd>1</kbd>, <kbd>2</kbd> | Actual size, fit the width, whole page |
| <kbd>Ctrl</kbd>+<kbd>3</kbd>, <kbd>4</kbd> | Two pages side by side, cover on its own |
| <kbd>Ctrl</kbd>+<kbd>5</kbd> | Change the light of the page |
| <kbd>Ctrl</kbd>+<kbd>R</kbd>, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>R</kbd> | Rotate right, rotate left |
| <kbd>Ctrl</kbd>+<kbd>F</kbd>, <kbd>F3</kbd>, <kbd>Shift</kbd>+<kbd>F3</kbd> | Find, next match, previous match |
| <kbd>Alt</kbd>+<kbd>←</kbd>, <kbd>Alt</kbd>+<kbd>→</kbd> | Back and forward between jumps |
| <kbd>F9</kbd> | Contents and thumbnails |
| <kbd>F11</kbd>, twice | Full screen, then the page alone |
| <kbd>F5</kbd> | The page alone at once |

The menu at the end of the toolbar has them all, with the recent files and the size of the text of the window.

## Building from source

```sh
cargo build --release    # with Rust 1.95 or later
```

On Debian and Ubuntu, first:

```sh
sudo apt install libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libx11-xcb-dev libfontconfig-dev
```

## Acknowledgements

Pages are drawn, and forms are filled, by the engine of [PdfCraft](https://github.com/storytold/pdfcraft): see [NOTICE](NOTICE). The window is made with [GPUI](https://www.gpui.rs).

## Author & License

- **Author:** [echidistanti](https://github.com/echidistanti)
- **License:** [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), as you prefer
