//! SVG: drawn with the fonts of the system, as pixels.

use std::sync::Arc;
use std::sync::OnceLock;

use anyhow::Context;
use anyhow::Result;
use fontdb::Database;
use image::DynamicImage;
use resvg::tiny_skia::Pixmap;
use resvg::tiny_skia::Transform;
use resvg::usvg::Options;
use resvg::usvg::Tree;

/// The fonts of the system, loaded once.
pub(crate) fn fonts() -> &'static Arc<Database> {
    static FONTS: OnceLock<Arc<Database>> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut database = Database::new();
        database.load_system_fonts();
        Arc::new(database)
    })
}

/// An SVG document of the size given, as pixels. `what` names the thing
/// drawn in the errors.
pub(crate) fn draw(svg: &str, width: u32, height: u32, what: &str) -> Result<Pixmap> {
    let tree =
        Tree::from_str(svg, &options()).with_context(|| format!("the {what} cannot be drawn"))?;
    let mut pixmap =
        Pixmap::new(width, height).with_context(|| format!("the {what} has no size"))?;
    resvg::render(&tree, Transform::identity(), &mut pixmap.as_mut());
    Ok(pixmap)
}

/// An SVG document at its own size, as pixels.
pub(crate) fn pixels(data: &[u8]) -> Result<DynamicImage> {
    let tree = Tree::from_data(data, &options()).context("the SVG cannot be read")?;
    let size = tree.size();
    let mut pixmap =
        Pixmap::new(size.width() as u32, size.height() as u32).context("the SVG has no size")?;
    resvg::render(&tree, Transform::identity(), &mut pixmap.as_mut());
    Ok(to_image(&pixmap))
}

/// A text in an SVG document: `&`, `<` and `>` escaped.
pub(crate) fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn options() -> Options<'static> {
    Options {
        fontdb: fonts().clone(),
        ..Default::default()
    }
}

fn to_image(pixmap: &Pixmap) -> DynamicImage {
    let pixels = image::RgbaImage::from_fn(pixmap.width(), pixmap.height(), |x, y| {
        let pixel = pixmap
            .pixel(x, y)
            .expect("a pixel inside the pixmap is in the pixmap");
        image::Rgba([pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()])
    });
    DynamicImage::ImageRgba8(pixels)
}
