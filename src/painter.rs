//! The layout of the page: every block takes its rows, and the SVG of what it
//! draws is kept with the rows it covers.

use std::collections::HashMap;

use fontdb::Family;
use fontdb::Query;
use fontdb::Weight as FontWeight;
use pulldown_cmark::{Event, HeadingLevel, Tag, TagEnd};
use ttf_parser::Face;

use crate::inline;
use crate::inline::Inline;
use crate::inline::List;
use crate::inline::Picture;
use crate::inline::Style;
use crate::inline::Weight;
use crate::inline::Word;
use crate::picture;
use crate::request::Request;
use crate::svg::escape;
use crate::svg::fonts;

/// A part of the SVG of the page, with the rows of the page it covers.
pub(crate) struct Element {
    pub first_row: u32,
    /// The row after the last one it covers.
    pub end_row: u32,
    pub svg: String,
}

/// What the width of a text depends on: its key in the cache.
#[derive(Clone, PartialEq, Eq, Hash)]
struct TextKey {
    family: String,
    bold: bool,
    tenths: u32,
    text: String,
}

/// A picture read for the page: its PNG and its size in pixels.
struct LoadedPicture {
    png: Vec<u8>,
    width: u32,
    height: u32,
}

/// Lays the document out row by row and writes the SVG of every part of it.
pub(crate) struct Painter<'request> {
    request: &'request Request<'request>,
    pub(crate) lines: Vec<String>,
    /// The SVG of the page, by the rows it covers.
    pub(crate) body: Vec<Element>,
    /// The widths of texts, by what they depend on.
    widths: HashMap<TextKey, f32>,
    pub(crate) lists: Vec<List>,
    /// Where each open block quote starts.
    pub(crate) quote_from: Vec<f32>,
    pub(crate) centered: bool,
    /// A marker waiting for the first line of its item.
    pub(crate) marker: Option<String>,
    /// The rows drawn so far.
    pub(crate) rows: u32,
    /// The line of the markdown being drawn.
    pub(crate) source: u32,
    /// The line of the markdown every row comes from.
    pub(crate) row_sources: Vec<u32>,
}

impl<'request> Painter<'request> {
    pub(crate) fn new(request: &'request Request<'request>) -> Self {
        Self {
            request,
            body: Vec::new(),
            lines: Vec::new(),
            widths: HashMap::new(),
            lists: Vec::new(),
            quote_from: Vec::new(),
            centered: false,
            marker: None,
            rows: 0,
            source: 0,
            row_sources: Vec::new(),
        }
    }

    pub(crate) fn cell_height(&self) -> f32 {
        self.request.cell.height as f32
    }

    pub(crate) fn width(&self) -> f32 {
        (self.request.cols * self.request.cell.width) as f32
    }

    fn font_size(&self) -> f32 {
        (self.cell_height() * 0.74).round().max(8.0)
    }

    /// The rows a font of `px` needs for one line.
    fn rows_for(&self, px: f32) -> u32 {
        ((px * 1.32) / self.cell_height()).ceil().max(1.0) as u32
    }

    /// Advance over `rows` rows; their y.
    pub(crate) fn take_rows(&mut self, rows: u32) -> f32 {
        let y = self.rows as f32 * self.cell_height();
        self.rows += rows;
        for _ in 0..rows {
            self.row_sources.push(self.source);
        }
        y
    }

    /// A piece of SVG, with the rows it covers: a piece of the page holds
    /// only what is in its rows.
    fn note(&mut self, from: f32, to: f32, svg: String) {
        let height = self.cell_height();
        self.body.push(Element {
            first_row: (from / height).floor().max(0.0) as u32,
            end_row: ((to / height).ceil() as u32).max(1),
            svg,
        });
    }

    pub(crate) fn rect(
        &mut self,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        fill: &str,
        radius: f32,
    ) {
        self.note(y, y + height, format!(
            "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{width:.1}\" height=\"{height:.1}\" rx=\"{radius:.1}\" fill=\"{fill}\"/>\n"
        ));
    }

