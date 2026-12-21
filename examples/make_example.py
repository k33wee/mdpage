#!/usr/bin/env python3
"""The pictures of the example page of the README, and the pictures of the README.

Made up for it: the logo, two screenshots, and the image that shows the buffer
of a Markdown file next to the page mdpage draws of it.

    mdpage render examples/starlog.md --cols 80 --cell 14x31 --out examples/build/page \\
        --font "DejaVu Sans" --mono "JetBrainsMono Nerd Font" --rows-per-piece 50
    python3 examples/make_example.py
"""

import pathlib
import subprocess

from PIL import Image, ImageDraw, ImageFont

HERE = pathlib.Path(__file__).parent
DOCS = HERE / "docs"
BUILD = HERE / "build"
CELL = (14, 31)
COLS = 80
BACKGROUND = "#0d1117"
TEXT = "#f0f6fc"
MUTED = "#9198a1"
BORDER = "#3d444d"
MONO = "/usr/share/fonts/JetBrainsMono/JetBrainsMonoNerdFont-Regular.ttf"


def logo():
    """A planet with a ring, on a rounded square: the mark of the example."""
    svg = f'''<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96" viewBox="0 0 96 96">
<rect width="96" height="96" rx="22" fill="{BACKGROUND}"/>
<circle cx="48" cy="48" r="21" fill="#7ee0a3"/>
<path d="M27 48a21 21 0 0 1 42 0z" fill="#3fb950" opacity=".6"/>
<ellipse cx="48" cy="50" rx="40" ry="11" fill="none" stroke="#dfb317" stroke-width="4" transform="rotate(-18 48 50)"/>
<circle cx="80" cy="20" r="2.5" fill="#f0f6fc"/>
<circle cx="14" cy="76" r="1.8" fill="#f0f6fc"/>
</svg>'''
    (DOCS / "logo.svg").write_text(svg)


def terminal(path, size, services):
    """A window with services in it, their last lines and a bar per service."""
    image = Image.new("RGB", size, "#010409")
    draw = ImageDraw.Draw(image)
    title = ImageFont.truetype(MONO, 14)
    line = ImageFont.truetype(MONO, 13)
    radius = 10
    draw.rounded_rectangle((0, 0, size[0] - 1, size[1] - 1), radius, fill="#0d1117", outline=BORDER)
    draw.text((16, 12), "starlog  ·  app.log", font=title, fill=MUTED)
    draw.line((0, 36, size[0], 36), fill=BORDER)
    colours = {"web": "#4493f8", "worker": "#a371f7", "db": "#3fb950"}
    pad = 14
    width = (size[0] - pad * (len(services) + 1)) // len(services)
    for index, service in enumerate(services):
        x = pad + index * (width + pad)
        draw.text((x, 50), service, font=title, fill=colours[service])
        draw.text((x + width - 110, 50), f"{1200 - index * 310} lines/s", font=line, fill=MUTED)
        for row in range(9):
            level = ("INFO", "GET", "OK", "WARN")[row % 4] if service == "web" else ("INFO", "OK", "INFO", "WARN")[row % 4]
            colour = "#9198a1" if level != "WARN" else "#dfb317"
            draw.text((x, 74 + row * 20), f"{level:5} request #{index * 9 + row} handled in 1{row} ms", font=line, fill=colour)
        top = 74 + 9 * 20 + 8
        for row in range(5):
            length = (width - 6) * (0.35 + 0.5 * ((row * 7 + index * 3) % 5) / 4)
            draw.rectangle((x, top + row * 12, x + length, top + row * 12 + 7), fill=colours[service])
    draw.line((0, size[1] - 26, size[0], size[1] - 26), fill=BORDER)
    footer = "  1,204,318 lines   / search   f filter   space follow"
    while draw.textlength(footer, font=line) > size[0] - 24:
        footer = "  " + footer.split("   ", 1)[1] if "   " in footer[2:] else "  " + footer.split(" ", 1)[1]
    draw.text((16, size[1] - 21), footer, font=line, fill=MUTED)
    image.save(DOCS / path)


def page_pieces():
    """The pieces of the page, one under the other."""
    meta = (BUILD / "page.meta").read_text().split()
    pieces, rows_per_piece, rows = int(meta[0]), int(meta[1]), int(meta[2])
    images = [Image.open(BUILD / f"page-{index}.png").convert("RGB") for index in range(1, pieces + 1)]
    text = ImageFont.truetype(MONO, 13)
    page = Image.new("RGB", (images[0].width, rows * CELL[1]), BACKGROUND)
    for index, image in enumerate(images):
        page.paste(image, (0, index * rows_per_piece * CELL[1]))
    return page, text


def buffer(source, rows, width):
    """The file in an editor: line numbers, then its lines."""
    gutter = 4 * CELL[0]
    image = Image.new("RGB", (gutter + width * CELL[0], rows * CELL[1]), BACKGROUND)
    draw = ImageDraw.Draw(image)
    text = ImageFont.truetype(MONO, 13)
    for index, line in enumerate(source[:rows]):
        y = index * CELL[1] + (CELL[1] - 13) // 2 - 1
        number = f"{index + 1}"
        draw.text((gutter - 26 - draw.textlength(number, font=text), y), number, font=text, fill="#6e7681")
        draw.text((gutter, y), line[:width], font=text, fill=TEXT)
    return image


def side_by_side(page, text):
    """The README's picture: the buffer on the left, the page on the right."""
    rows = 44
    source = (HERE / "starlog.md").read_text().split("\n")
    # the comments at the top are for the reader of the file, not of the picture
    start = next(index for index, line in enumerate(source) if line == "<!--center-->")
    left = buffer(source[start:], rows, COLS - 8)
    right = page.crop((0, 0, page.width, rows * CELL[1]))
    top = 30
    image = Image.new("RGB", (left.width + 1 + right.width, rows * CELL[1] + top), "#000000")
    draw = ImageDraw.Draw(image)
    draw.rectangle((0, 0, image.width, top), fill="#0a0d12")
    draw.text((left.width // 2 - 40, 8), "nvim  ·  starlog.md", font=text, fill=MUTED)
    draw.text((left.width + right.width // 2 - 56, 8), "mdpage  ·  the page", font=text, fill=MUTED)
    draw.line((left.width, 0, left.width, image.height), fill=BORDER)
    image.paste(left, (0, top))
    image.paste(right, (left.width + 1, top))
    image.save(DOCS / "buffer-and-page.png")


def main():
    DOCS.mkdir(exist_ok=True)
    BUILD.mkdir(exist_ok=True)
    # the pictures first: the page holds them
    logo()
    terminal("terminal.png", (800, 340), ["web", "worker", "db"])
    terminal("detail.png", (300, 520), ["web"])
    subprocess.run(
        ["cargo", "run", "--release", "--", "render", str(HERE / "starlog.md"),
         "--cols", str(COLS), "--cell", f"{CELL[0]}x{CELL[1]}", "--out", str(BUILD / "page"),
         "--font", "DejaVu Sans", "--mono", "JetBrainsMono Nerd Font", "--rows-per-piece", "50"],
        cwd=HERE.parent, check=True, stdout=subprocess.DEVNULL,
    )
    page, _ = page_pieces()
    page.save(DOCS / "page.png")
    _, text = page_pieces()
    side_by_side(page, text)


if __name__ == "__main__":
    main()
