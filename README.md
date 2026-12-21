# mdpage

A Markdown file as a page, drawn the way GitHub shows it, for a terminal that
can show images: **kitty + Neovim**.

Neovim cannot draw a page: its text is a grid of cells, one font, one size.
mdpage draws what the grid cannot, as PNG pieces of exactly so many terminal
rows, and gives the text of every row next to them. A buffer shows that text
and scrolls like any buffer; the picture is placed over it and follows the
scroll; `/` search, yank and `:g` work on the text underneath.

```
┌───────────────────────────────┬──────────────────────────────────────┐
│ nvim: README.md               │ nvim: a buffer of the page's rows,   │
│                               │ the pieces of the page over it:      │
│ # anime-levisione             │                 [logo]               │
│ [![CI](…badge.svg)](…)        │           anime-levisione            │
│                               │        CI  version 0.9.0  license      │
│ A keyboard-first anime …      │ A keyboard-first anime browser for …  │
│ ```sh                         │ ┌──────────────────────────────────┐ │
│ cargo install tui             │ │ cargo install tui                │ │
│ ```                           │ └──────────────────────────────────┘ │
└───────────────────────────────┴──────────────────────────────────────┘
```

## What it draws

- Headings at real font sizes, rules under the first two levels, centred
  blocks.
- Paragraphs wrapped at the width of the page, bold, italic, struck text,
  links, inline code on a box.
- Lists (numbered or bulleted, nested, task lists), code blocks in a box,
  tables, quotes, horizontal rules.
- Pictures of any format, side by side when they share a line, SVG logos,
  badges like the ones of shields.io.

It reads Markdown, and the little a page of GitHub adds to it: `<img width>`,
`<div align="center">`, badges as `<!--badge label|message|colour-->`
comments.

## The use case: kitty + Neovim

1. The buffer of a Markdown file is normalized to plain Markdown (badges,
   centred blocks, the width of the pictures kept).
2. `mdpage render` draws it and writes, by a prefix:

   ```
   mdpage render page.md --cols 99 --cell 14x31 --out /tmp/page \
     --font "DejaVu Sans" --mono "JetBrainsMono Nerd Font" \
     --rows-per-piece 50 --map origin.txt

   /tmp/page-1.png …   the pieces, 50 rows each
   /tmp/page.txt       the text of every row: the lines of a buffer
   /tmp/page.map       the line of the file every row shows
   /tmp/page.meta      pieces, rows per piece, rows, width, cell
   ```

   `--cols` and `--cell` are the window: the columns of the kitty window and
   the size of one of its cells in pixels. `--map` is a file with, for every
   line of `page.md`, the line of the source file it comes from; it is what
   lets the page follow the cursor of the real file.
3. A Neovim buffer gets the lines of `page.txt`. It is a buffer: `gg`, `G`,
   `/`, `yy` work on it.
4. Every piece is sent to kitty once, when it first comes into view, and put
   over the window with the kitty graphics protocol, cut by the scroll:

   ```
   <ESC>_Ga=t,f=100,i=<id>,m=1,q=2;<base64 of the PNG, 4096 bytes at a time><ESC>\
   <ESC>_Ga=t,f=100,i=<id>,m=0,q=2;<the rest><ESC>\
   <ESC>_Ga=p,i=<id>,p=<placement>,x=0,y=<rows before the top × cell height>,w=<width>,h=<rows in view × cell height>,z=1,q=2<ESC>\
   ```

   `y` moves with `winline()`: nothing is drawn again to scroll.
5. `page.map` turns the cursor line of the file into the top row of the page,
   as `peek.nvim` follows a buffer.

`vim.ui.img` (Neovim 0.13) sends and places the pieces for you; raw escape
sequences, as above, work on any Neovim.

`--background` is the colour behind the page: the `Normal` background of the
editor, so that the buffer under the picture is not seen.

## One picture

The same, for one picture on its own:

```
mdpage picture-size docs/icon.svg --max-cols 20 --max-rows 10 --cell 14x31
# 10 5

mdpage picture docs/icon.svg --cols 10 --rows 5 --cell 14x31 > logo.png

mdpage badge --label license --message "GPL-3.0-only" --color "#dfb317" \
  --cols 22 --cell 14x31 --font "JetBrainsMono Nerd Font" > badge.png

mdpage heading --text "Usage" --level 2 --cols 30 --rows 2 --cell 14x31 > heading.png
```

`--cell` is the size of a terminal cell in pixels; `picture-size` tells the
cells a picture takes once fitted (never larger than the picture itself, or
than a width the document asks for with `--width`).

## Install

```
cargo install --locked --git https://github.com/k33wee/mdpage
```

Rust 1.92 or newer. The text, the badges and the SVG files use the fonts of
the system; `--font` and `--mono` are font families as `fc-list` names them.

## Layout

The code follows the [Google Rust style guide]. Every module is named after
the type it holds, and `main.rs` only ties them together:

| Module     | What it holds                                                       |
| ---------- | ------------------------------------------------------------------- |
| `cli`      | `Cli`, `Command`: the arguments, and what each asks for             |
| `cell`     | `Cell`: the size of a terminal cell                                 |
| `picture`  | pictures of any format as pixels, `Fit` into a rectangle of cells   |
| `svg`      | the fonts of the system; an SVG document as pixels                  |
| `png`      | a pixmap as PNG                                                     |
| `text`     | the advance of a text in a font                                     |
| `badge`    | `Badge`: a badge of shields.io                                      |
| `heading`  | `Heading`: a heading as GitHub draws it                             |
| `theme`    | `Theme`: the colours of the page                                    |
| `request`  | `Request`: what is to be drawn                                      |
| `inline`   | `Inline`: the words, spaces, pictures and badges of a block         |
| `painter`  | `Painter`: the layout, row by row, and the SVG of every part        |
| `page`     | `Page`: the pieces, the lines, the sources                          |

```
cargo fmt --check && cargo test && cargo clippy --all-targets
```

[Google Rust style guide]: https://google.github.io/styleguide/rustguide.html

## License

MIT