    /// The width of a text in pixels.
    fn text_width(&mut self, text: &str, family: &str, weight: Weight, px: f32) -> f32 {
        let bold = weight == Weight::Bold;
        let key = TextKey {
            family: family.to_string(),
            bold,
            tenths: (px * 10.0) as u32,
            text: text.to_string(),
        };
        if let Some(w) = self.widths.get(&key) {
            return *w;
        }
        let families = vec![Family::Name(family), Family::SansSerif];
        let font_weight = if bold {
            FontWeight::BOLD
        } else {
            FontWeight::NORMAL
        };
        let id = fonts().query(&Query {
            families: &families,
            weight: font_weight,
            ..Default::default()
        });
        let w = id
            .and_then(|id| {
                fonts().with_face_data(id, |data, index| {
                    let face = Face::parse(data, index).ok()?;
                    let upem = face.units_per_em() as f32;
                    Some(
                        text.chars()
                            .map(|ch| {
                                match face
                                    .glyph_index(ch)
                                    .and_then(|id| face.glyph_hor_advance(id))
                                {
                                    Some(advance) => advance as f32 * px / upem,
                                    None => px * 0.5,
                                }
                            })
                            .sum::<f32>(),
                    )
                })
            })
            .flatten()
            .unwrap_or_else(|| text.chars().count() as f32 * px * 0.55);
        self.widths.insert(key, w);
        w
    }

    fn word_width(&mut self, word: &Word, px: f32) -> f32 {
        let family = if word.style.code {
            self.request.mono
        } else {
            self.request.font
        };
        self.text_width(&word.text, family, word.style.weight(), px)
            + if word.style.code { px * 0.36 } else { 0.0 }
    }

    fn text(&mut self, x: f32, y: f32, word: &Word, px: f32, colour: &str) -> f32 {
        let family = if word.style.code {
            self.request.mono
        } else {
            self.request.font
        };
        let width = self.text_width(&word.text, family, word.style.weight(), px);
        let weight = if word.style.bold { 700 } else { 400 };
        let style = if word.style.italic {
            " font-style=\"italic\""
        } else {
            ""
        };
        let strike = if word.style.strike {
            " text-decoration=\"line-through\""
        } else {
            ""
        };
        if word.style.code {
            let pad = px * 0.18;
            self.rect(
                x - pad,
                y - px * 0.95,
                width + 2.0 * pad,
                px * 1.32,
                self.request.theme.code_background,
                4.0,
            );
        }
        self.note(y - px, y + px * 0.3, format!(
            "<text x=\"{x:.1}\" y=\"{y:.1}\" font-family=\"{}\" font-size=\"{px:.1}\" font-weight=\"{weight}\"{style}{strike} fill=\"{colour}\">{}</text>\n",
            escape(family),
            escape(&word.text)
        ));
        width
    }

    fn put_line(&mut self, row: usize, text: String) {
        while self.lines.len() <= row {
            self.lines.push(String::new());
        }
        if self.lines[row].is_empty() {
            self.lines[row] = text;
        } else if !text.is_empty() {
            self.lines[row].push(' ');
            self.lines[row].push_str(&text);
        }
    }

