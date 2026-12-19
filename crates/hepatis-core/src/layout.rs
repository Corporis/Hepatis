//! The popup's measures and where it opens. Points; rectangles have their
//! origin at the bottom left and y grows upwards, as on the Mac's screen.

use crate::settings::{PopupPosition, Settings};

pub const VERTICAL_PADDING: f64 = 5.0;
pub const HORIZONTAL_PADDING: f64 = 5.0;
pub const SEPARATOR_PADDING: f64 = 6.0;
pub const MINIMUM_PREVIEW_HEIGHT: f64 = 150.0;
pub const SEARCH_FIELD_HEIGHT: f64 = 23.0;
pub const SEARCH_ICON_SIZE: f64 = 11.0;
pub const APP_ICON_SIZE: f64 = 15.0;
pub const SWATCH_SIZE: f64 = 12.0;
/// The dot of a kept row (HEP-KEEP-004; not in Maccy).
pub const KEPT_MARK_SIZE: f64 = 6.0;
pub const THUMBNAIL_MAX_WIDTH: f64 = 340.0;
pub const ROW_TRAILING_PADDING: f64 = 10.0;
/// Above and below a thumbnail in its row.
pub const IMAGE_ROW_PADDING: f64 = 5.0;
/// Opacity of the accent colour behind the selected row, and of the
/// shortcut at a row's right.
pub const SELECTION_OPACITY: f64 = 0.8;
pub const SHORTCUT_OPACITY: f64 = 0.7;
pub const RESIZE_SECONDS: f64 = 0.2;
/// The search is run this long after the last change of the query.
pub const SEARCH_THROTTLE_SECONDS: f64 = 0.2;

/// The measures that changed with macOS 26.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub item_height: f64,
    pub corner_radius: f64,
}

impl Metrics {
    pub fn for_macos(major: u32) -> Self {
        if major >= 26 {
            Self { item_height: 24.0, corner_radius: 7.0 }
        } else {
            Self { item_height: 22.0, corner_radius: 4.0 }
        }
    }

    /// Room for three rows, whatever is in the list.
    pub fn minimum_list_height(&self) -> f64 {
        3.0 * self.item_height
    }

    /// The window's own corners: a row's, moved out by the padding.
    pub fn window_corner_radius(&self) -> f64 {
        self.corner_radius + HORIZONTAL_PADDING
    }
}

/// The space left of a row's app icon.
pub const APP_ICON_LEADING: f64 = 4.0;

/// Space before a row's title: less when an app icon stands there.
pub fn row_leading_padding(settings: &Settings) -> f64 {
    if settings.show_application_icons { 5.0 } else { 10.0 }
}

/// The parts of the popup around the list, as the view measured them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Chrome {
    pub header: f64,
    pub footer: f64,
}

/// How tall the preview must be to show all of itself, as Maccy's does: the
/// toolbar, the image at the pane's width (else room for text), a line, and
/// `lines` lines of what is known about the copy.
pub fn preview_height(image: Option<(f64, f64)>, pane_width: f64, lines: usize) -> f64 {
    const TOOLBAR: f64 = 23.0;
    const GAP: f64 = 8.0;
    const LINE: f64 = 16.0;
    const TEXT: f64 = 200.0;
    const BOTTOM: f64 = 12.0;
    let body = match image {
        Some((width, height)) if width > 0.0 => height * width.min(pane_width) / width,
        _ => TEXT,
    };
    VERTICAL_PADDING + TOOLBAR + GAP + body + GAP + 1.0 + GAP + lines as f64 * LINE + BOTTOM
}

/// How tall the popup is for a list of `list` points: never less than three
/// rows, nor than the preview needs while it shows (`preview`), never more
/// than the user made it.
pub fn popup_height(
    list: f64,
    chrome: Chrome,
    metrics: Metrics,
    settings: &Settings,
    preview: Option<f64>,
) -> f64 {
    let around = chrome.header + chrome.footer;
    let mut minimum = metrics.minimum_list_height() + around;
    if let Some(needed) = preview {
        minimum = minimum.max(MINIMUM_PREVIEW_HEIGHT.max(needed));
    }
    minimum = minimum.max(chrome.header + VERTICAL_PADDING);
    (list + around).max(minimum).min(settings.window_size.1)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self { x, y, width, height }
    }

    pub fn max_x(&self) -> f64 {
        self.x + self.width
    }

    pub fn max_y(&self) -> f64 {
        self.y + self.height
    }

    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.x < self.max_x() && p.y >= self.y && p.y < self.max_y()
    }

    fn centered(&self, size: Size) -> Point {
        Point {
            x: self.x + (self.width - size.width) / 2.0,
            y: self.y + (self.height - size.height) / 2.0,
        }
    }
}

