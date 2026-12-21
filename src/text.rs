//! The width of a text, as its font draws it.

use fontdb::Family;
use fontdb::Query;
use fontdb::Source;
use ttf_parser::Face;

use crate::svg::fonts;

/// The advance of a text in pixels, with the first font of a family: a sixth
/// of the size for what the font does not have.
pub(crate) fn advance(text: &str, family: &str, px: f32) -> f32 {
    let database = fonts();
    let id = database.query(&Query {
        families: &[Family::Name(family)],
        ..Default::default()
    });
    let Some((Source::File(path), _)) = id.and_then(|id| database.face_source(id)) else {
        return guess(text, px);
    };
    let Ok(data) = std::fs::read(path) else {
        return guess(text, px);
    };
    let Ok(face) = Face::parse(&data, 0) else {
        return guess(text, px);
    };
    let upem = face.units_per_em() as f32;
    let drawn: f32 = text
        .chars()
        .filter_map(|ch| face.glyph_index(ch))
        .map(|id| face.glyph_hor_advance(id).unwrap_or(0) as f32 * px / upem)
        .sum();
    let missing = text
        .chars()
        .filter(|ch| face.glyph_index(*ch).is_none())
        .count();
    drawn + missing as f32 * px * 0.6
}

fn guess(text: &str, px: f32) -> f32 {
    text.chars().count() as f32 * px * 0.6
}
