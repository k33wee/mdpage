//! The inline content of a block of Markdown: words with their styles, the
//! spaces between them, pictures and badges.

use pulldown_cmark::{Event, Tag, TagEnd};

/// The value of an attribute of an HTML tag.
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

/// The picture an `<img>` tag shows.
pub(crate) fn picture_from_tag(tag: &str) -> Option<Picture> {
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
pub(crate) fn parse(events: &[Event]) -> Vec<Inline> {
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
                    if !title.is_empty()
                        && let Some(p) = picture.as_mut()
                    {
                        p.alt = title.to_string();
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
                            out.push(Inline::Word(Word::space(style)));
                            pending_space = false;
                        }
                        out.push(Inline::Word(Word::new(piece, style)));
                    }
                }
            }
            Event::Code(text) => {
                if pending_space {
                    out.push(Inline::Word(Word::space(style)));
                }
                let code = Style {
                    code: true,
                    ..style
                };
                out.push(Inline::Word(Word::new(text, code)));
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

/// A badge in a `<!--badge label|message|colour-->` comment.
pub(crate) fn badge_from_html(html: &str) -> Option<Inline> {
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
pub(crate) fn is_inline(event: &Event) -> bool {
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
pub(crate) fn badges_in(html: &str) -> Vec<Inline> {
    html.split("<!--badge")
        .skip(1)
        .filter_map(|rest| badge_from_html(&format!("<!--badge{rest}")))
        .collect()
}

/// How a word is written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Style {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    /// In the font of the terminal, on a box.
    pub code: bool,
    pub link: bool,
}

/// A word of a line, or the space before one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Word {
    /// Empty for a space.
    pub text: String,
    pub style: Style,
    pub space: bool,
}

impl Word {
    pub(crate) fn new(text: &str, style: Style) -> Self {
        Self {
            text: text.to_string(),
            style,
            space: false,
        }
    }

    /// The space before a word.
    pub(crate) fn space(style: Style) -> Self {
        Self {
            text: String::new(),
            style,
            space: true,
        }
    }
}

impl Style {
    pub(crate) fn weight(&self) -> Weight {
        if self.bold {
            Weight::Bold
        } else {
            Weight::Normal
        }
    }
}

/// A picture of the document, by its path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Picture {
    pub path: String,
    /// What it shows: the line of the buffer under it.
    pub alt: String,
    /// A width the document asks for, in pixels.
    pub width: Option<u32>,
}

/// The weight of a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Weight {
    Normal,
    Bold,
}

/// Something in the line of a block.
#[derive(Clone, Debug)]
pub(crate) enum Inline {
    Word(Word),
    /// A line break the document asks for.
    Break,
    Picture(Picture),
    /// A badge like the ones of shields.io.
    Badge {
        label: String,
        message: String,
        colour: String,
    },
}

/// A list being drawn: the number of its next item, `None` for bullets.
#[derive(Debug)]
pub(crate) struct List {
    pub ordered: Option<u64>,
}

#[cfg(test)]
mod tests {
    use pulldown_cmark::Parser;

    use super::Inline;
    use super::Style;
    use super::Weight;
    use super::parse;

    fn words(markdown: &str) -> Vec<String> {
        let events: Vec<_> = Parser::new(markdown).collect();
        parse(&events)
            .into_iter()
            .filter_map(|item| match item {
                Inline::Word(word) => Some(if word.space {
                    " ".to_string()
                } else {
                    word.text
                }),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_line_of_the_file_inside_a_paragraph_is_a_space() {
        assert_eq!(words("one two"), ["one", " ", "two"]);
        assert_eq!(words("or\nenter"), ["or", " ", "enter"]);
    }

    #[test]
    fn a_code_span_is_a_word_in_code() {
        let events: Vec<_> = Parser::new("a `b` c").collect();
        let texts: Vec<(String, bool)> = parse(&events)
            .into_iter()
            .filter_map(|item| match item {
                Inline::Word(word) if !word.space => Some((word.text, word.style.code)),
                _ => None,
            })
            .collect();
        assert_eq!(
            texts,
            [("a".into(), false), ("b".into(), true), ("c".into(), false)]
        );
    }

    #[test]
    fn the_weight_of_a_style() {
        assert_eq!(Style::default().weight(), Weight::Normal);
        assert_eq!(
            Style {
                bold: true,
                ..Style::default()
            }
            .weight(),
            Weight::Bold
        );
    }
}
