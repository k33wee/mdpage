# mdpage

The pictures of a Markdown page as PNG of the size of terminal cells.

A Markdown page drawn by [nvim](https://neovim.io) — text in the terminal
grid, selectable, scrolled like any buffer, pictures with `vim.ui.img` — gets
its pictures from here:

- a logo in **SVG** (any format `image` reads, too: PNG, JPEG, GIF, WebP),
- a **badge** like the ones of shields.io, drawn from a label, a message and
  a colour,
- each fitted into a rectangle of cells, as PNG bytes on stdout.

```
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

Rust 1.92 or newer. The badges and the SVG files use the fonts of the system.

## Used by

`~/.config/nvim/lua/config/markdown_images.lua` (the `markdown_preview`
page): pictures of every format, the badges, the logos.

## License

MIT
