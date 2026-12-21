//! The page: a Markdown document laid out and drawn the way GitHub shows it,
//! in pieces of terminal rows.
//!
//! Every line of text is exactly so many rows tall as its font needs; the
//! lines of the page (what a buffer shows under the picture) are written next
//! to it, so that the two scroll together: row for row, line for line.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use anyhow::{Context, Result};
use fontdb::{Database, Family, Query, Weight};
use pulldown_cmark::{Event, HeadingLevel, Options as MdOptions, Parser, Tag, TagEnd};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{Options, Tree};
use ttf_parser::Face;

/// The colours of the page (GitHub, dark).
#[derive(Clone, Debug)]
pub struct Theme {
    pub background: String,
    pub text: &'static str,
    pub muted: &'static str,
    pub link: &'static str,
    pub border: &'static str,
    pub code_background: &'static str,
    pub rule: &'static str,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            background: "#0d1117".into(),
            text: "#f0f6fc",
            muted: "#9198a1",
            link: "#4493f8",
            border: "#3d444d",
            code_background: "#151b23",
            rule: "#3d444d",
        }
    }
}

pub struct Request<'a> {
    pub markdown: &'a str,
    pub base: &'a str,
    pub cell: (u32, u32),
    pub cols: u32,
    pub rows_per_piece: u32,
    pub font: &'a str,
    pub mono: &'a str,
    pub theme: Theme,
    pub max_picture_rows: u32,
    /// For every line of the markdown, the line of the file it comes from (0 for none)
    pub map: Vec<u32>,
}

/// What a picture of the page says about itself.
pub struct Page {
    /// The PNG of every piece of rows, in order.
    pub pieces: Vec<Vec<u8>>,
    /// The rows of every piece.
    pub rows_per_piece: u32,
    pub total_rows: u32,
    /// The text of every row: the lines of the buffer.
    pub lines: Vec<String>,
    /// For every row, the line of the file it shows (0 for none)
    pub sources: Vec<u32>,
    pub width: u32,
    pub cell: (u32, u32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Style {
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
    link: bool,
}

#[derive(Clone, Debug)]
struct Word {
    text: String,
    style: Style,
    space: bool,
}

#[derive(Clone, Debug)]
struct Picture {
    path: String,
    alt: String,
    width: Option<u32>,
}

#[derive(Clone, Debug)]
enum Inline {
    Word(Word),
    Break,
    Picture(Picture),
    Badge {
        label: String,
        message: String,
        colour: String,
    },
}

#[derive(Debug)]
struct List {
    ordered: Option<u64>,
}

struct Painter<'a> {
    request: &'a Request<'a>,
    /// the SVG of the page, by the rows it covers: (first row, row after the last, the SVG)
    body: Vec<(u32, u32, String)>,
    lines: Vec<String>,
    widths: HashMap<(String, bool, u32, String), f32>,
    lists: Vec<List>,
    quote_from: Vec<f32>,
    quote_depth: u32,
    centered: bool,
    /// a marker waiting for the first line of its item
    marker: Option<String>,
    rows: f32,
    /// the line of the markdown being drawn
    source: u32,
    row_sources: Vec<u32>,
}

fn fonts() -> &'static Database {
    static DB: OnceLock<Database> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = Database::new();
        db.load_system_fonts();
        db
    })
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let at = tag.find(&format!("{name}="))?;
    let rest = &tag[at + name.len() + 1..];
    let quote = rest.chars().next()?;
    let value = if quote == '"' || quote == '\'' {
        &rest[1..]
    } else {
        rest
    };
    let end = if quote == '"' || quote == '\'' {
        value.find(quote)?
    } else {
        value.find([' ', '>']).unwrap_or(value.len())
    };
    Some(value[..end].to_string())
}

fn picture_of(tag: &str) -> Option<Picture> {
    if !tag.to_ascii_lowercase().contains("<img") {
        return None;
    }
    Some(Picture {
        path: attribute(tag, "src")?,
        alt: attribute(tag, "alt").unwrap_or_default(),
        width: attribute(tag, "width").and_then(|w| w.parse().ok()),
    })
}