    /// A paragraph of words from `x`, wrapped at `max_width`; `first` is put
    /// before the first line (a list marker). The rows it takes are advanced.
    fn paragraph(
        &mut self,
        words: Vec<Word>,
        x: f32,
        max_width: f32,
        px: f32,
        first: Option<String>,
    ) {
        let rows_per_line = self.rows_for(px);
        let baseline = px * 1.02;
        let mut line: Vec<Word> = Vec::new();
        let mut line_width = 0.0;
        let mut lines: Vec<Vec<Word>> = Vec::new();
        let mut widths: Vec<f32> = Vec::new();
        let mut pending_space = false;
        let space_width = self.text_width(" ", self.request.font, Weight::Normal, px);
        for word in words {
            if word.space {
                pending_space = !line.is_empty();
                continue;
            }
            let w = self.word_width(&word, px);
            let needed = w + if pending_space { space_width } else { 0.0 };
            if !line.is_empty() && line_width + needed > max_width {
                lines.push(std::mem::take(&mut line));
                widths.push(line_width);
                line_width = 0.0;
                pending_space = false;
            }
            if pending_space {
                line.push(Word::space(word.style));
                line_width += space_width;
                pending_space = false;
            }
            line.push(word);
            line_width += w;
        }
        if !line.is_empty() || lines.is_empty() {
            lines.push(line);
            widths.push(line_width);
        }
        let row_start = self.rows as usize;
        let marker_width = first
            .as_ref()
            .map(|m| self.text_width(m, self.request.font, Weight::Normal, px) + px * 0.6)
            .unwrap_or(0.0);
        for (index, words) in lines.iter().enumerate() {
            let y = self.take_rows(rows_per_line);
            let line_x = if self.centered {
                ((self.width() - widths[index]) / 2.0).max(0.0)
            } else {
                x + if index == 0 { 0.0 } else { marker_width }
            };
            let mut cursor = line_x;
            if index == 0
                && let Some(marker) = &first
            {
                let colour = self.request.theme.muted;
                let text = Word::new(marker, Style::default());
                self.text(cursor, y + baseline, &text, px, colour);
                cursor += marker_width;
                self.put_line(row_start + index, marker.clone());
            }
            let mut plain = String::new();
            for word in words {
                if word.space {
                    cursor += space_width;
                    plain.push(' ');
                    continue;
                }
                let colour = if word.style.link {
                    self.request.theme.link
                } else {
                    self.request.theme.text
                };
                cursor += self.text(cursor, y + baseline, word, px, colour)
                    + if word.style.code { px * 0.36 } else { 0.0 };
                plain.push_str(&word.text);
            }
            self.put_line(row_start + index, plain);
        }
        if !self.quote_from.is_empty() {
            let from = self.quote_from.last().copied().unwrap_or(0.0);
            let to = self.rows as f32 * self.cell_height();
            let x_bar = px * 0.4;
            self.rect(x_bar, from, 3.0, to - from, self.request.theme.border, 0.0);
        }
    }

    /// The pixels of a picture, as wide as asked (never more than its own
    /// width, or a width the document asks for), as PNG.
    fn pixels(
        &mut self,
        picture: &Picture,
        max_width: f32,
        max_height: f32,
    ) -> Option<LoadedPicture> {
        let path = if picture.path.starts_with('/') {
            picture.path.clone()
        } else {
            format!("{}/{}", self.request.base, picture.path)
        };
        let data = std::fs::read(&path).ok()?;
        let image = picture::from_bytes(&data, &path).ok()?;
        let (iw, ih) = (image.width() as f32, image.height() as f32);
        if iw <= 0.0 || ih <= 0.0 {
            return None;
        }
        let wanted = picture.width.map(|w| w as f32).unwrap_or(iw);
        let scale = wanted.min(iw).min(max_width) / iw;
        let width = ((iw * scale).round() as u32).max(1);
        let height = (((ih * scale).round() as u32).max(1) as f32)
            .min(max_height)
            .max(1.0) as u32;
        let resized = image.resize_exact(width, height, image::imageops::FilterType::Lanczos3);
        let mut png = Vec::new();
        resized
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .ok()?;
        Some(LoadedPicture { png, width, height })
    }

