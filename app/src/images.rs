//! The images of the history, read once and kept: a thumbnail for the row
//! and the whole image for the preview. Reading happens off the main thread.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use gpui::{App, Image, ImageFormat};
use hepatis_core::item::Item;
use hepatis_core::pasteboard as pb;
use hepatis_core::thumbnail;

use crate::shell::{self, Shell};

pub struct Ready {
    pub thumbnail: Arc<Image>,
    /// The size the thumbnail is drawn at.
    pub points: (f64, f64),
    /// The image's own size, in pixels, and its size on the pasteboard.
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
    pub full: Arc<Image>,
}

pub enum Picture {
    Loading,
    Ready(Ready),
    /// Not an image anything here can read; the row shows its title.
    Failed,
}

#[derive(Default)]
pub struct Images {
    pictures: HashMap<i64, Picture>,
    /// The "image height" the thumbnails were made for.
    made_for: u32,
}

impl Images {
    pub fn get(&self, id: i64) -> Option<&Picture> {
        self.pictures.get(&id)
    }

    pub fn ready(&self, id: i64) -> Option<&Ready> {
        match self.pictures.get(&id) {
            Some(Picture::Ready(ready)) => Some(ready),
            _ => None,
        }
    }

    /// Forgets images of items that are gone, and every thumbnail when the
    /// image height changed.
    pub fn prune(&mut self, image_max_height: u32, exists: impl Fn(i64) -> bool) {
        if self.made_for != image_max_height {
            self.pictures.clear();
            self.made_for = image_max_height;
        }
        self.pictures.retain(|id, _| exists(*id));
    }
}

/// The apps' icons, by bundle id, made once each on first sight.
#[derive(Default)]
pub struct Icons {
    cache: RefCell<HashMap<Option<String>, Option<Arc<Image>>>>,
}

impl Icons {
    /// The icon of the app with this bundle id (none: the unknown app),
    /// drawn for 16 points at twice the size.
    pub fn get(&self, app: Option<&str>) -> Option<Arc<Image>> {
        let key = app.map(str::to_string);
        if let Some(icon) = self.cache.borrow().get(&key) {
            return icon.clone();
        }
        let icon = hepatis_macos::image::app_icon(app, 32)
            .map(|png| Arc::new(Image::from_bytes(ImageFormat::Png, png)));
        self.cache.borrow_mut().insert(key, icon.clone());
        icon
    }
}

/// A symbol drawn, and its size in points.
pub type Symbol = (Arc<Image>, f64, f64);

/// SF Symbols for the preview's toolbar, white for dark mode or black.
#[derive(Default)]
pub struct Symbols {
    cache: RefCell<HashMap<(&'static str, bool), Option<Symbol>>>,
}

impl Symbols {
    /// The symbol and the size to draw it at, in points.
    pub fn get(&self, name: &'static str, white: bool) -> Option<Symbol> {
        if let Some(symbol) = self.cache.borrow().get(&(name, white)) {
            return symbol.clone();
        }
        let symbol = hepatis_macos::image::symbol(name, 13.0, white)
            .map(|(png, w, h)| (Arc::new(Image::from_bytes(ImageFormat::Png, png)), w, h));
        self.cache.borrow_mut().insert((name, white), symbol.clone());
        symbol
    }
}

/// How tall a row is: an image row fits its thumbnail and 5 points above
/// and below it; while the image is read, the tallest thumbnail.
pub fn row_height(shell: &Shell, item: &Item) -> f64 {
    let base = shell.metrics.item_height;
    if !item.has_image() {
        return base;
    }
    let height = match shell.images.get(item.id) {
        Some(Picture::Ready(ready)) => ready.points.1,
        Some(Picture::Failed) => return base,
        _ => shell.app.settings.image_max_height as f64,
    };
    (height + 2.0 * hepatis_core::layout::IMAGE_ROW_PADDING).max(base)
}

fn format_of(kind: &str) -> ImageFormat {
    match kind {
        pb::JPEG => ImageFormat::Jpeg,
        pb::TIFF => ImageFormat::Tiff,
        _ => ImageFormat::Png,
    }
}

fn read(kind: String, bytes: Vec<u8>, max: (f64, f64), scale: f64) -> Picture {
    let size = bytes.len() as u64;
    // HEIC, and anything else the decoder does not know, goes through macOS.
    let (kind, data) = if thumbnail::readable(&kind) {
        (kind, bytes)
    } else {
        match hepatis_macos::image::to_png(&bytes) {
            Some(png) => (pb::PNG.to_string(), png),
            None => return Picture::Failed,
        }
    };
    let Some(thumb) = thumbnail::make(&kind, &data, max, scale) else { return Picture::Failed };
    Picture::Ready(Ready {
        thumbnail: Arc::new(Image::from_bytes(ImageFormat::Png, thumb.png)),
        points: thumb.points,
        width: thumb.width,
        height: thumb.height,
        bytes: size,
        full: Arc::new(Image::from_bytes(format_of(&kind), data)),
    })
}

/// Starts reading the images of these items that are not read yet.
pub fn load(ids: Vec<i64>, scale: f32, cx: &mut App) {
    for id in ids {
        let shell = cx.global_mut::<Shell>();
        if shell.images.pictures.contains_key(&id) {
            continue;
        }
        let Some(kind) = shell.app.history.get(id).and_then(|i| i.image_kind()) else { continue };
        let kind = kind.to_string();
        let Ok(Some(bytes)) = shell.app.history.data(id, &kind) else {
            shell.images.pictures.insert(id, Picture::Failed);
            continue;
        };
        shell.images.pictures.insert(id, Picture::Loading);
        let max = thumbnail::row_box(shell.app.settings.image_max_height);
        let reading =
            cx.background_executor().spawn(async move { read(kind, bytes, max, scale as f64) });
        cx.spawn(async move |cx| {
            let picture = reading.await;
            cx.update(|cx| {
                let shell = cx.global_mut::<Shell>();
                if let Some(slot) = shell.images.pictures.get_mut(&id) {
                    *slot = picture;
                }
                shell::refresh(cx);
            });
        })
        .detach();
    }
}