/// The inline content of a block as words, breaks, pictures and badges.
fn inline(events: &[Event]) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::new();
    let mut style = Style::default();
    let mut pending_space = false;
    let mut picture: Option<Picture> = None;
    for event in events {
        match event {
            Event::Start(tag) => match tag {
                Tag::Emphasis => style.italic = true,
                Tag::Strong => style.bold = true,
                Tag::Strikethrough => style.strike = true,
                Tag::Link { .. } => style.link = true,
                Tag::Image {
                    dest_url, title, ..
                } => {
                    // the text inside the image is its description
                    picture = Some(Picture {
                        path: dest_url.to_string(),
                        alt: String::new(),
                        width: None,
                    });
                    if !title.is_empty() {
                        if let Some(p) = picture.as_mut() {
                            p.alt = title.to_string();
                        }
                    }
                }
                _ => {}
            },
            Event::End(end) => match end {
                TagEnd::Emphasis => style.italic = false,
                TagEnd::Strong => style.bold = false,
                TagEnd::Strikethrough => style.strike = false,
                TagEnd::Link => style.link = false,
                TagEnd::Image => {
                    if let Some(p) = picture.take() {
                        out.push(Inline::Picture(p));
                        pending_space = true;
                    }
                }
                _ => {}
            },
            Event::Text(text) => {
                if let Some(p) = picture.as_mut() {
                    p.alt.push_str(text);
                    continue;
                }
                for (index, piece) in text.split(' ').enumerate() {
                    if index > 0 {
                        // a space ends a word, also before the next piece of text
                        pending_space = true;
                    }
                    if !piece.is_empty() {
                        if pending_space {
                            out.push(Inline::Word(Word {
                                text: String::new(),
                                style,
                                space: true,
                            }));
                            pending_space = false;
                        }
                        out.push(Inline::Word(Word {
                            text: piece.to_string(),
                            style,
                            space: false,
                        }));
                    }
                }
            }
            Event::Code(text) => {
                if pending_space {
                    out.push(Inline::Word(Word {
                        text: String::new(),
                        style,
                        space: true,
                    }));
                    pending_space = false;
                }
                out.push(Inline::Word(Word {
                    text: text.to_string(),
                    style: Style {
                        code: true,
                        ..style
                    },
                    space: false,
                }));
                pending_space = true;
            }
            Event::SoftBreak => {
                // a line of the file that ends inside a paragraph is a space
                if !out.is_empty() {
                    pending_space = true;
                }
            }
            Event::HardBreak => out.push(Inline::Break),
            Event::Html(html) | Event::InlineHtml(html) => {
                if let Some(p) = picture_of(html) {
                    out.push(Inline::Picture(p));
                    pending_space = true;
                } else if let Some(badge) = badge_of(html) {
                    out.push(badge);
                    pending_space = true;
                }
            }
            _ => {}
        }
    }
    while matches!(out.first(), Some(Inline::Word(w)) if w.space) {
        out.remove(0);
    }
    out
}

fn badge_of(html: &str) -> Option<Inline> {
    let inner = html
        .trim()
        .strip_prefix("<!--badge")?
        .strip_suffix("-->")?
        .trim();
    let mut parts = inner.splitn(3, '|');
    let label = parts.next()?.to_string();
    let message = parts.next().unwrap_or("").to_string();
    let colour = parts.next().unwrap_or("").to_string();
    Some(Inline::Badge {
        label,
        message,
        colour,
    })
}

/// Whether an event is inline content (text of a block), not a block itself.
fn is_inline(event: &Event) -> bool {
    matches!(
        event,
        Event::Text(_)
            | Event::Code(_)
            | Event::SoftBreak
            | Event::HardBreak
            | Event::Html(_)
            | Event::InlineHtml(_)
    ) || matches!(
        event,
        Event::Start(
            Tag::Emphasis | Tag::Strong | Tag::Strikethrough | Tag::Link { .. } | Tag::Image { .. }
        )
    ) || matches!(
        event,
        Event::End(
            TagEnd::Emphasis
                | TagEnd::Strong
                | TagEnd::Strikethrough
                | TagEnd::Link
                | TagEnd::Image
        )
    )
}

