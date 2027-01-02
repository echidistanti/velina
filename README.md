<p align="center"><img src="assets/icon-128.png" width="104" alt="Velina logo"></p>

<h1 align="center">Velina</h1>

<p align="center"><b>A reader of PDFs, books and comics for Linux, Windows and macOS, to read and to study with.</b><br>
Written in Rust. <i>Velina</i> is Italian for tissue paper: so thin that you see through it.</p>

<p align="center">
  <a href="https://github.com/echidistanti/velina/releases/latest"><img src="https://img.shields.io/github/v/release/echidistanti/velina?label=version&color=0f6e66" alt="Latest release"></a>
  <a href="https://github.com/echidistanti/velina/releases"><img src="https://img.shields.io/github/downloads/echidistanti/velina/total?label=downloads&color=0f6e66" alt="Total downloads"></a>
  <a href="https://github.com/echidistanti/velina/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/echidistanti/velina/ci.yml?branch=main&label=CI&color=0f6e66" alt="CI status"></a>
  <img src="https://img.shields.io/badge/Linux%20%7C%20Windows%20%7C%20macOS-0f6e66" alt="Linux, Windows and macOS">
  <img src="https://img.shields.io/badge/Rust-GPUI-0f6e66" alt="Built with Rust and GPUI">
  <a href="#author--license"><img src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-0f6e66" alt="MIT or Apache 2.0 license"></a>
</p>

<p align="center">
  <img src="docs/window.png" alt="A book open on two pages, with its contents on the left and a word found in the text">
</p>

<div align="center">

### Download

