//! mdpage — the pictures of a Markdown page as PNG of the size of terminal cells.
//!
//! A Markdown page drawn by nvim (text in the terminal grid, selectable, scrolled
//! like any buffer) gets its pictures from here: a logo in SVG, a badge like the
//! ones of shields.io, a picture in any format — each fitted into a rectangle
//! of cells, as PNG bytes on stdout.

mod render;

use std::io::{Read, Write};

use anyhow::{Context, Result, bail};
use clap::{Parser, ValueEnum};
use fontdb::{Database, Source};
use image::{DynamicImage, GenericImageView, imageops::FilterType};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{Options, Tree};

/// A size in pixels.
#[derive(Clone, Copy, Debug)]
struct Cell {
    width: u32,
    height: u32,
}

impl std::str::FromStr for Cell {
    type Err = String;
    fn from_str(text: &str) -> std::result::Result<Self, Self::Err> {
        let (w, h) = text
            .split_once(['x', 'X', '*'])
            .ok_or_else(|| format!("a cell is `WIDTHxHEIGHT` in pixels, not `{text}`"))?;
        let parse = |t: &str| t.trim().parse::<u32>().map_err(|e| e.to_string());
        Ok(Cell {
            width: parse(w)?,
            height: parse(h)?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Kind {
    /// Fitted into the rectangle, left and top aligned, on a transparent canvas
    Fit,
    /// Stretched to the rectangle
    Fill,
}

#[derive(Parser)]
#[command(name = "mdpage", version, about, long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(clap::Subcommand)]
enum Command {
    /// A picture (PNG, JPEG, GIF, WebP, SVG…) fitted into `cols`×`rows` cells
    Picture {
        /// The file
        file: String,
        /// Columns of the rectangle
        #[arg(long)]
        cols: u32,
        /// Rows of the rectangle
        #[arg(long)]
        rows: u32,
        /// The size of a terminal cell, in pixels
        #[arg(long)]
        cell: Cell,
        /// How the picture meets the rectangle
        #[arg(long, value_enum, default_value_t = Kind::Fit)]
        kind: Kind,
    },
    /// The size a picture wants, in cells, when fitted into `max-cols` columns
    #[command(name = "picture-size")]
    PictureSize {
        /// The file
        file: String,
        /// The most columns it may take
        #[arg(long)]
        max_cols: u32,
        /// The most rows it may take
        #[arg(long)]
        max_rows: u32,
        /// The size of a terminal cell, in pixels
        #[arg(long)]
        cell: Cell,
        /// A width asked for by the document, in pixels
        #[arg(long)]
        width: Option<u32>,
    },
    /// The whole page of a Markdown file: PNG pieces of `rows-per-piece` rows,
    /// the lines of every row (for the buffer under it), in `out-1.png`…,
    /// `out.txt` and `out.meta`
    Render {
        /// The Markdown file
        file: String,
        /// Columns of the page
        #[arg(long)]
        cols: u32,
        /// Rows of every piece
        #[arg(long, default_value_t = 200)]
        rows_per_piece: u32,
        /// The size of a terminal cell, in pixels
        #[arg(long)]
        cell: Cell,
        /// The path prefix of the pieces, of the lines and of the meta
        #[arg(long)]
        out: String,
        /// The family of the font of the text (a sans, as on a page)
        #[arg(long, default_value = "DejaVu Sans")]
        font: String,
        /// The family of the font of code (that of the terminal)
        #[arg(long, default_value = "DejaVu Sans Mono")]
        mono: String,
        /// The colour behind the page, `#rrggbb`
        #[arg(long, default_value = "#0d1117")]
        background: String,
        /// The most rows a picture takes
        #[arg(long, default_value_t = 30)]
        max_picture_rows: u32,
        /// A file with, for every line of the Markdown, the line of the file it
        /// comes from (so that a buffer of the file can be followed in the page)
        #[arg(long)]
        map: Option<String>,
    },
    /// A heading as GitHub draws it: a bigger font on `rows` cells, a rule
    /// under the first two levels, as wide as the page
    Heading {
        /// The text
        #[arg(long)]
        text: String,
        /// 1 to 6
        #[arg(long)]
        level: u32,
        /// Columns of the page
        #[arg(long)]
        cols: u32,
        /// Rows it takes
        #[arg(long)]
        rows: u32,
        /// The colour of the text, `#rrggbb`
        #[arg(long, default_value = "#f0f6fc")]
        color: String,
        /// The colour behind, `#rrggbb` (the text of the line stays under it)
        #[arg(long, default_value = "#0d1117")]
        background: String,
        /// The size of a terminal cell, in pixels
        #[arg(long)]
        cell: Cell,
        /// The family of the font of the terminal
        #[arg(long, default_value = "DejaVu Sans")]
        font: String,
    },
    /// A badge like the ones of shields.io, one cell tall, as wide as its text
    Badge {
        /// The left part
        #[arg(long)]
        label: String,
        /// The right part (empty for none)
        #[arg(long, default_value = "")]
        message: String,
        /// The colour of the right part, `#rrggbb`
        #[arg(long, default_value = "#44cc11")]
        color: String,
        /// The colour of the left part, `#rrggbb`
        #[arg(long, default_value = "#555555")]
        label_color: String,
        /// The size of a terminal cell, in pixels
        #[arg(long)]
        cell: Cell,
        /// The family of the font of the terminal
        #[arg(long, default_value = "DejaVu Sans")]
        font: String,
        /// The columns of the text the badge covers (the widest of the two)
        #[arg(long)]
        cols: u32,
    },
}

fn main() {
    let cli = Cli::parse();
    let out = std::io::stdout();
    let mut out = out.lock();
    match run(&cli.command, &mut out) {
        Ok(()) => {}
        Err(error) => {
            eprintln!("mdpage: {error:#}");
            std::process::exit(1);
        }
    }
}

fn run(command: &Command, out: &mut dyn Write) -> Result<()> {
    match command {
        Command::Picture {
            file,
            cols,
            rows,
            cell,
            kind,
        } => {
            let width = cols * cell.width;
            let height = rows * cell.height;
            let picture = load(file, *cell)?;
            let pixmap = place(&picture, width, height, *kind == Kind::Fill);
            write_png(&pixmap, out)
        }
        Command::PictureSize {
            file,
            max_cols,
            max_rows,
            cell,
            width,
        } => {
            let picture = load(file, *cell)?;
            let (iw, ih) = (picture.width() as f64, picture.height() as f64);
            let wanted = width.map(|w| w as f64).unwrap_or(iw);
            // as the document asks, never larger than the picture or the room
            let scale = wanted.min(iw).min(*max_cols as f64 * cell.width as f64) / iw;
            let (w, h) = (iw * scale, ih * scale);
            let h = h.min(*max_rows as f64 * cell.height as f64);
            writeln!(
                out,
                "{} {}",
                (w / cell.width as f64).ceil().max(1.0) as u32,
                (h / cell.height as f64).ceil().max(1.0) as u32
            )?;
            Ok(())
        }
        Command::Render {
            file,
            cols,
            rows_per_piece,
            cell,
            out,
            font,
            mono,
            background,
            max_picture_rows,
            map,
        } => {
            let markdown =
                String::from_utf8(read(file)?).with_context(|| format!("{file}: not UTF-8"))?;
            let base = std::path::Path::new(file)
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            let request = render::Request {
                markdown: &markdown,
                base: &base,
                cell: (cell.width, cell.height),
                cols: *cols,
                rows_per_piece: *rows_per_piece,
                font,
                mono,
                theme: render::Theme {
                    background: background.clone(),
                    ..Default::default()
                },
                max_picture_rows: *max_picture_rows,
                map: map
                    .as_ref()
                    .map(|path| {
                        std::fs::read_to_string(path)
                            .unwrap_or_default()
                            .lines()
                            .filter_map(|l| l.trim().parse().ok())
                            .collect()
                    })
                    .unwrap_or_default(),
            };
            let page = render::render(&request)?;
            for (index, piece) in page.pieces.iter().enumerate() {
                std::fs::write(format!("{out}-{}.png", index + 1), piece)?;
            }
            let mut text = String::new();
            for line in &page.lines {
                text.push_str(line);
                text.push('\n');
            }
            std::fs::write(format!("{out}.txt"), text)?;
            let mut map_text = String::new();
            for line in &page.sources {
                map_text.push_str(&line.to_string());
                map_text.push('\n');
            }
            std::fs::write(format!("{out}.map"), map_text)?;
            std::fs::write(
                format!("{out}.meta"),
                format!(
                    "{} {} {} {} {} {}\n",
                    page.pieces.len(),
                    page.rows_per_piece,
                    page.total_rows,
                    page.width,
                    page.cell.0,
                    page.cell.1
                ),
            )?;
            Ok(())
        }
        Command::Heading {
            text,
            level,
            cols,
            rows,
            cell,
            color,
            background,
            font,
        } => {
            let pixmap = heading(text, *level, *cols, *rows, *cell, color, background, font)?;
            write_png(&pixmap, out)
        }
        Command::Badge {
            label,
            message,
            color,
            label_color,
            cell,
            font,
            cols,
        } => {
            let pixmap = badge(label, message, color, label_color, *cell, font, *cols)?;
            write_png(&pixmap, out)
        }
    }
}

fn read(file: &str) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    if file == "-" {
        std::io::stdin().read_to_end(&mut data)?;
    } else {
        data = std::fs::read(file).with_context(|| format!("cannot read {file}"))?;
    }
    Ok(data)
}

/// A picture of any format as pixels; SVG included.
fn load(file: &str, cell: Cell) -> Result<DynamicImage> {
    let data = read(file)?;
    load_bytes(&data, file)
}

/// The pixels of the bytes of a picture of any format; SVG included.
fn load_bytes(data: &[u8], file: &str) -> Result<DynamicImage> {
    if is_svg(&data) {
        return svg(&data);
    }
    image::guess_format(&data)
        .with_context(|| format!("{}: the image format could not be determined", file))?;
    // (of a GIF: the first frame)
    let picture =
        image::load_from_memory(&data).with_context(|| format!("{file}: cannot decode"))?;
    Ok(picture)
}

fn is_svg(data: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&data[..data.len().min(1024)]);
    head.trim_start().starts_with("<svg")
        || head.trim_start().starts_with("<?xml") && head.contains("<svg")
}

fn fonts() -> Database {
    let mut db = Database::new();
    db.load_system_fonts();
    db
}

fn svg(data: &[u8]) -> Result<DynamicImage> {
    let mut options = Options::default();
    options.fontdb = std::sync::Arc::new(fonts());
    let tree = Tree::from_data(data, &options).context("the SVG cannot be read")?;
    let size = tree.size();
    let mut pixmap =
        Pixmap::new(size.width() as u32, size.height() as u32).context("the SVG has no size")?;
    resvg::render(&tree, Transform::identity(), &mut pixmap.as_mut());
    Ok(DynamicImage::ImageRgba8(image::RgbaImage::from_fn(
        pixmap.width(),
        pixmap.height(),
        |x, y| {
            let p = pixmap.pixel(x, y).unwrap();
            image::Rgba([p.red(), p.green(), p.blue(), p.alpha()])
        },
    )))
}

/// A picture on a transparent canvas of the rectangle.
fn place(picture: &DynamicImage, width: u32, height: u32, fill: bool) -> Pixmap {
    let (iw, ih) = picture.dimensions();
    let (w, h) = if fill || iw == 0 || ih == 0 {
        (width, height)
    } else {
        let scale = (width as f64 / iw as f64)
            .min(height as f64 / ih as f64)
            .min(1.0);
        (
            ((iw as f64 * scale).round() as u32).max(1),
            ((ih as f64 * scale).round() as u32).max(1),
        )
    };
    let resized = picture
        .resize_exact(w, h, FilterType::Lanczos3)
        .into_rgba8();
    let mut canvas =
        image::RgbaImage::from_pixel(width.max(w), height.max(h), image::Rgba([0, 0, 0, 0]));
    image::imageops::replace(&mut canvas, &resized, 0, 0);
    let mut pixmap = Pixmap::new(canvas.width(), canvas.height()).unwrap();
    pixmap.data_mut().copy_from_slice(&canvas.into_raw());
    pixmap
}

fn write_png(pixmap: &Pixmap, out: &mut dyn Write) -> Result<()> {
    let png = pixmap.encode_png()?;
    out.write_all(&png)?;
    out.flush()?;
    Ok(())
}

/// The advance of a text in pixels, with the first font of a family.
fn advance(text: &str, font: &str, px: f32) -> f32 {
    let db = fonts();
    let id = db.query(&fontdb::Query {
        families: &[fontdb::Family::Name(font.into())],
        ..Default::default()
    });
    let Some((Source::File(path), _)) = id.and_then(|id| db.face_source(id)) else {
        return text.chars().count() as f32 * px * 0.6;
    };
    let Ok(data) = std::fs::read(path) else {
        return text.chars().count() as f32 * px * 0.6;
    };
    let Some(face) = ttf_parser::Face::parse(&data, 0).ok() else {
        return text.chars().count() as f32 * px * 0.6;
    };
    let upem = face.units_per_em() as f32;
    text.chars()
        .filter_map(|ch| face.glyph_index(ch))
        .map(|id| face.glyph_hor_advance(id).unwrap_or(0) as f32 * px / upem)
        .sum::<f32>()
        + text
            .chars()
            .filter(|c| face.glyph_index(*c).is_none())
            .count() as f32
            * px
            * 0.6
}

/// A badge as shields.io draws it: a rounded label and a coloured value.
fn badge(
    label: &str,
    message: &str,
    color: &str,
    label_color: &str,
    cell: Cell,
    font: &str,
    cols: u32,
) -> Result<Pixmap> {
    if !color.starts_with('#')
        || color.len() != 7
        || !label_color.starts_with('#')
        || label_color.len() != 7
    {
        bail!("a colour is `#rrggbb`");
    }
    let h = cell.height;
    let fs = (h as f32 * 0.62).round();
    let pad = (h as f32 * 0.3).round();
    // as wide as the text it covers, so that it lands on its cells
    let width = cols * cell.width;
    let lw = advance(label, font, fs).ceil();
    let (lw, mw) = if message.is_empty() {
        (width as f32 - 2.0 * pad, 0.0)
    } else {
        (lw, (width as f32 - 2.0 * pad - lw).max(0.0))
    };
    let light = luminance(color) > 0.66;
    let ink = if light { "#000" } else { "#fff" };
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{h}\" viewBox=\"0 0 {width} {h}\">\
<clipPath id=\"r\"><rect width=\"{width}\" height=\"{h}\" rx=\"{rx}\"/></clipPath>\
<g clip-path=\"url(#r)\"><rect width=\"{width}\" height=\"{h}\" fill=\"{label_color}\"/>",
        rx = (h as f32 * 0.18).round()
    );
    if mw > 0.0 {
        svg += &format!(
            "<rect x=\"{}\" width=\"{}\" height=\"{h}\" fill=\"{color}\"/>",
            pad + lw,
            width as f32 - pad - lw
        ); // to the end of its cells
    }
    svg += &format!(
        "<text x=\"{pad}\" y=\"{}\" dominant-baseline=\"central\" font-family=\"{font}\" font-size=\"{fs}\" font-weight=\"600\" fill=\"#fff\">{label}</text>",
        h as f32 / 2.0
    );
    if mw > 0.0 {
        svg += &format!(
            "<text x=\"{}\" y=\"{}\" dominant-baseline=\"central\" font-family=\"{font}\" font-size=\"{fs}\" font-weight=\"600\" fill=\"{ink}\">{message}</text>",
            pad + lw + (h as f32 * 0.25).round(),
            h as f32 / 2.0
        );
    }
    svg += "</g></svg>";
    let mut options = Options::default();
    options.fontdb = std::sync::Arc::new(fonts());
    let tree = Tree::from_str(&svg, &options)?;
    let mut pixmap = Pixmap::new(width, h).context("the badge has no size")?;
    resvg::render(&tree, Transform::identity(), &mut pixmap.as_mut());
    Ok(pixmap)
}

/// A heading: the text in a font as tall as its rows, with a rule under the
/// first two levels.
fn heading(
    text: &str,
    level: u32,
    cols: u32,
    rows: u32,
    cell: Cell,
    color: &str,
    font: &str,
    background: &str,
) -> Result<Pixmap> {
    let (width, height) = (cols * cell.width, rows * cell.height);
    let factor = match level {
        1 => 2.0,
        2 => 1.5,
        3 => 1.15,
        _ => 1.0,
    };
    let fs = factor * cell.height as f32 * 0.78;
    let baseline = height as f32 - (height as f64 - fs as f64).max(0.0) as f32 / 2.0 - fs * 0.2;
    let rule = if level <= 2 {
        format!(
            "<rect x=\"0\" y=\"{}\" width=\"{width}\" height=\"1\" fill=\"#3d444d\"/>",
            height - 1
        )
    } else {
        String::new()
    };
    let back = format!("<rect width=\"{width}\" height=\"{height}\" fill=\"{background}\"/>");
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\">{back}{rule}<text x=\"0\" y=\"{baseline}\" font-family=\"{font}\" font-size=\"{fs}\" font-weight=\"700\" fill=\"{color}\">{text}</text></svg>"
    );
    let mut options = Options::default();
    options.fontdb = std::sync::Arc::new(fonts());
    let tree = Tree::from_str(&svg, &options)?;
    let mut pixmap = Pixmap::new(width, height).context("the heading has no size")?;
    resvg::render(&tree, Transform::identity(), &mut pixmap.as_mut());
    Ok(pixmap)
}

fn luminance(color: &str) -> f32 {
    let channel =
        |at: usize| u32::from_str_radix(&color[at..at + 2], 16).unwrap_or(0) as f32 / 255.0;
    0.2126 * channel(1) + 0.7152 * channel(3) + 0.0722 * channel(5)
}
