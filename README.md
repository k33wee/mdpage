# mdpage

The page of a Markdown file as PNG of the size of terminal cells.

A Markdown page drawn by [nvim](https://neovim.io) — text in the terminal
grid, selectable, scrolled like any buffer — gets what the grid cannot draw
from here:

- the **whole page** laid out and drawn as GitHub shows it, in pieces of rows:
  real font sizes, rules, tables, code boxes, pictures side by side, SVG logos,
  badges like the ones of shields.io; next to every piece, the text of its
  rows, for the buffer under the picture;
- a **logo** in SVG (any format `image` reads, too: PNG, JPEG, GIF, WebP),
- a **badge** like the ones of shields.io, drawn from a label, a message and a
  colour,
- each fitted into a rectangle of cells, as PNG bytes on stdout.

```
mdpage render README.md --cols 99 --cell 14x31 --out /tmp/page \
  --font "DejaVu Sans" --mono "JetBrainsMono Nerd Font" --rows-per-piece 50 --map lines.txt
# /tmp/page-1.png …  the pieces, 50 rows each
# /tmp/page.txt     the text of every row
# /tmp/page.map     the line of the file every row shows (`--map`: for every
#                   line of the Markdown, the line of the file it comes from)
# /tmp/page.meta    pieces, rows per piece, rows, width, cell

mdpage picture-size docs/icon.svg --max-cols 20 --max-rows 10 --cell 14x31
# 10 5

mdpage picture docs/icon.svg --cols 10 --rows 5 --cell 14x31 > logo.png

mdpage badge --label license --message "GPL-3.0-only" --color "#dfb317" \
  --cols 22 --cell 14x31 --font "JetBrainsMono Nerd Font" > badge.png
```

`--cell` is the size of a terminal cell in pixels; `picture-size` tells the
cells a picture takes once fitted (never larger than the picture itself, or
than a width the document asks for with `--width`).

## Install

```
cargo install --locked --git https://github.com/k33wee/mdpage
```

Rust 1.92 or newer. The text, the badges and the SVG files use the fonts of
the system.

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
cargo fmt --check && cargo test && cargo clippy
```

[Google Rust style guide]: https://google.github.io/styleguide/rustguide.html

## Used by

`~/.config/nvim/lua/config/markdown_page.lua` (the `<leader>mp` preview): the
page, in pieces. `~/.config/nvim/lua/config/markdown_images.lua` (the page as
text): pictures of every format, the badges, the logos.

## License

MIT
