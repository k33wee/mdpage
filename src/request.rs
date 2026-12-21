use crate::cell::Cell;
use crate::theme::Theme;

/// What is to be drawn: a Markdown document and how.
#[derive(Debug)]
pub(crate) struct Request<'input> {
    pub markdown: &'input str,
    /// The directory the pictures of the document are relative to.
    pub base: &'input str,
    pub cell: Cell,
    pub cols: u32,
    pub rows_per_piece: u32,
    /// The family of the font of the text (a sans, as on a page).
    pub font: &'input str,
    /// The family of the font of code (that of the terminal).
    pub mono: &'input str,
    pub theme: Theme,
    pub max_picture_rows: u32,
    /// For every line of the markdown, the line of the file it comes from (0 for none).
    pub map: Vec<u32>,
}