/// What the platform knows when the popup is about to open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surroundings {
    pub mouse: Point,
    /// Visible frame of the screen under the mouse.
    pub mouse_screen: Option<Rect>,
    /// Visible frame of the screen the settings choose for the popup.
    pub popup_screen: Option<Rect>,
    /// Frame of the front app's window.
    pub front_window: Option<Rect>,
    /// The menu bar icon and the visible frame of its screen.
    pub status_item: Option<(Rect, Rect)>,
}

/// The bottom-left corner the popup opens at. A position that cannot be
/// worked out falls back to the cursor.
pub fn origin(at: PopupPosition, size: Size, around: &Surroundings, settings: &Settings) -> Point {
    match at {
        PopupPosition::Center => {
            if let Some(screen) = around.popup_screen {
                return screen.centered(size);
            }
        }
        PopupPosition::Window => {
            if let Some(window) = around.front_window {
                return window.centered(size);
            }
        }
        PopupPosition::StatusItem => {
            if let Some((icon, screen)) = around.status_item {
                let below = Point { x: icon.x, y: icon.y - size.height };
                return constrained(below, size, Some(screen));
            }
        }
        PopupPosition::LastPosition => {
            if let Some(screen) = around.popup_screen {
                // The remembered point is the top middle of the popup.
                let (fx, fy) = settings.window_position;
                return Point {
                    x: screen.x + screen.width * fx - size.width / 2.0,
                    y: screen.y + screen.height * fy - size.height,
                };
            }
        }
        PopupPosition::Cursor => {}
    }
    let under = Point { x: around.mouse.x, y: around.mouse.y - size.height };
    constrained(under, size, around.mouse_screen)
}

/// Keeps the popup from spilling over to the next screen.
fn constrained(origin: Point, size: Size, screen: Option<Rect>) -> Point {
    let Some(screen) = screen else { return origin };
    Point {
        x: origin.x.max(screen.x).min(screen.max_x() - size.width),
        y: origin.y.max(screen.y).min(screen.max_y() - size.height),
    }
}

/// Neither the list nor the preview is made narrower than this.
pub const MINIMUM_CONTENT_WIDTH: f64 = 200.0;
pub const MINIMUM_PREVIEW_WIDTH: f64 = 200.0;

/// The widths of the list and of the preview after the user resized the
/// popup to `width`: with the preview open, the part whose half the
/// pointer is on takes the change, as in Maccy. `preview_left` is None
/// when the preview is closed.
pub fn resized(
    width: f64,
    pointer_x: f64,
    preview_left: Option<bool>,
    content: f64,
    preview: f64,
) -> (f64, f64) {
    let Some(left) = preview_left else {
        return (width.max(MINIMUM_CONTENT_WIDTH).round(), preview);
    };
    let on_preview = if left { pointer_x <= width / 2.0 } else { pointer_x > width / 2.0 };
    if on_preview {
        (content, (width - content).max(MINIMUM_PREVIEW_WIDTH).round())
    } else {
        ((width - preview).max(MINIMUM_CONTENT_WIDTH).round(), preview)
    }
}

/// The position to remember after the popup was dragged or resized: its top
/// middle as fractions of the screen. `content_width` leaves the preview out.
pub fn remembered_position(frame: Rect, content_width: f64, screen: Rect) -> (f64, f64) {
    let anchor_x = frame.x + content_width / 2.0 - screen.x;
    let anchor_y = frame.max_y() - screen.y;
    (anchor_x / screen.width, anchor_y / screen.height)
}

/// The "Kept" note (HEP-KEEP-*; not in Maccy).
pub const KEPT_NOTE_SIZE: Size = Size { width: 280.0, height: 54.0 };
/// How far from the pointer the note sits, right and below.
const KEPT_NOTE_OFFSET: f64 = 16.0;

