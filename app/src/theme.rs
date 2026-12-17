//! The popup's colours: the system menu's, light and dark.

use gpui::{Hsla, Rgba, Window, WindowAppearance, rgba};

pub struct Theme {
    pub dark: bool,
    pub background: Rgba,
    pub text: Rgba,
    pub secondary: Rgba,
    pub separator: Rgba,
    pub field: Rgba,
    pub accent: Hsla,
    /// Behind selected text: the accent, light.
    pub selection: Hsla,
    pub on_accent: Rgba,
    /// An ordinary window's background, and its buttons and their edges.
    pub window: Rgba,
    pub control: Rgba,
    pub border: Rgba,
}

impl Theme {
    pub fn of(window: &Window, accent: Option<(f32, f32, f32)>) -> Self {
        let (r, g, b) = accent.unwrap_or((0.0, 0.478, 1.0));
        let accent = Hsla::from(Rgba { r, g, b, a: 1.0 });
        let dark =
            matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);
        if dark {
            Self {
                dark: true,
                background: rgba(0x1e1e1e99),
                text: rgba(0xffffffd9),
                secondary: rgba(0xffffff8c),
                separator: rgba(0xffffff1a),
                field: rgba(0xffffff1a),
                accent,
                selection: accent.opacity(0.35),
                on_accent: rgba(0xffffffff),
                window: rgba(0x2a2a2aff),
                control: rgba(0xffffff26),
                border: rgba(0xffffff26),
            }
        } else {
            Self {
                dark: false,
                background: rgba(0xf6f6f699),
                text: rgba(0x000000d9),
                secondary: rgba(0x0000008c),
                separator: rgba(0x0000001a),
                field: rgba(0x0000000f),
                accent,
                selection: accent.opacity(0.35),
                on_accent: rgba(0xffffffff),
                window: rgba(0xecececff),
                control: rgba(0xffffffff),
                border: rgba(0x00000033),
            }
        }
    }
}
