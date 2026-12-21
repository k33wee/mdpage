//! Pictures of any format as pixels, fitted into a rectangle of cells.

use anyhow::Context;
use anyhow::Result;
use clap::ValueEnum;
use image::DynamicImage;
use image::Rgba;
use image::RgbaImage;
use image::imageops::FilterType;
use resvg::tiny_skia::Pixmap;

use crate::cell::Cell;
use crate::svg;

/// How a picture meets the rectangle of cells it is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum Fit {
    /// Fitted into the rectangle, left and top aligned, on a transparent canvas.
    Fit,
    /// Stretched to the rectangle.
    Fill,
}

/// A number of terminal cells, columns by rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Cells {
    pub cols: u32,
    pub rows: u32,
}

/// The pixels of a picture file, of any format.
pub(crate) fn load(file: &str) -> Result<DynamicImage> {
    let data = read(file)?;
    from_bytes(&data, file)
}

/// The bytes of a file; `-` is the standard input.
pub(crate) fn read(file: &str) -> Result<Vec<u8>> {
    use std::io::Read;
    let mut data = Vec::new();
    if file == "-" {
        std::io::stdin().read_to_end(&mut data)?;
    } else {
        data = std::fs::read(file).with_context(|| format!("cannot read {file}"))?;
    }
    Ok(data)
}

/// The pixels of the bytes of a picture of any format, SVG included (of a
/// GIF: the first frame).
pub(crate) fn from_bytes(data: &[u8], file: &str) -> Result<DynamicImage> {
    if is_svg(data) {
        return svg::pixels(data);
    }
    image::guess_format(data)
        .with_context(|| format!("{file}: the image format could not be determined"))?;
    image::load_from_memory(data).with_context(|| format!("{file}: cannot decode"))
}

/// The picture on a transparent canvas of the rectangle.
pub(crate) fn place(picture: &DynamicImage, width: u32, height: u32, fit: Fit) -> Result<Pixmap> {
    use image::GenericImageView;
    let (iw, ih) = picture.dimensions();
    let (w, h) = if fit == Fit::Fill || iw == 0 || ih == 0 {
        (width, height)
    } else {
        let scale = (width as f64 / iw as f64)
            .min(height as f64 / ih as f64)
            .min(1.0);
        (
            ((iw as f64 * scale).round() as u32).max(1),
            ((ih as f64 * scale).round() as u32).max(1),
        )
    };
    let resized = picture
        .resize_exact(w, h, FilterType::Lanczos3)
        .into_rgba8();
    let mut canvas = RgbaImage::from_pixel(width.max(w), height.max(h), Rgba([0, 0, 0, 0]));
    image::imageops::replace(&mut canvas, &resized, 0, 0);
    let mut pixmap = Pixmap::new(canvas.width(), canvas.height())
        .context("the rectangle of cells has no size")?;
    pixmap.data_mut().copy_from_slice(&canvas.into_raw());
    Ok(pixmap)
}

/// The size the picture wants, in cells, when fitted into at most `max`:
/// as wide as the document asks, never larger than the picture or the room.
pub(crate) fn size_in_cells(
    picture: &DynamicImage,
    max: Cells,
    cell: Cell,
    width: Option<u32>,
) -> Cells {
    let (iw, ih) = (picture.width() as f64, picture.height() as f64);
    let wanted = width.map_or(iw, |w| w as f64);
    let scale = wanted.min(iw).min(max.cols as f64 * cell.width as f64) / iw;
    let w = iw * scale;
    let h = (ih * scale).min(max.rows as f64 * cell.height as f64);
    Cells {
        cols: cells(w, cell.width),
        rows: cells(h, cell.height),
    }
}

fn cells(pixels: f64, cell: u32) -> u32 {
    (pixels / cell as f64).ceil().max(1.0) as u32
}

fn is_svg(data: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&data[..data.len().min(1024)]);
    let head = head.trim_start();
    head.starts_with("<svg") || (head.starts_with("<?xml") && head.contains("<svg"))
}