    /// Pictures side by side on the page, as one row of them: together never
    /// wider than the page, as many rows as the tallest. One that cannot be
    /// read is named instead.
    pub(crate) fn pictures(&mut self, pictures: &[Picture], max_width: f32) {
        let mut loaded: Vec<(LoadedPicture, String)> = Vec::new();
        let max_height = self.request.max_picture_rows as f32 * self.cell_height();
        for picture in pictures {
            match self.pixels(picture, max_width, max_height) {
                Some(image) => loaded.push((image, picture.alt.clone())),
                None => {
                    let name = if picture.alt.is_empty() {
                        &picture.path
                    } else {
                        &picture.alt
                    };
                    let text = Word::new(&format!("[{name}]"), Style::default());
                    let px = self.font_size();
                    let y = self.take_rows(1);
                    self.text(0.0, y + px, &text, px, self.request.theme.muted);
                }
            }
        }
        if loaded.is_empty() {
            return;
        }
        // together they fit the width: all of them as much smaller as needed
        let gap = self.cell_height() * 0.6;
        let total: f32 = loaded.iter().map(|(p, _)| p.width as f32).sum::<f32>()
            + gap * (loaded.len() - 1) as f32;
        let scale = if total > max_width {
            max_width / total
        } else {
            1.0
        };
        let tallest = loaded
            .iter()
            .map(|(p, _)| p.height as f32 * scale)
            .fold(0.0, f32::max);
        let rows = (tallest / self.cell_height()).ceil().max(1.0) as u32;
        let width = total * scale;
        let y = self.take_rows(rows);
        let mut x = if self.centered {
            ((self.width() - width) / 2.0).max(0.0)
        } else {
            0.0
        };
        use base64::Engine;
        for (image, alt) in &loaded {
            let (w, h) = (image.width as f32 * scale, image.height as f32 * scale);
            let encoded = base64::engine::general_purpose::STANDARD.encode(&image.png);
            self.note(
                y,
                y + h,
                format!(
                    "<image x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.0}\" height=\"{h:.0}\" href=\"data:image/png;base64,{encoded}\"/>\n"
                ),
            );
            self.put_line(self.rows as usize - rows as usize, alt.clone());
            x += w + gap;
        }
    }

    /// A badge like shields.io draws it, one cell tall.
    fn badge(&mut self, x: f32, y: f32, label: &str, message: &str, colour: &str) -> f32 {
        let px = (self.cell_height() * 0.60).round().max(8.0);
        let pad = px * 0.45;
        let lw = self.text_width(label, self.request.font, Weight::Bold, px);
        let mw = if message.is_empty() {
            0.0
        } else {
            self.text_width(message, self.request.font, Weight::Bold, px)
        };
        let height = self.cell_height();
        let gap = px * 0.3;
        let radius = height * 0.2;
        // the bold text comes out a little wider than measured: room for it
        let slack = px * 0.2;
        let label_box = lw + slack + 2.0 * pad;
        self.rect(x, y, label_box, height, "#555555", radius);
        if mw > 0.0 {
            self.rect(x + label_box, y, mw + 2.0 * pad, height, colour, radius);
        }
        let baseline = y + height / 2.0 + px * 0.36;
        self.text(
            x + pad,
            baseline,
            &Word::new(
                label,
                Style {
                    bold: true,
                    ..Default::default()
                },
            ),
            px,
            "#ffffff",
        );
        if mw > 0.0 {
            self.text(
                x + label_box + pad,
                baseline,
                &Word::new(
                    message,
                    Style {
                        bold: true,
                        ..Default::default()
                    },
                ),
                px,
                "#ffffff",
            );
        }
        lw + mw + slack + if mw > 0.0 { 4.0 * pad } else { 2.0 * pad } + gap
    }

    /// Badges side by side on a row, centred when their block is.
    pub(crate) fn badges(&mut self, items: &[Inline]) {
        let lpx = (self.cell_height() * 0.60).round();
        let pad = lpx * 0.45;
        let total: f32 = items
            .iter()
            .map(|i| match i {
                Inline::Badge { label, message, .. } => {
                    let lw = self.text_width(label, self.request.font, Weight::Bold, lpx);
                    let mw = if message.is_empty() {
                        0.0
                    } else {
                        self.text_width(message, self.request.font, Weight::Bold, lpx)
                    };
                    let slack = lpx * 0.2;
                    lw + mw + slack + if mw > 0.0 { 4.0 * pad } else { 2.0 * pad } + lpx * 0.3
                }
                _ => 0.0,
            })
            .sum();
        if self.rows > 0 {
            self.take_rows(1);
        }
        let y = self.take_rows(1);
        let mut x = if self.centered {
            ((self.width() - total) / 2.0).max(0.0)
        } else {
            0.0
        };
        let mut plain = String::new();
        for item in items {
            if let Inline::Badge {
                label,
                message,
                colour,
            } = item
            {
                x += self.badge(
                    x,
                    y,
                    label,
                    message,
                    if colour.is_empty() { "#6e6e6e" } else { colour },
                );
                plain.push_str(&format!("{label} {message}  "));
            }
        }
        self.put_line(self.rows as usize - 1, plain.trim_end().to_string());
        self.take_rows(1);
    }

