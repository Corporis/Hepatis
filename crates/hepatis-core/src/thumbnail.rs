//! Images in the list and in the preview. A row shows a thumbnail at most
//! 340 points wide and "image height" tall, never larger than the image.

use std::io::Cursor;

use image::{DynamicImage, ImageFormat, ImageReader};

/// The size an image of `width` × `height` is drawn at inside a box of
/// `max_width` × `max_height`: as large as fits, and never enlarged.
pub fn fit(width: f64, height: f64, max_width: f64, max_height: f64) -> (f64, f64) {
    if width <= 0.0 || height <= 0.0 {
        return (0.0, 0.0);
    }
    let scale = (max_width / width).min(max_height / height).min(1.0);
    (width * scale, height * scale)
}

/// The box a row's thumbnail fits in, in points.
pub fn row_box(image_max_height: u32) -> (f64, f64) {
    (crate::layout::THUMBNAIL_MAX_WIDTH, image_max_height as f64)
}

/// An image read from its pasteboard data.
#[derive(Clone, Debug, PartialEq)]
pub struct Thumbnail {
    /// The image's own size, in pixels.
    pub width: u32,
    pub height: u32,
    /// A PNG at `scale` × the size it is drawn at.
    pub png: Vec<u8>,
    /// The size it is drawn at, in points.
    pub points: (f64, f64),
}

/// Whether this crate can read the format; HEIC is left to the platform.
pub fn readable(kind: &str) -> bool {
    format(kind).is_some()
}

fn format(kind: &str) -> Option<ImageFormat> {
    use crate::pasteboard as pb;
    match kind {
        pb::PNG => Some(ImageFormat::Png),
        pb::JPEG => Some(ImageFormat::Jpeg),
        pb::TIFF => Some(ImageFormat::Tiff),
        _ => None,
    }
}

fn decode(kind: &str, bytes: &[u8]) -> Option<DynamicImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes));
    match format(kind) {
        Some(format) => reader.set_format(format),
        None => reader = reader.with_guessed_format().ok()?,
    }
    reader.decode().ok()
}

/// Reads an image and makes its thumbnail for a box of `max` points, drawn
/// at `scale` pixels a point. Slow for a large image: call it off the main
/// thread.
pub fn make(kind: &str, bytes: &[u8], max: (f64, f64), scale: f64) -> Option<Thumbnail> {
    let image = decode(kind, bytes)?;
    let (width, height) = (image.width(), image.height());
    let points = fit(width as f64, height as f64, max.0, max.1);
    let pixels = (
        ((points.0 * scale).round() as u32).clamp(1, width.max(1)),
        ((points.1 * scale).round() as u32).clamp(1, height.max(1)),
    );
    let small = if pixels == (width, height) { image } else { image.thumbnail(pixels.0, pixels.1) };
    let mut png = Vec::new();
    small.write_to(&mut Cursor::new(&mut png), ImageFormat::Png).ok()?;
    Some(Thumbnail { width, height, png, points })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pasteboard as pb;
    use image::{Rgba, RgbaImage};

    fn png(width: u32, height: u32) -> Vec<u8> {
        let image = RgbaImage::from_pixel(width, height, Rgba([200, 30, 30, 255]));
        let mut bytes = Vec::new();
        image.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png).unwrap();
        bytes
    }

    #[test]
    fn fitting_keeps_the_shape_and_never_enlarges() {
        assert_eq!(fit(1000.0, 500.0, 340.0, 40.0), (80.0, 40.0));
        assert_eq!(fit(3400.0, 100.0, 340.0, 40.0), (340.0, 10.0));
        assert_eq!(fit(20.0, 10.0, 340.0, 40.0), (20.0, 10.0));
        assert_eq!(fit(0.0, 10.0, 340.0, 40.0), (0.0, 0.0));
    }

    #[test]
    fn a_thumbnail_is_drawn_at_twice_its_size_on_retina() {
        let thumb = make(pb::PNG, &png(400, 200), row_box(40), 2.0).unwrap();
        assert_eq!((thumb.width, thumb.height), (400, 200));
        assert_eq!(thumb.points, (80.0, 40.0));
        let small = image::load_from_memory(&thumb.png).unwrap();
        assert_eq!((small.width(), small.height()), (160, 80));
    }

    #[test]
    fn a_small_image_is_left_as_it_is() {
        let thumb = make(pb::PNG, &png(16, 16), row_box(40), 2.0).unwrap();
        assert_eq!(thumb.points, (16.0, 16.0));
        assert_eq!(image::load_from_memory(&thumb.png).unwrap().width(), 16);
    }

    #[test]
    fn what_cannot_be_read_gives_nothing() {
        assert_eq!(make(pb::PNG, b"not an image", row_box(40), 2.0), None);
        assert!(!readable(pb::HEIC));
        assert!(readable(pb::TIFF));
    }
}
