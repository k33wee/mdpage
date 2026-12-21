//! mdpage: the pictures of a Markdown page as PNG of the size of terminal cells.
//!
//! A Markdown page drawn by nvim (text in the terminal grid, selectable, scrolled
//! like any buffer) gets its pictures from here: a whole page laid out and
//! drawn as GitHub shows it, in pieces of rows; a logo in SVG; a badge like the
//! ones of shields.io; a picture in any format. Each is fitted into a
//! rectangle of cells, as PNG bytes.

mod badge;
mod cell;
mod cli;
mod heading;
mod inline;
mod page;
mod painter;
mod picture;
mod png;
mod request;
mod svg;
mod text;
mod theme;

use clap::Parser;

fn main() {
    let cli = cli::Cli::parse();
    let mut out = std::io::stdout().lock();
    if let Err(error) = cli.run(&mut out) {
        eprintln!("mdpage: {error:#}");
        std::process::exit(1);
    }
}