    /// The inline content of a block (a paragraph, or the text of a tight
    /// list item, which comes without paragraph tags) as a paragraph, as
    /// badges or as pictures.
    pub(crate) fn flow(&mut self, events: &[Event]) {
        let px = self.font_size();
        let page_width = self.width();
        let items = inline::parse(events);
        if items.iter().all(|i| matches!(i, Inline::Picture(_))) && !items.is_empty() {
            let indent = self.lists.len() as f32 * px * 1.4;
            let pictures: Vec<Picture> = items
                .iter()
                .filter_map(|i| {
                    if let Inline::Picture(picture) = i {
                        Some(picture.clone())
                    } else {
                        None
                    }
                })
                .collect();
            self.pictures(&pictures, page_width - indent);
        } else if items.iter().all(|i| matches!(i, Inline::Badge { .. })) && !items.is_empty() {
            self.badges(&items);
        } else {
            let words: Vec<Word> = items
                .iter()
                .filter_map(|i| {
                    if let Inline::Word(w) = i {
                        Some(w.clone())
                    } else {
                        None
                    }
                })
                .collect();
            let indent = self.lists.len() as f32 * px * 1.4;
            let marker = self.marker.take();
            let quote = if self.quote_from.is_empty() {
                0.0
            } else {
                px * 0.8
            };
            self.paragraph(words, indent + quote, page_width - indent - px, px, marker);
        }
    }

    pub(crate) fn heading(&mut self, events: &[Event], level: HeadingLevel) {
        let factor = match level {
            HeadingLevel::H1 => 2.0,
            HeadingLevel::H2 => 1.5,
            HeadingLevel::H3 => 1.25,
            HeadingLevel::H4 => 1.0,
            _ => 0.875,
        };
        let px = (self.font_size() * factor).round();
        let rows = self.rows_for(px);
        let mut words = Vec::new();
        for item in inline::parse(events) {
            if let Inline::Word(w) = item
                && (!w.space || !words.is_empty())
            {
                words.push(w);
            }
        }
        if self.rows > 0 {
            self.take_rows(1);
        }
        let before = self.rows as usize;
        let y = self.take_rows(rows);
        let mut cursor = 0.0;
        let mut width = 0.0;
        for word in &words {
            width += if word.space {
                self.text_width(" ", self.request.font, Weight::Bold, px)
            } else {
                self.word_width(word, px)
            };
        }
        if self.centered {
            cursor = ((self.width() - width) / 2.0).max(0.0);
        }
        let mut plain = String::new();
        for word in &words {
            if word.space {
                cursor += self.text_width(" ", self.request.font, Weight::Bold, px);
                plain.push(' ');
                continue;
            }
            cursor += self.text(cursor, y + px * 1.0, word, px, self.request.theme.text);
            plain.push_str(&word.text);
        }
        self.put_line(before, plain);
        if level == HeadingLevel::H1 || level == HeadingLevel::H2 {
            let rule_y = (self.rows as f32 * self.cell_height()) - 1.0;
            self.rect(0.0, rule_y, self.width(), 1.0, self.request.theme.rule, 0.0);
        }
        self.take_rows(1);
    }