/// The badges of a line of comments.
fn badge_list(html: &str) -> Vec<Inline> {
    html.split("<!--badge")
        .skip(1)
        .filter_map(|rest| badge_of(&format!("<!--badge{rest}")))
        .collect()
}

impl<'a> Painter<'a> {
    fn new(request: &'a Request<'a>) -> Self {
        Self {
            request,
            body: Vec::new(),
            lines: Vec::new(),
            widths: HashMap::new(),
            lists: Vec::new(),
            quote_from: Vec::new(),
            quote_depth: 0,
            centered: false,
            marker: None,
            rows: 0.0,
            source: 0,
            row_sources: Vec::new(),
        }
    }

    fn cell_height(&self) -> f32 {
        self.request.cell.1 as f32
    }

    fn width(&self) -> f32 {
        (self.request.cols * self.request.cell.0) as f32
    }

    fn font_size(&self) -> f32 {
        (self.cell_height() * 0.74).round().max(8.0)
    }

    /// The rows a font of `px` needs for one line.
    fn rows_for(&self, px: f32) -> u32 {
        ((px * 1.32) / self.cell_height()).ceil().max(1.0) as u32
    }

    /// Advance over `rows` rows; their y.
    fn take_rows(&mut self, rows: u32) -> f32 {
        let y = self.rows * self.cell_height();
        self.rows += rows as f32;
        for _ in 0..rows {
            self.row_sources.push(self.source);
        }
        y
    }

    /// The rows a span of the page covers.
    fn rows_of(&self, from: f32, to: f32) -> (u32, u32) {
        let h = self.cell_height();
        (
            (from / h).floor().max(0.0) as u32,
            ((to / h).ceil() as u32).max(1),
        )
    }

    /// A piece of SVG, with the rows it covers: a piece of the page holds
    /// only what is in its rows.
    fn note(&mut self, from: f32, to: f32, svg: String) {
        let (a, b) = self.rows_of(from, to);
        self.body.push((a, b, svg));
    }

    fn rect(&mut self, x: f32, y: f32, width: f32, height: f32, fill: &str, radius: f32) {
        self.note(y, y + height, format!(
            "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{width:.1}\" height=\"{height:.1}\" rx=\"{radius:.1}\" fill=\"{fill}\"/>\n"
        ));
    }

