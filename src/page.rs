//! The page: a Markdown document laid out and drawn the way GitHub shows it,
//! in pieces of terminal rows.
//!
//! Every line of text is exactly so many rows tall as its font needs; the
//! lines of the page (what a buffer shows under the picture) are written next
//! to it, so that the two scroll together: row for row, line for line.

use anyhow::Result;
use pulldown_cmark::Event;
use pulldown_cmark::Options as MarkdownOptions;
use pulldown_cmark::Parser;
use pulldown_cmark::Tag;
use pulldown_cmark::TagEnd;

use crate::cell::Cell;
use crate::inline::List;
use crate::inline::Picture;
use crate::inline::badges_in;
use crate::inline::is_inline;
use crate::inline::picture_from_tag;
use crate::painter::Painter;
use crate::png;
use crate::request::Request;
use crate::svg;

/// A page drawn: the lines of the buffer under it, and the picture over it.
#[derive(Debug)]
pub(crate) struct Page {
    /// The PNG of every piece of rows, in order.
    pub pieces: Vec<Vec<u8>>,
    /// The rows of every piece.
    pub rows_per_piece: u32,
    pub total_rows: u32,
    /// The text of every row: the lines of the buffer.
    pub lines: Vec<String>,
    /// For every row, the line of the file it shows (0 for none).
    pub sources: Vec<u32>,
    pub width: u32,
    pub cell: Cell,
}

/// The page of a request.
pub(crate) fn render(request: &Request) -> Result<Page> {
    let options = MarkdownOptions::ENABLE_TABLES
        | MarkdownOptions::ENABLE_STRIKETHROUGH
        | MarkdownOptions::ENABLE_TASKLISTS;
    // every event, and the byte of the markdown it starts at
    let (events, offsets): (Vec<Event>, Vec<usize>) = Parser::new_ext(request.markdown, options)
        .into_offset_iter()
        .map(|(event, range)| (event, range.start))
        .unzip();
    // the byte every line of the markdown starts at
    let mut starts = vec![0];
    for (at, byte) in request.markdown.bytes().enumerate() {
        if byte == b'\n' {
            starts.push(at + 1);
        }
    }
    let mut painter = Painter::new(request);
    let page_width = painter.width();
    let mut index = 0;
    while index < events.len() {
        painter.source = starts.partition_point(|start| *start <= offsets[index]) as u32;
        match &events[index] {
            Event::Start(Tag::Paragraph) => {
                let end = block_end(&events, index, |event| {
                    matches!(event, Event::End(TagEnd::Paragraph))
                });
                painter.flow(&events[index + 1..end]);
                index = end + 1;
            }
            Event::Start(Tag::Heading { level, .. }) => {
                let end = block_end(&events, index, |event| {
                    matches!(event, Event::End(TagEnd::Heading(_)))
                });
                painter.heading(&events[index + 1..end], *level);
                index = end + 1;
            }
            Event::Start(Tag::CodeBlock(_)) => {
                let end = block_end(&events, index, |event| {
                    matches!(event, Event::End(TagEnd::CodeBlock))
                });
                let text: String = events[index + 1..end]
                    .iter()
                    .filter_map(|event| match event {
                        Event::Text(text) => Some(text.to_string()),
                        _ => None,
                    })
                    .collect();
                painter.code_block(&text);
                index = end + 1;
            }
            Event::Start(Tag::BlockQuote(_)) => {
                let from = painter.rows as f32 * painter.cell_height();
                painter.quote_from.push(from);
                index += 1;
            }
            Event::End(TagEnd::BlockQuote(_)) => {
                let from = painter.quote_from.pop().unwrap_or(0.0);
                let to = painter.rows as f32 * painter.cell_height();
                if to > from {
                    painter.rect(0.0, from, 3.0, to - from, request.theme.rule, 0.0);
                }
                index += 1;
            }
            Event::Start(Tag::List(start)) => {
                painter.lists.push(List { ordered: *start });
                index += 1;
            }
            Event::End(TagEnd::List(_)) => {
                painter.lists.pop();
                if painter.lists.is_empty() {
                    painter.take_rows(1);
                }
                index += 1;
            }
            Event::Start(Tag::Item) => {
                painter.marker = Some(next_marker(&mut painter.lists));
                index += 1;
            }
            Event::Rule => {
                if painter.rows > 0 {
                    painter.take_rows(1);
                }
                let y = painter.take_rows(1);
                painter.rect(
                    0.0,
                    y + painter.cell_height() / 2.0,
                    page_width,
                    1.0,
                    request.theme.rule,
                    0.0,
                );
                painter.take_rows(1);
                index += 1;
            }
            Event::Start(Tag::Table(_)) => {
                let end = block_end(&events, index, |event| {
                    matches!(event, Event::End(TagEnd::Table))
                });
                painter.table(&events[index..end]);
                index = end + 1;
            }
            Event::Html(html) | Event::InlineHtml(html) => {
                html_block(&mut painter, html.trim(), page_width);
                index += 1;
            }
            other => {
                // the text of a tight list item: a paragraph without its tags
                if is_inline(other) {
                    let mut end = index;
                    while end < events.len() && is_inline(&events[end]) {
                        end += 1;
                    }
                    painter.flow(&events[index..end]);
                    index = end;
                } else {
                    if let Event::TaskListMarker(checked) = other {
                        let marker = if *checked { "[x]" } else { "[ ]" };
                        painter.marker = Some(marker.to_string());
                    }
                    index += 1;
                }
            }
        }
    }
    finish(request, painter)
}