| | Velina 0.6.0 |
| --- | --- |
| **Linux, AppImage** | [Velina-0.6.0-x86_64.AppImage](https://github.com/echidistanti/velina/releases/download/v0.6.0/Velina-0.6.0-x86_64.AppImage) |
| **Windows, installer** | [Velina-0.6.0-setup.exe](https://github.com/echidistanti/velina/releases/download/v0.6.0/Velina-0.6.0-setup.exe) |
| **Windows, portable** | [Velina-0.6.0-windows-x64.7z](https://github.com/echidistanti/velina/releases/download/v0.6.0/Velina-0.6.0-windows-x64.7z) |
| **macOS, Apple Silicon** | [Velina-0.6.0-macos-arm64.zip](https://github.com/echidistanti/velina/releases/download/v0.6.0/Velina-0.6.0-macos-arm64.zip) |

[All releases](https://github.com/echidistanti/velina/releases) · [How to install it](#install) · [Keys](#keys)

</div>

> [!IMPORTANT]
> Velina is not code signed, so the first start asks for a confirmation. On Windows press *More info → Run anyway*; on macOS [install it with three lines](#macos-from-the-terminal) and nothing is asked. It is published only here, on [GitHub Releases](https://github.com/echidistanti/velina/releases).

<table align="center">
  <tr>
    <td align="center" width="25%"><h3>4</h3>formats<br><sub>PDF, EPUB, CBZ and CBR</sub></td>
    <td align="center" width="25%"><h3>3</h3>lights for the page<br><sub>normal, sepia and night</sub></td>
    <td align="center" width="25%"><h3>1</h3>key for the page alone<br><sub>F5, for a presentation</sub></td>
    <td align="center" width="25%"><h3>8</h3>tools for your notes<br><sub>and they stay in the PDF</sub></td>
  </tr>
</table>

## Notes that stay in the PDF

Select some text and press the right button: highlight it in five colours, underline it, strike it out, or comment it. The same button elsewhere on the page leaves a comment there, writes on it in the letters and size you like, or puts a picture. To draw by hand, to erase or to mark one line after the other there is a bar with the tools, behind the pencil. Comments, words and drawings are dragged where you want them, and <kbd>Ctrl</kbd>+<kbd>Z</kbd> takes back anything. <kbd>Ctrl</kbd>+<kbd>S</kbd> writes it all in the file, as any other PDF program reads it.

A picture can be your signature, in a PNG with a transparent ground: drop it on the page from the file manager, or choose it with the right button, then drag it and size it by a corner. Velina does not remember it. It is the picture of a signature, and not a digital one.

The notes are listed in the column on the left, one press away from their page, and *Export the notes* puts them in a Markdown file: page by page, the phrases you marked and what you said of them.

<p align="center">
  <img src="docs/noted.png" width="80%" alt="Some text selected with the menu of the right button open, a highlight, an underline, a comment and words on the page, and the list of the notes on the left">
</p>

## Forms, filled on the page

Type where the form wants it, go on with <kbd>Tab</kbd>, undo with <kbd>Ctrl</kbd>+<kbd>Z</kbd>, and save a copy. A date or a number written the wrong way is told at once, and the usual totals add up by themselves.

<p align="center">
  <img src="docs/form.png" width="80%" alt="A form being filled in the dark theme, with the choices of a field open">
</p>

## Printing, with the sheet in front of you

<kbd>Ctrl</kbd>+<kbd>P</kbd> shows the sheet as it will come out: on both sides or one, in colour or not, all the pages or some, such as "1-5, 8". Two or four pages can share a side, or make a booklet to be folded in the middle. Your notes are printed or left out, as you like, and the paper is white even when you read at night. Comics are printed too.

In the list of the printers there is also *Save as PDF*: the pages you chose go in a new file, with your notes and what you wrote in the forms as part of the page, and the words still words. Links and contents are not kept.

<p align="center">
  <img src="docs/print.png" width="80%" alt="The panel for printing, with a side of a booklet on the left and the choices on the right">
</p>

## Books too

An EPUB is set on pages as it opens, so everything works as in a PDF: the contents, the words to find, two pages side by side, the page alone, printing. *Save as* makes a real PDF of it, where you can write your notes.

It keeps the colours of the book and the typefaces it brings with it, if their makers let them be embedded; the page stays white, so that sepia and night work here too. Typefaces made for the web (WOFF) are left out. Books locked by who sold them cannot be opened, and those in Chinese, Japanese, Arabic and other scripts that need their own typefaces are not set yet: Velina says so.

## Why Velina

- **It opens at once.** Pages are drawn as you reach them, and a comic is read one page at a time however big the file is. The memory they took is given back when you stop.
- **It remembers.** Every file opens again where you left it, with its zoom, its layout and its rotation.
- **Bookmarks.** <kbd>Ctrl</kbd>+<kbd>D</kbd> puts one where you are reading, with the name of the chapter, and you can rename it. They are yours and not of the file, so comics have them too.
- **Tabs.** More files in a window, or a window each: it is in the settings. A tab you are not looking at keeps no pictures in the memory.
- **Your colour.** Seven to choose from, in the settings.
- **Two pages side by side.** With the cover on its own if you like, as a book or a comic wants.
- **Pages, contents, notes and bookmarks.** In a column on the left, one key away and as wide as you pull it.
- **The last files at hand.** With nothing open, the window shows the first pages of the last nine; they are drawn on the spot, and nothing of them is kept on the disk.
- **Links and the way back.** Follow a link to a note, to a page or to the web, which tells its address first; <kbd>Alt</kbd>+<kbd>←</kbd> takes you back where you were.
- **Find, select, copy.** All the matches are marked as the text is read.
- **Rotation.** Turn a scan the right way up, and save a copy that stays so.
- **Protected files.** It asks for the password, and never writes it down.
- **English and Italian.** The window follows the light or dark look of the system, or stays as you choose in the settings.

## How it treats your files

Only your notes go in the file you open, and only when you press <kbd>Ctrl</kbd>+<kbd>S</kbd>: they are added after what is already there, which stays as it was to the last byte. If another program has changed the file in the meantime, Velina does not write over it. What you write in a form always goes in a copy, and so do notes on a signed PDF. Everything saved is read back before it takes its place.

Notes carry no name unless you give one, in the Edit menu. Where the author of a PDF does not allow comments, Velina says so and leaves it alone. Links that would open a file of the computer or start a program do nothing.

What it does not do: change the text or the pages, sign digitally. In forms it does not run JavaScript, so sums and formats made with the usual functions work and scripts of the author's own do not. Forms made for Adobe Reader alone (dynamic XFA) cannot be filled. Filling or turning a signed PDF may make its signature invalid in the copy.

## Install

| System | File | How |
| --- | --- | --- |
| **Linux** | `Velina-<version>-x86_64.AppImage` | One file: make it executable with `chmod +x` and open it. [Gear Lever](https://github.com/mijorus/gearlever) can add it to the menu and keep it up to date, with the `.zsync` file beside it on the release. |
| **Windows** | `Velina-<version>-setup.exe` | Installer, for all users or just for you. It adds Velina to *Open with* for PDF, EPUB, CBZ and CBR files, and leaves the program that opens them now where it is. |
| | `Velina-<version>-windows-x64.7z` | Portable: a single `velina.exe`. Windows 11 opens the archive by itself, Windows 10 needs [7-Zip](https://www.7-zip.org). |
| **macOS** | `Velina-<version>-macos-arm64.zip` | `Velina.app` for Apple Silicon (M1 and later). Unzip it and move it to *Applications*. The first start is refused: open *System Settings → Privacy & Security*, scroll to the line about Velina and press *Open Anyway*, once for each version. |

### macOS, from the Terminal

A file downloaded with `curl` is not marked as coming from the internet, so macOS opens the app without the *Open Anyway* step. Paste this in the Terminal:

```sh
v=0.6.0
curl -fLO "https://github.com/echidistanti/velina/releases/download/v$v/Velina-$v-macos-arm64.zip"
ditto -x -k "Velina-$v-macos-arm64.zip" /Applications
```

The same three lines with a newer version update it.

### Requirements

- *Linux:* 64 bit, as recent as Ubuntu 22.04, with Vulkan or OpenGL. To print, CUPS, which nearly every system has already.
- *Windows:* 10 or 11, 64 bit.
- *macOS:* 12 or later, Apple Silicon.

## Keys

On a Mac it is <kbd>⌘</kbd> in place of <kbd>Ctrl</kbd>, and the last column has the ones that are different.

| | | On a Mac |
| --- | --- | --- |
| <kbd>Ctrl</kbd>+<kbd>O</kbd> | Open | |
| <kbd>Ctrl</kbd>+<kbd>S</kbd> | Save the notes in the file | |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>S</kbd> | Save a copy, noted, filled and turned as it is | |
| <kbd>Ctrl</kbd>+<kbd>P</kbd> | Print | |
| <kbd>F6</kbd> | The tools for the notes | <kbd>⇧</kbd><kbd>⌘</kbd><kbd>A</kbd> |
| <kbd>H</kbd>, <kbd>U</kbd>, <kbd>K</kbd> | Highlight, underline, strike out: the text selected, or what you drag over next | |
| <kbd>N</kbd>, <kbd>T</kbd>, <kbd>D</kbd>, <kbd>E</kbd>, <kbd>I</kbd> | Comment, write on the page, draw, erase, put a picture; <kbd>Esc</kbd> puts the tool down | |
| <kbd>Tab</kbd>, <kbd>Enter</kbd> | From one field or link to the next, and into it | |
| <kbd>Ctrl</kbd>+<kbd>Z</kbd>, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Z</kbd> | Undo and redo what was written, in the notes and in a form | |
| <kbd>Space</kbd>, <kbd>Page Down</kbd>, <kbd>Page Up</kbd> | Read on, and back | |
| <kbd>Ctrl</kbd>+wheel, <kbd>Ctrl</kbd>+<kbd>+</kbd>, <kbd>Ctrl</kbd>+<kbd>-</kbd> | Zoom, as with two fingers on a touchpad | |
| <kbd>Ctrl</kbd>+<kbd>0</kbd>, <kbd>1</kbd>, <kbd>2</kbd> | Actual size, fit the width, whole page | |
| <kbd>Ctrl</kbd>+<kbd>3</kbd>, <kbd>4</kbd> | Two pages side by side, cover on its own | |
| <kbd>Ctrl</kbd>+<kbd>5</kbd> | Change the light of the page | |
| <kbd>Ctrl</kbd>+<kbd>R</kbd>, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>R</kbd> | Rotate right, rotate left | |
| <kbd>Ctrl</kbd>+<kbd>F</kbd>, <kbd>F3</kbd>, <kbd>Shift</kbd>+<kbd>F3</kbd> | Find, next match, previous match | <kbd>⌘</kbd><kbd>F</kbd>, <kbd>⌘</kbd><kbd>G</kbd>, <kbd>⇧</kbd><kbd>⌘</kbd><kbd>G</kbd> |
| <kbd>Alt</kbd>+<kbd>←</kbd>, <kbd>Alt</kbd>+<kbd>→</kbd> | Back and forward between jumps | <kbd>⌘</kbd><kbd>[</kbd>, <kbd>⌘</kbd><kbd>]</kbd> |
| <kbd>Ctrl</kbd>+<kbd>D</kbd> | Put a bookmark, or take it away | |
| <kbd>Ctrl</kbd>+<kbd>Tab</kbd>, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Tab</kbd> | Next tab, previous tab | <kbd>⌃</kbd><kbd>⇥</kbd>, <kbd>⌃</kbd><kbd>⇧</kbd><kbd>⇥</kbd> |
| <kbd>Ctrl</kbd>+<kbd>W</kbd> | Close the tab, and the window with the last | |
| <kbd>F9</kbd> | Pages, contents, notes and bookmarks | <kbd>⌥</kbd><kbd>⌘</kbd><kbd>S</kbd> |
| <kbd>F11</kbd>, twice | Full screen, then the page alone | <kbd>⌃</kbd><kbd>⌘</kbd><kbd>F</kbd> |
| <kbd>F5</kbd> | The page alone at once | <kbd>⇧</kbd><kbd>⌘</kbd><kbd>F</kbd> |

The menus have them all, with the recent files; the size of the text of the window is in the settings.

## Building from source

```sh
cargo build --release    # with Rust 1.95 or later
```

On Debian and Ubuntu, first:

```sh
sudo apt install libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libx11-xcb-dev libfontconfig-dev
```

## Acknowledgements

Pages are drawn, notes written and forms filled by the engine of [PdfCraft](https://github.com/storytold/pdfcraft): see [NOTICE](NOTICE). The window is made with [GPUI](https://www.gpui.rs).

## Author & License

- **Author:** [echidistanti](https://github.com/echidistanti)
- **License:** [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), as you prefer