    pub(crate) fn code_block(&mut self, text: &str) {
        let px = self.font_size();
        let lines: Vec<&str> = text.trim_end_matches('\n').split('\n').collect();
        let rows = lines.len() as f32;
        if self.rows > 0 {
            self.take_rows(1);
        }
        let before = self.rows as usize;
        let y = self.take_rows(rows.max(1.0) as u32);
        let height = rows.max(1.0) * self.cell_height();
        let inset = self.cell_height() * 0.12;
        self.rect(
            0.0,
            y + inset,
            self.width(),
            height - 2.0 * inset,
            self.request.theme.code_background,
            6.0,
        );
        for (index, line) in lines.iter().enumerate() {
            let word = Word::new(
                line,
                Style {
                    code: true,
                    ..Default::default()
                },
            );
            self.text(
                px * 0.8,
                y + index as f32 * self.cell_height() + px * 1.02,
                &word,
                px,
                self.request.theme.text,
            );
            self.put_line(before + index, line.to_string());
        }
        self.take_rows(1);
    }

    pub(crate) fn table(&mut self, events: &[Event]) {
        let px = self.font_size();
        // the cells: rows of texts
        let mut grid: Vec<Vec<Vec<Word>>> = Vec::new();
        // whether a row is the head of the table
        let mut head_rows = Vec::new();
        let mut cell_events: Vec<Event> = Vec::new();
        for event in events {
            match event {
                Event::Start(Tag::TableCell) => cell_events.clear(),
                Event::End(TagEnd::TableCell) => {
                    // the words of the cell, spaces included
                    let mut cell: Vec<Word> = Vec::new();
                    for item in inline::parse(&cell_events) {
                        if let Inline::Word(w) = item {
                            cell.push(w);
                        }
                    }
                    if let Some(row) = grid.last_mut() {
                        row.push(cell);
                    }
                }
                // (the head has no row of its own in the events)
                Event::Start(Tag::TableHead) => {
                    grid.push(Vec::new());
                    head_rows.push(true);
                }
                Event::Start(Tag::TableRow) => {
                    grid.push(Vec::new());
                    head_rows.push(false);
                }
                _ => cell_events.push(event.clone()),
            }
        }
        let columns = grid.iter().map(Vec::len).max().unwrap_or(0);
        let pad = px * 0.7;
        let mut widths = vec![0.0; columns];
        for row in &grid {
            for (index, cell) in row.iter().enumerate() {
                let w: f32 = cell.iter().map(|w| self.word_width(w, px)).sum::<f32>();
                if w > widths[index] {
                    widths[index] = w;
                }
            }
        }
        let total: f32 =
            widths.iter().sum::<f32>() + 2.0 * pad * columns as f32 + (columns + 1) as f32;
        let scale = if total > self.width() {
            self.width() / total
        } else {
            1.0
        };
        let widths: Vec<f32> = widths.iter().map(|w| w * scale).collect();
        let pad = pad * scale;
        if self.rows > 0 {
            self.take_rows(1);
        }
        let before = self.rows as usize;
        let top = self.take_rows(grid.len() as u32);
        let h = self.cell_height();
        for (r, row) in grid.iter().enumerate() {
            let y = top + r as f32 * h;
            if head_rows[r] {
                self.rect(
                    0.0,
                    y + 1.0,
                    total * scale,
                    h - 2.0,
                    self.request.theme.code_background,
                    0.0,
                );
            }
            self.rect(
                0.0,
                y + h - 1.0,
                total * scale,
                1.0,
                self.request.theme.rule,
                0.0,
            );
            let mut x = 1.0;
            let mut plain = String::new();
            for (index, cell) in row.iter().enumerate() {
                let mut cursor = x + pad;
                for word in cell {
                    if word.space {
                        cursor += px * 0.31;
                        plain.push(' ');
                        continue;
                    }
                    cursor += self.text(cursor, y + px * 1.02, word, px, self.request.theme.text);
                    plain.push_str(&word.text);
                }
                x += widths[index] + 2.0 * pad + 1.0;
                plain.push_str("  ");
            }
            self.put_line(before + r, plain.trim_end().to_string());
        }
        self.take_rows(1);
    }
}