/// The index of the event that ends the block starting at `index`.
fn block_end(events: &[Event], index: usize, is_end: impl Fn(&Event) -> bool) -> usize {
    events[index..]
        .iter()
        .position(is_end)
        .map_or(events.len(), |at| index + at)
}

/// The marker of the next item of the innermost list.
fn next_marker(lists: &mut [List]) -> String {
    let Some(list) = lists.last_mut() else {
        return "•".to_string();
    };
    match list.ordered {
        Some(number) => {
            list.ordered = Some(number + 1);
            format!("{number}.")
        }
        None => "•".to_string(),
    }
}

/// The HTML of a line: a centred block opened or closed, pictures, badges.
fn html_block(painter: &mut Painter, html: &str, page_width: f32) {
    if html == "<!--center-->" {
        painter.centered = true;
    } else if html == "<!--/center-->" {
        painter.centered = false;
    } else if html.contains("<img") {
        // the pictures of a line, side by side
        let pictures: Vec<Picture> = html
            .split('<')
            .filter(|part| part.starts_with("img"))
            .filter_map(|part| picture_from_tag(&format!("<{part}")))
            .collect();
        if !pictures.is_empty() {
            painter.pictures(&pictures, page_width);
            painter.take_rows(1);
        }
    } else if html.contains("<!--badge") {
        let items = badges_in(html);
        if !items.is_empty() {
            painter.badges(&items);
        }
    }
}

/// The lines and the sources of every row, and the pieces of the page.
fn finish(request: &Request, mut painter: Painter) -> Result<Page> {
    let rows = painter.rows as usize;
    painter.lines.resize(rows, String::new());
    painter.row_sources.resize(rows, 0);
    // the row says which line of the file it shows
    let sources: Vec<u32> = painter
        .row_sources
        .iter()
        .map(|line| source_line(&request.map, *line))
        .collect();
    let rows_per_piece = request.rows_per_piece.max(1);
    let pieces_count = painter.rows.div_ceil(rows_per_piece).max(1);
    let mut pieces = Vec::with_capacity(pieces_count as usize);
    for piece in 0..pieces_count {
        pieces.push(piece_png(
            request,
            &painter,
            piece * rows_per_piece,
            rows_per_piece,
        )?);
    }
    Ok(Page {
        pieces,
        rows_per_piece,
        total_rows: painter.rows,
        lines: painter.lines,
        sources,
        width: request.cols * request.cell.width,
        cell: request.cell,
    })
}

/// The line of the file a row shows: through the map of the request, unless
/// there is none.
fn source_line(map: &[u32], line: u32) -> u32 {
    if line == 0 || map.is_empty() {
        return line;
    }
    map.get(line as usize - 1).copied().unwrap_or(0)
}

/// The PNG of the rows of one piece of the page.
fn piece_png(
    request: &Request,
    painter: &Painter,
    first_row: u32,
    rows_per_piece: u32,
) -> Result<Vec<u8>> {
    let end_row = (first_row + rows_per_piece).min(painter.rows.max(1));
    let height = (end_row - first_row) as f32 * painter.cell_height();
    // a piece holds only what is in its rows
    let body: Vec<&str> = painter
        .body
        .iter()
        .filter(|element| element.first_row < end_row && element.end_row > first_row)
        .map(|element| element.svg.as_str())
        .collect();
    let width = request.cols * request.cell.width;
    let offset = -(first_row as f32 * painter.cell_height());
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height:.0}\">\
<rect width=\"{width}\" height=\"{height:.0}\" fill=\"{background}\"/>\
<g transform=\"translate(0,{offset:.0})\">\n{body}\n</g></svg>",
        background = request.theme.background,
        body = body.join("\n"),
    );
    png::encode(&svg::draw(&svg, width, height as u32, "page")?)
}
