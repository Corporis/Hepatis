//! The "Kept" note beside the pointer (HEP-KEEP-*; not in Maccy): what was
//! kept, and that ⌘Z takes it back while the note shows. It never takes the
//! keyboard.

use gpui::{Context, IntoElement, ParentElement, Render, Styled, Window, div, px};
use hepatis_core::l10n::t;
use hepatis_core::layout;

use crate::shell::Shell;
use crate::theme::Theme;

pub struct KeptNote {
    pub id: i64,
}

impl Render for KeptNote {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shell = cx.global::<Shell>();
        let theme = Theme::of(window, shell.accent);
        let item = shell.app.history.get(self.id);
        let title = match item {
            Some(item) if !item.title.trim().is_empty() => item.title.clone(),
            Some(item) if item.has_image() => t("Image").to_string(),
            _ => String::new(),
        };
        let radius = px(shell.metrics.window_corner_radius() as f32);
        div()
            .size_full()
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .rounded(radius)
            .bg(theme.background)
            .text_color(theme.text)
            .text_size(px(13.0))
            .font_family(".SystemUIFont")
            .child(
                div()
                    .flex_none()
                    .size(px(layout::KEPT_MARK_SIZE as f32 * 2.0))
                    .rounded_full()
                    .bg(theme.accent),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(t("Kept")))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_color(theme.secondary)
                                    .child(title),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(theme.secondary)
                            .child(t("⌘Z to undo")),
                    ),
            )
    }
}
