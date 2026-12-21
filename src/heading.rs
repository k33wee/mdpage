//! A heading as GitHub draws it: a bigger font on its cells, a rule under the
//! first two levels.

use anyhow::Result;
use resvg::tiny_skia::Pixmap;

use crate::cell::Cell;
use crate::svg;

/// A heading of the page, drawn on its own.
#[derive(Debug)]
pub(crate) struct Heading {
    /// 1 to 6.
    pub level: u32,
    pub cols: u32,
    /// The rows it takes.
    pub rows: u32,
    /// The colour of the text, `#rrggbb`.
    pub color: String,
    /// The colour behind, `#rrggbb`.
    pub background: String,
    pub cell: Cell,
    /// The family of the font.
    pub font: String,
}

impl Heading {
    /// As wide as its columns, as tall as its rows.
    pub(crate) fn pixmap(&self, text: &str) -> Result<Pixmap> {
        let (width, height) = (self.cols * self.cell.width, self.rows * self.cell.height);
        let factor = match self.level {
            1 => 2.0,
            2 => 1.5,
            3 => 1.15,
            _ => 1.0,
        };
        let font_size = factor * self.cell.height as f32 * 0.78;
        let baseline = height as f32
            - (height as f64 - font_size as f64).max(0.0) as f32 / 2.0
            - font_size * 0.2;
        // GitHub's rule under the first two levels
        let rule = if self.level <= 2 {
            format!(
                "<rect x=\"0\" y=\"{}\" width=\"{width}\" height=\"1\" fill=\"#3d444d\"/>",
                height - 1
            )
        } else {
            String::new()
        };
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\">\
<rect width=\"{width}\" height=\"{height}\" fill=\"{}\"/>{rule}\
<text x=\"0\" y=\"{baseline}\" font-family=\"{}\" font-size=\"{font_size}\" font-weight=\"700\" \
fill=\"{}\">{}</text></svg>",
            self.background,
            svg::escape(&self.font),
            self.color,
            svg::escape(text),
        );
        svg::draw(&svg, width, height, "heading")
    }
}