    /// The width of a text in pixels.
    fn text_width(&mut self, text: &str, family: &str, bold: bool, px: f32) -> f32 {
        let key = (
            family.to_string(),
            bold,
            (px * 10.0) as u32,
            text.to_string(),
        );
        if let Some(w) = self.widths.get(&key) {
            return *w;
        }
        let families = vec![Family::Name(family.into()), Family::SansSerif];
        let id = fonts().query(&Query {
            families: &families,
            weight: if bold { Weight::BOLD } else { Weight::NORMAL },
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
        self.text_width(&word.text, family, word.style.bold, px)
            + if word.style.code { px * 0.36 } else { 0.0 }
    }

    fn text(&mut self, x: f32, y: f32, word: &Word, px: f32, colour: &str) -> f32 {
        let family = if word.style.code {
            self.request.mono
        } else {
            self.request.font
        };
        let width = self.text_width(&word.text, family, word.style.bold, px);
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
        muted: bool,
    ) {
        let rows_per_line = self.rows_for(px);
        let baseline = px * 1.02;
        let mut line: Vec<Word> = Vec::new();
        let mut line_width = 0.0;
        let mut lines: Vec<Vec<Word>> = Vec::new();
        let mut widths: Vec<f32> = Vec::new();
        let mut pending_space = false;
        let space_width = self.text_width(" ", self.request.font, false, px);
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
                line.push(Word {
                    text: String::new(),
                    style: word.style,
                    space: true,
                });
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
        let mut row_start = self.rows as usize;
        let marker_width = first
            .as_ref()
            .map(|m| self.text_width(m, self.request.font, false, px) + px * 0.6)
            .unwrap_or(0.0);
        for (index, words) in lines.iter().enumerate() {
            let y = self.take_rows(rows_per_line);
            let line_x = if self.centered {
                ((self.width() - widths[index]) / 2.0).max(0.0)
            } else {
                x + if index == 0 { 0.0 } else { marker_width }
            };
            let mut cursor = line_x;
            if index == 0 {
                if let Some(marker) = &first {
                    let colour = self.request.theme.muted;
                    self.text(
                        cursor,
                        y + baseline,
                        &Word {
                            text: marker.clone(),
                            style: Style::default(),
                            space: false,
                        },
                        px,
                        colour,
                    );
                    cursor += marker_width;
                    self.put_line(row_start + index, marker.clone());
                }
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
                } else if muted && !word.style.code {
                    self.request.theme.muted
                } else {
                    self.request.theme.text
                };
                cursor += self.text(cursor, y + baseline, word, px, colour)
                    + if word.style.code { px * 0.36 } else { 0.0 };
                plain.push_str(&word.text);
            }
            self.put_line(row_start + index, plain);
            row_start = row_start + 0;
        }
        let _ = row_start;
        if self.quote_depth > 0 {
            let from = self.quote_from.last().copied().unwrap_or(0.0);
            let to = self.rows * self.cell_height();
            let x_bar = px * 0.4;
            self.rect(x_bar, from, 3.0, to - from, self.request.theme.border, 0.0);
        }
    }

    /// The pixels of a picture, as wide as asked (never more than its own
    /// width, or a width the document asks for): the PNG and its size.
    fn pixels(
        &mut self,
        picture: &Picture,
        max_width: f32,
        max_height: f32,
    ) -> Option<(Vec<u8>, u32, u32)> {
        let path = if picture.path.starts_with('/') {
            picture.path.clone()
        } else {
            format!("{}/{}", self.request.base, picture.path)
        };
        let data = std::fs::read(&path).ok()?;
        let image = super::load_bytes(&data, &path).ok()?;
        let (iw, ih) = (image.width() as f32, image.height() as f32);
        if iw <= 0.0 || ih <= 0.0 {
            return None;
        }
        let wanted = picture.width.map(|w| w as f32).unwrap_or(iw);
        let scale = wanted.min(iw).min(max_width) / iw;
        let (w, h) = (
            ((iw * scale).round() as u32).max(1),
            ((ih * scale).round() as u32).max(1),
        );
        let h = (h as f32).min(max_height).max(1.0) as u32;
        let resized = image.resize_exact(w, h, image::imageops::FilterType::Lanczos3);
        let mut png = Vec::new();
        resized
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .ok()?;
        Some((png, w, h))
    }

    /// Pictures side by side on the page, as one row of them: together never
    /// wider than the page, as many rows as the tallest.
    fn pictures(&mut self, pictures: &[Picture], max_width: f32) {
        let mut loaded = Vec::new();
        for picture in pictures {
            match self.pixels(
                picture,
                max_width,
                self.request.max_picture_rows as f32 * self.cell_height(),
            ) {
                Some((png, w, h)) => loaded.push((
                    png,
                    w as f32,
                    h as f32,
                    picture.alt.clone(),
                    picture.path.clone(),
                )),
                None => {
                    let text = format!(
                        "[{}]",
                        if picture.alt.is_empty() {
                            picture.path.clone()
                        } else {
                            picture.alt.clone()
                        }
                    );
                    let y = self.take_rows(1);
                    self.text(
                        0.0,
                        y + self.font_size(),
                        &Word {
                            text,
                            style: Style::default(),
                            space: false,
                        },
                        self.font_size(),
                        self.request.theme.muted,
                    );
                }
            }
        }
        if loaded.is_empty() {
            return;
        }
        // together they fit the width: all of them as much smaller as needed
        let gap = self.cell_height() as f32 * 0.6;
        let total: f32 = loaded.iter().map(|p| p.1).sum::<f32>() + gap * (loaded.len() - 1) as f32;
        let scale = if total > max_width {
            max_width / total
        } else {
            1.0
        };
        let tallest = loaded.iter().map(|p| p.2 * scale).fold(0.0, f32::max);
        let rows = ((tallest / self.cell_height()).ceil() as u32).max(1);
        let width: f32 = total * scale;
        let y = self.take_rows(rows);
        let mut x = if self.centered {
            ((self.width() - width) / 2.0).max(0.0)
        } else {
            0.0
        };
        use base64::Engine;
        for (png, w, h, alt, _) in &loaded {
            let (w, h) = (w * scale, h * scale);
            let encoded = base64::engine::general_purpose::STANDARD.encode(png);
            self.note(y, y + h, format!(
                "<image x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.0}\" height=\"{h:.0}\" href=\"data:image/png;base64,{encoded}\"/>\n"
            ));
            self.put_line(self.rows as usize - rows as usize, alt.clone());
            x += w + gap;
        }
    }

    /// A badge like shields.io draws it, one cell tall.
    fn badge(&mut self, x: f32, y: f32, label: &str, message: &str, colour: &str) -> f32 {
        let px = (self.cell_height() * 0.60).round().max(8.0);
        let pad = px * 0.45;
        let lw = self.text_width(label, self.request.font, true, px);
        let mw = if message.is_empty() {
            0.0
        } else {
            self.text_width(message, self.request.font, true, px)
        };
        let height = self.cell_height();
        let gap = px * 0.3;
        let radius = height * 0.2;
        self.rect(x, y, lw + 2.0 * pad, height, "#555555", radius);
        if mw > 0.0 {
            self.rect(
                x + lw + 2.0 * pad,
                y,
                mw + 2.0 * pad,
                height,
                colour,
                radius,
            );
        }
        let baseline = y + height / 2.0 + px * 0.36;
        self.text(
            x + pad,
            baseline,
            &Word {
                text: label.to_string(),
                style: Style {
                    bold: true,
                    ..Default::default()
                },
                space: false,
            },
            px,
            "#ffffff",
        );
        if mw > 0.0 {
            self.text(
                x + lw + 3.0 * pad,
                baseline,
                &Word {
                    text: message.to_string(),
                    style: Style {
                        bold: true,
                        ..Default::default()
                    },
                    space: false,
                },
                px,
                "#ffffff",
            );
        }
        lw + mw + if mw > 0.0 { 4.0 * pad } else { 2.0 * pad } + gap
    }

    /// Badges side by side on a row, centred when their block is.
    fn badges(&mut self, items: Vec<Inline>) {
        let lpx = (self.cell_height() * 0.60).round();
        let pad = lpx * 0.45;
        let total: f32 = items
            .iter()
            .map(|i| match i {
                Inline::Badge { label, message, .. } => {
                    let lw = self.text_width(label, self.request.font, true, lpx);
                    let mw = if message.is_empty() {
                        0.0
                    } else {
                        self.text_width(message, self.request.font, true, lpx)
                    };
                    lw + mw + if mw > 0.0 { 4.0 * pad } else { 2.0 * pad } + lpx * 0.3
                }
                _ => 0.0,
            })
            .sum();
        if self.rows > 0.0 {
            self.take_rows(1);
        }
        let y = self.take_rows(1);
        let mut x = if self.centered {
            ((self.width() - total) / 2.0).max(0.0)
        } else {
            0.0
        };
        let mut plain = String::new();
        for item in &items {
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
    fn flow(&mut self, events: &[Event]) {
        let px = self.font_size();
        let page_width = self.width();
        let items = inline(events);
        let items = inline(events);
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
            self.badges(items);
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
            let muted = false;
            self.paragraph(
                words,
                indent + (if self.quote_depth > 0 { px * 0.8 } else { 0.0 }),
                page_width - indent - px,
                px,
                marker,
                muted,
            );
        }
    }

    fn heading(&mut self, events: &[Event], level: HeadingLevel) {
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
        for item in inline(events) {
            if let Inline::Word(w) = item {
                if !w.space || !words.is_empty() {
                    words.push(w);
                }
            }
        }
        if self.rows > 0.0 {
            self.take_rows(1);
        }
        let before = self.rows;
        let y = self.take_rows(rows);
        let mut cursor = 0.0;
        let width: f32 = words.iter().map(|w| self.word_width(w, px)).sum::<f32>()
            + words.iter().filter(|w| w.space).count() as f32
                * self.text_width(" ", self.request.font, true, px);
        if self.centered {
            cursor = ((self.width() - width) / 2.0).max(0.0);
        }
        let mut plain = String::new();
        for word in &words {
            if word.space {
                cursor += self.text_width(" ", self.request.font, true, px);
                plain.push(' ');
                continue;
            }
            cursor += self.text(cursor, y + px * 1.0, word, px, self.request.theme.text);
            plain.push_str(&word.text);
        }
        self.put_line(before as usize, plain);
        if level == HeadingLevel::H1 || level == HeadingLevel::H2 {
            let rule_y = (self.rows * self.cell_height()) - 1.0;
            self.rect(0.0, rule_y, self.width(), 1.0, self.request.theme.rule, 0.0);
        }
        self.take_rows(1);
    }

    fn code_block(&mut self, text: &str) {
        let px = self.font_size();
        let lines: Vec<&str> = text.trim_end_matches('\n').split('\n').collect();
        let rows = lines.len() as f32;
        if self.rows > 0.0 {
            self.take_rows(1);
        }
        let before = self.rows;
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
            let word = Word {
                text: line.to_string(),
                style: Style {
                    code: true,
                    ..Default::default()
                },
                space: false,
            };
            self.text(
                px * 0.8,
                y + index as f32 * self.cell_height() + px * 1.02,
                &word,
                px,
                self.request.theme.text,
            );
            self.put_line(before as usize + index, line.to_string());
        }
        self.take_rows(1);
    }

    fn table(&mut self, events: &[Event]) {
        let px = self.font_size();
        // the cells: rows of texts
        let mut grid: Vec<Vec<Vec<Word>>> = Vec::new();
        let mut bold_row = Vec::new();
        let mut header = true;
        let mut cell_done = false;
        let mut cell_events: Vec<Event> = Vec::new();
        for event in events {
            match event {
                Event::Start(Tag::TableCell) => cell_events.clear(),
                Event::End(TagEnd::TableCell) => {
                    // the words of the cell, spaces included
                    let mut cell: Vec<Word> = Vec::new();
                    for item in inline(&cell_events) {
                        if let Inline::Word(w) = item {
                            cell.push(w);
                        }
                    }
                    if let Some(row) = grid.last_mut() {
                        row.push(cell);
                    }
                    cell_done = true;
                }
                Event::Start(Tag::TableHead) => header = true,
                Event::Start(Tag::TableRow) => {
                    grid.push(Vec::new());
                    bold_row.push(header);
                }
                Event::End(TagEnd::TableHead) => header = false,
                _ => cell_events.push(event.clone()),
            }
        }
        let _ = cell_done;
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
        if self.rows > 0.0 {
            self.take_rows(1);
        }
        let before = self.rows;
        let top = self.take_rows(grid.len() as u32);
        let h = self.cell_height();
        for (r, row) in grid.iter().enumerate() {
            let y = top + r as f32 * h;
            if bold_row[r] {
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
            self.put_line(before as usize + r, plain.trim_end().to_string());
        }
        self.take_rows(1);
    }
}

/// The page of a request.
pub fn render(request: &Request) -> Result<Page> {
    let options =
        MdOptions::ENABLE_TABLES | MdOptions::ENABLE_STRIKETHROUGH | MdOptions::ENABLE_TASKLISTS;
    let offsets: Vec<usize> = Parser::new_ext(request.markdown, options)
        .into_offset_iter()
        .map(|(_, range)| range.start)
        .collect();
    let events: Vec<Event> = Parser::new_ext(request.markdown, options).collect();
    let mut p = Painter::new(request);
    let px = p.font_size();
    let page_width = p.width();
    // the line of the markdown every block starts at
    let mut starts = vec![0usize];
    for (at, byte) in request.markdown.bytes().enumerate() {
        if byte == b'\n' {
            starts.push(at + 1);
        }
    }
    let mut index = 0;
    while index < events.len() {
        let at = offsets[index];
        p.source = starts.partition_point(|s| *s <= at) as u32;
        match &events[index] {
            Event::Start(Tag::Paragraph) => {
                let end = events[index..]
                    .iter()
                    .position(|e| matches!(e, Event::End(TagEnd::Paragraph)))
                    .map(|n| index + n)
                    .unwrap_or(events.len());
                p.flow(&events[index + 1..end]);
                index = end + 1;
            }
            Event::Start(Tag::Heading { level, .. }) => {
                let end = events[index..]
                    .iter()
                    .position(|e| matches!(e, Event::End(TagEnd::Heading(_))))
                    .map(|n| index + n)
                    .unwrap_or(events.len());
                p.heading(&events[index + 1..end], *level);
                index = end + 1;
            }
            Event::Start(Tag::CodeBlock(_)) => {
                let end = events[index..]
                    .iter()
                    .position(|e| matches!(e, Event::End(TagEnd::CodeBlock)))
                    .map(|n| index + n)
                    .unwrap_or(events.len());
                let text: String = events[index + 1..end]
                    .iter()
                    .filter_map(|e| {
                        if let Event::Text(t) = e {
                            Some(t.to_string())
                        } else {
                            None
                        }
                    })
                    .collect();
                p.code_block(&text);
                index = end + 1;
            }
            Event::Start(Tag::BlockQuote(_)) => {
                p.quote_from.push(p.rows * p.cell_height());
                p.quote_depth += 1;
                index += 1;
            }
            Event::End(TagEnd::BlockQuote(_)) => {
                p.quote_depth -= 1;
                let from = p.quote_from.pop().unwrap_or(0.0);
                let to = p.rows * p.cell_height();
                if to > from {
                    p.rect(0.0, from, 3.0, to - from, request.theme.rule, 0.0);
                }
                index += 1;
            }
            Event::Start(Tag::List(start)) => {
                p.lists.push(List { ordered: *start });
                index += 1;
            }
            Event::End(TagEnd::List(_)) => {
                p.lists.pop();
                if p.lists.is_empty() {
                    p.take_rows(1);
                }
                index += 1;
            }
            Event::Start(Tag::Item) => {
                let marker = match p.lists.last_mut() {
                    Some(list) => match list.ordered {
                        Some(number) => {
                            list.ordered = Some(number + 1);
                            format!("{number}.")
                        }
                        None => "•".to_string(),
                    },
                    None => "•".to_string(),
                };
                p.marker = Some(marker);
                index += 1;
            }
            Event::Rule => {
                if p.rows > 0.0 {
                    p.take_rows(1);
                }
                let y = p.take_rows(1);
                p.rect(
                    0.0,
                    y + p.cell_height() / 2.0,
                    page_width,
                    1.0,
                    request.theme.rule,
                    0.0,
                );
                p.take_rows(1);
                index += 1;
            }
            Event::Start(Tag::Table(_)) => {
                let end = events[index..]
                    .iter()
                    .position(|e| matches!(e, Event::End(TagEnd::Table)))
                    .map(|n| index + n)
                    .unwrap_or(events.len());
                p.table(&events[index..end]);
                index = end + 1;
            }
            Event::Html(html) | Event::InlineHtml(html) => {
                let html = html.trim();
                if html == "<!--center-->" {
                    p.centered = true;
                } else if html == "<!--/center-->" {
                    p.centered = false;
                } else if html.contains("<img") {
                    // the pictures of a line, side by side
                    let pictures: Vec<Picture> = html
                        .split('<')
                        .filter(|part| part.starts_with("img"))
                        .map(|part| picture_of(&format!("<{part}")))
                        .flatten()
                        .collect();
                    if !pictures.is_empty() {
                        p.pictures(&pictures, page_width);
                        p.take_rows(1);
                    }
                } else if html.contains("<!--badge") {
                    let items = badge_list(html);
                    if !items.is_empty() {
                        p.badges(items);
                    }
                }
                index += 1;
            }
            other => {
                // the text of a tight list item: a paragraph without its tags
                if is_inline(other) {
                    let mut end = index;
                    while end < events.len() && is_inline(&events[end]) {
                        end += 1;
                    }
                    p.flow(&events[index..end]);
                    index = end;
                } else {
                    if let Event::TaskListMarker(checked) = other {
                        p.marker = Some(if *checked { "[x]" } else { "[ ]" }.to_string());
                    }
                    index += 1;
                }
            }
        }
    }
    while p.lines.len() < p.rows as usize {
        p.lines.push(String::new());
    }
    while p.row_sources.len() < p.rows as usize {
        p.row_sources.push(0);
    }
    // the row says which line of the file it shows
    let sources: Vec<u32> = p
        .row_sources
        .iter()
        .map(|line| {
            if *line == 0 || request.map.is_empty() {
                *line
            } else {
                request
                    .map
                    .get((*line as usize).saturating_sub(1))
                    .copied()
                    .unwrap_or(0)
            }
        })
        .collect();
    let total_rows = p.rows as u32;
    let rows_per_piece = request.rows_per_piece.max(1);
    let pieces_count = ((total_rows + rows_per_piece - 1) / rows_per_piece).max(1);
    let mut pieces = Vec::new();
    let background = &request.theme.background;
    let fontdb = Arc::new(fonts().clone());
    for piece in 0..pieces_count {
        let first = piece * rows_per_piece;
        let last = (first + rows_per_piece).min(total_rows.max(1));
        let offset = first as f32 * p.cell_height();
        let neg = -offset;
        let height = (last - first) as f32 * p.cell_height();
        let body: String = p
            .body
            .iter()
            .filter(|(a, b, _)| *a < last && *b > first)
            .map(|(_, _, svg)| svg.as_str())
            .collect::<Vec<&str>>()
            .join("\n");
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{height:.0}\"><rect width=\"{}\" height=\"{height:.0}\" fill=\"{background}\"/><g transform=\"translate(0,{neg:.0})\">\n{body}\n</g></svg>",
            request.cols * request.cell.0,
            request.cols * request.cell.0,
        );
        let mut options = Options::default();
        options.fontdb = fontdb.clone();
        let tree = Tree::from_str(&svg, &options).with_context(|| "the page cannot be drawn")?;
        let mut pixmap = Pixmap::new(request.cols * request.cell.0, height as u32)
            .context("the page has no size")?;
        resvg::render(&tree, Transform::identity(), &mut pixmap.as_mut());
        // (smaller pieces: less to send to the terminal)
        use image::{
            ImageEncoder, codecs::png::CompressionType, codecs::png::FilterType,
            codecs::png::PngEncoder,
        };
        let mut png = Vec::new();
        PngEncoder::new_with_quality(
            &mut std::io::Cursor::new(&mut png),
            CompressionType::Best,
            FilterType::Adaptive,
        )
        .write_image(
            pixmap.data(),
            pixmap.width(),
            pixmap.height(),
            image::ExtendedColorType::Rgba8,
        )?;
        pieces.push(png);
    }
    Ok(Page {
        sources,
        pieces,
        rows_per_piece,
        total_rows,
        lines: p.lines,
        width: request.cols * request.cell.0,
        cell: request.cell,
    })
}
