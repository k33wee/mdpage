//! PNG: the bytes the terminal shows.

use anyhow::Result;
use image::codecs::png::CompressionType;
use image::codecs::png::FilterType;
use image::codecs::png::PngEncoder;
use resvg::tiny_skia::Pixmap;

/// The pixmap as PNG, as small as it gets: a page is many pieces to send.
pub(crate) fn encode(pixmap: &Pixmap) -> Result<Vec<u8>> {
    use image::ImageEncoder;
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
    Ok(png)
}

/// The pixmap as PNG on an output.
pub(crate) fn write(pixmap: &Pixmap, out: &mut dyn std::io::Write) -> Result<()> {
    out.write_all(&pixmap.encode_png()?)?;
    out.flush()?;
    Ok(())
}