/// The bottom-left corner of the "Kept" note: right of and below the
/// pointer, inside the visible screen.
pub fn kept_note_origin(mouse: Point, screen: Option<Rect>) -> Point {
    let size = KEPT_NOTE_SIZE;
    let mut at =
        Point { x: mouse.x + KEPT_NOTE_OFFSET, y: mouse.y - KEPT_NOTE_OFFSET - size.height };
    if let Some(screen) = screen {
        at.x = at.x.min(screen.max_x() - size.width).max(screen.x);
        if at.y < screen.y {
            // No room below: above the pointer.
            at.y = mouse.y + KEPT_NOTE_OFFSET;
        }
        at.y = at.y.min(screen.max_y() - size.height).max(screen.y);
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect::new(0.0, 0.0, 1440.0, 875.0);
    const SIZE: Size = Size { width: 450.0, height: 300.0 };

    fn around(mouse: Point) -> Surroundings {
        Surroundings {
            mouse,
            mouse_screen: Some(SCREEN),
            popup_screen: Some(SCREEN),
            front_window: Some(Rect::new(100.0, 100.0, 800.0, 600.0)),
            status_item: Some((Rect::new(1200.0, 875.0, 24.0, 25.0), SCREEN)),
        }
    }

    #[test]
    fn at_the_cursor_the_popup_hangs_from_the_pointer() {
        let settings = Settings::default();
        let at =
            origin(PopupPosition::Cursor, SIZE, &around(Point { x: 500.0, y: 600.0 }), &settings);
        assert_eq!(at, Point { x: 500.0, y: 300.0 });
    }

    #[test]
    fn near_an_edge_it_stays_on_the_screen() {
        let settings = Settings::default();
        let at =
            origin(PopupPosition::Cursor, SIZE, &around(Point { x: 1400.0, y: 100.0 }), &settings);
        assert_eq!(at, Point { x: 990.0, y: 0.0 });
    }

    #[test]
    fn under_the_menu_bar_icon() {
        let settings = Settings::default();
        let at =
            origin(PopupPosition::StatusItem, SIZE, &around(Point { x: 0.0, y: 0.0 }), &settings);
        assert_eq!(at, Point { x: 990.0, y: 575.0 });
    }

    #[test]
    fn centred_in_the_window_and_on_the_screen() {
        let settings = Settings::default();
        let here = around(Point { x: 0.0, y: 0.0 });
        assert_eq!(
            origin(PopupPosition::Window, SIZE, &here, &settings),
            Point { x: 275.0, y: 250.0 }
        );
        assert_eq!(
            origin(PopupPosition::Center, SIZE, &here, &settings),
            Point { x: 495.0, y: 287.5 }
        );
    }

    #[test]
    fn the_last_position_round_trips() {
        let mut settings = Settings::default();
        let frame = Rect::new(300.0, 400.0, SIZE.width, SIZE.height);
        settings.window_position = remembered_position(frame, SIZE.width, SCREEN);
        let here = around(Point { x: 0.0, y: 0.0 });
        let at = origin(PopupPosition::LastPosition, SIZE, &here, &settings);
        assert!((at.x - 300.0).abs() < 1e-9 && (at.y - 400.0).abs() < 1e-9);
    }

    #[test]
    fn without_a_front_window_it_falls_back_to_the_cursor() {
        let settings = Settings::default();
        let mut here = around(Point { x: 500.0, y: 600.0 });
        here.front_window = None;
        assert_eq!(
            origin(PopupPosition::Window, SIZE, &here, &settings),
            Point { x: 500.0, y: 300.0 }
        );
    }

    #[test]
    fn the_height_keeps_three_rows_and_stops_at_the_users_size() {
        let settings = Settings::default();
        let metrics = Metrics::for_macos(15);
        let chrome = Chrome { header: 33.0, footer: 105.0 };
        assert_eq!(popup_height(0.0, chrome, metrics, &settings, None), 66.0 + 138.0);
        assert_eq!(popup_height(220.0, chrome, metrics, &settings, None), 358.0);
        assert_eq!(popup_height(5000.0, chrome, metrics, &settings, None), 800.0);
        // One copy with its preview open: tall enough for all of the preview.
        let preview = preview_height(Some((1600.0, 900.0)), 376.0, 6);
        assert_eq!(popup_height(30.0, chrome, metrics, &settings, Some(preview)), preview);
        assert_eq!(popup_height(30.0, chrome, metrics, &settings, Some(5000.0)), 800.0);
        assert_eq!(Metrics::for_macos(26).item_height, 24.0);
    }

    #[test]
    fn a_resize_widens_the_side_being_dragged() {
        // Closed: the list takes it all, never under 200.
        assert_eq!(resized(500.0, 490.0, None, 450.0, 400.0), (500.0, 400.0));
        assert_eq!(resized(120.0, 110.0, None, 450.0, 400.0), (200.0, 400.0));
        // Open on the right: the right edge is the preview's.
        assert_eq!(resized(900.0, 890.0, Some(false), 450.0, 400.0), (450.0, 450.0));
        assert_eq!(resized(900.0, 5.0, Some(false), 450.0, 400.0), (500.0, 400.0));
        // Open on the left: the left edge is.
        assert_eq!(resized(900.0, 5.0, Some(true), 450.0, 400.0), (450.0, 450.0));
        assert_eq!(resized(500.0, 495.0, Some(true), 450.0, 400.0), (200.0, 400.0));
    }

    #[test]
    fn the_kept_note_sits_below_right_of_the_pointer_and_on_screen() {
        let screen = Some(Rect::new(0.0, 0.0, 1000.0, 800.0));
        let size = KEPT_NOTE_SIZE;
        let at = kept_note_origin(Point { x: 100.0, y: 500.0 }, screen);
        assert_eq!(at, Point { x: 116.0, y: 500.0 - 16.0 - size.height });
        // At the right edge it moves left; at the bottom it goes above.
        let at = kept_note_origin(Point { x: 990.0, y: 10.0 }, screen);
        assert_eq!(at, Point { x: 1000.0 - size.width, y: 26.0 });
        assert_eq!(kept_note_origin(Point { x: 5.0, y: 5.0 }, None).x, 21.0);
    }
}
