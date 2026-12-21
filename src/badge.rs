//! A badge like the ones of shields.io: a rounded label and a coloured value.

use anyhow::Result;
use resvg::tiny_skia::Pixmap;

use crate::cell::Cell;
use crate::svg;
use crate::text::advance;

/// What a badge says, and how it is drawn.
#[derive(Debug)]
pub(crate) struct Badge {
    /// The left part.
    pub label: String,
    /// The right part; empty for none.
    pub message: String,
    /// The colour of the right part, `#rrggbb`.
    pub color: String,
    /// The colour of the left part, `#rrggbb`.
    pub label_color: String,
    pub cell: Cell,
    /// The family of the font of the terminal.
    pub font: String,
    /// The columns of the text the badge covers (the widest of the two): the
    /// badge is exactly that wide, so that it lands on its cells.
    pub cols: u32,
}

impl Badge {
    /// One cell tall, as wide as its columns.
    pub(crate) fn pixmap(&self) -> Result<Pixmap> {
        use std::fmt::Write;
        if !is_colour(&self.color) || !is_colour(&self.label_color) {
            anyhow::bail!("a colour is `#rrggbb`");
        }
        let height = self.cell.height;
        let font_size = (height as f32 * 0.62).round();
        let pad = (height as f32 * 0.3).round();
        let width = self.cols * self.cell.width;
        let label_width = advance(&self.label, &self.font, font_size).ceil();
        // the label takes what the message leaves
        let (label_width, message_width) = if self.message.is_empty() {
            (width as f32 - 2.0 * pad, 0.0)
        } else {
            (
                label_width,
                (width as f32 - 2.0 * pad - label_width).max(0.0),
            )
        };
        let ink = if is_light(&self.color) {
            "#000"
        } else {
            "#fff"
        };
        let text = |x: f32, fill: &str, text: &str| {
            format!(
                "<text x=\"{x}\" y=\"{}\" dominant-baseline=\"central\" font-family=\"{}\" \
font-size=\"{font_size}\" font-weight=\"600\" fill=\"{fill}\">{text}</text>",
                height as f32 / 2.0,
                svg::escape(&self.font),
            )
        };
        let mut svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" \
viewBox=\"0 0 {width} {height}\">\
<clipPath id=\"r\"><rect width=\"{width}\" height=\"{height}\" rx=\"{}\"/></clipPath>\
<g clip-path=\"url(#r)\"><rect width=\"{width}\" height=\"{height}\" fill=\"{}\"/>",
            (height as f32 * 0.18).round(),
            self.label_color,
        );
        if message_width > 0.0 {
            // to the end of its cells
            write!(
                svg,
                "<rect x=\"{}\" width=\"{}\" height=\"{height}\" fill=\"{}\"/>",
                pad + label_width,
                width as f32 - pad - label_width,
                self.color,
            )?;
        }
        write!(svg, "{}", text(pad, "#fff", &svg::escape(&self.label)))?;
        if message_width > 0.0 {
            let x = pad + label_width + (height as f32 * 0.25).round();
            write!(svg, "{}", text(x, ink, &svg::escape(&self.message)))?;
        }
        svg.push_str("</g></svg>");
        svg::draw(&svg, width, height, "badge")
    }
}

fn is_colour(color: &str) -> bool {
    color.starts_with('#') && color.len() == 7
}

/// Whether a `#rrggbb` colour is light, for dark text on it.
fn is_light(color: &str) -> bool {
    let channel =
        |at: usize| u32::from_str_radix(&color[at..at + 2], 16).unwrap_or(0) as f32 / 255.0;
    0.2126 * channel(1) + 0.7152 * channel(3) + 0.0722 * channel(5) > 0.66
}
