//! The command line of mdpage.

use std::io::Write;
use std::path::Path;

use anyhow::Context;
use anyhow::Result;
use clap::Parser;
use clap::Subcommand;

use crate::badge::Badge;
use crate::cell::Cell;
use crate::heading::Heading;
use crate::page;
use crate::picture;
use crate::picture::Cells;
use crate::picture::Fit;
use crate::png;
use crate::request::Request;
use crate::theme::Theme;

/// mdpage: the pictures of a Markdown page as PNG of the size of terminal cells.
#[derive(Parser)]
#[command(name = "mdpage", version, about, long_about = None)]
pub(crate) struct Cli {
    #[command(subcommand)]
    command: Command,
}

impl Cli {
    /// What the arguments ask for, written where it asks.
    pub(crate) fn run(&self, out: &mut dyn Write) -> Result<()> {
        self.command.run(out)
    }
}

#[derive(Subcommand)]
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
        #[arg(long, value_enum, default_value_t = Fit::Fit)]
        kind: Fit,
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
    /// `out.txt`, `out.map` and `out.meta`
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

impl Command {
    fn run(&self, output: &mut dyn Write) -> Result<()> {
        match self {
            Command::Picture {
                file,
                cols,
                rows,
                cell,
                kind,
            } => {
                let picture = picture::load(file)?;
                let pixmap =
                    picture::place(&picture, cols * cell.width, rows * cell.height, *kind)?;
                png::write(&pixmap, output)
            }
            Command::PictureSize {
                file,
                max_cols,
                max_rows,
                cell,
                width,
            } => {
                let picture = picture::load(file)?;
                let cells = picture::size_in_cells(
                    &picture,
                    Cells {
                        cols: *max_cols,
                        rows: *max_rows,
                    },
                    *cell,
                    *width,
                );
                writeln!(output, "{} {}", cells.cols, cells.rows)?;
                Ok(())
            }
            Command::Render {
                file,
                cols,
                rows_per_piece,
                cell,
                out: prefix,
                font,
                mono,
                background,
                max_picture_rows,
                map,
            } => {
                let markdown = read_markdown(file)?;
                let base = Path::new(file)
                    .parent()
                    .map_or_else(String::new, |dir| dir.to_string_lossy().to_string());
                let request = Request {
                    markdown: &markdown,
                    base: &base,
                    cell: *cell,
                    cols: *cols,
                    rows_per_piece: *rows_per_piece,
                    font,
                    mono,
                    theme: Theme {
                        background: background.clone(),
                        ..Theme::default()
                    },
                    max_picture_rows: *max_picture_rows,
                    map: read_map(map.as_deref()),
                };
                write_page(&page::render(&request)?, prefix)
            }
            Command::Heading {
                text,
                level,
                cols,
                rows,
                color,
                background,
                cell,
                font,
            } => {
                let heading = Heading {
                    level: *level,
                    cols: *cols,
                    rows: *rows,
                    color: color.clone(),
                    background: background.clone(),
                    cell: *cell,
                    font: font.clone(),
                };
                png::write(&heading.pixmap(text)?, output)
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
                let badge = Badge {
                    label: label.clone(),
                    message: message.clone(),
                    color: color.clone(),
                    label_color: label_color.clone(),
                    cell: *cell,
                    font: font.clone(),
                    cols: *cols,
                };
                png::write(&badge.pixmap()?, output)
            }
        }
    }
}

/// The file as text; `-` is the standard input.
fn read_markdown(file: &str) -> Result<String> {
    let data = picture::read(file)?;
    String::from_utf8(data).with_context(|| format!("{file}: not UTF-8"))
}

/// The map file: a line number on every line.
fn read_map(map: Option<&str>) -> Vec<u32> {
    let Some(map) = map else {
        return Vec::new();
    };
    std::fs::read_to_string(map)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.trim().parse().ok())
        .collect()
}

/// The pieces, the lines, the map and the meta of a page, by its prefix.
fn write_page(page: &page::Page, prefix: &str) -> Result<()> {
    for (index, piece) in page.pieces.iter().enumerate() {
        std::fs::write(format!("{prefix}-{}.png", index + 1), piece)?;
    }
    let lines = join(&page.lines);
    std::fs::write(format!("{prefix}.txt"), lines)?;
    let sources: Vec<String> = page.sources.iter().map(u32::to_string).collect();
    std::fs::write(format!("{prefix}.map"), join(&sources))?;
    let meta = format!(
        "{} {} {} {} {} {}\n",
        page.pieces.len(),
        page.rows_per_piece,
        page.total_rows,
        page.width,
        page.cell.width,
        page.cell.height
    );
    std::fs::write(format!("{prefix}.meta"), meta)?;
    Ok(())
}

/// The lines one under the other, the last one ended too.
fn join(lines: &[String]) -> String {
    let mut text = String::new();
    for line in lines {
        text.push_str(line);
        text.push('\n');
    }
    text
}
