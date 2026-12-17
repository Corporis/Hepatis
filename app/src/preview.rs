//! The preview beside the popup, as Maccy's: Pin and Delete at the top, the
//! whole text or image, and under a line what is known about the copy.

use gpui::{
    ClickEvent, Context, Div, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    StatefulInteractiveElement, Styled, StyledImage, div, img, px,
};
use hepatis_core::item::Item;
use hepatis_core::pasteboard as pb;
use hepatis_core::preview;
use hepatis_macos::{desktop, text};

use crate::images::Picture;
use crate::popup::Popup;
use crate::shell::Shell;
use crate::theme::Theme;

/// The text the preview shows, read once per item.
#[derive(Default)]
pub struct TextCache(Option<(i64, String)>);

impl TextCache {
    pub fn text(&mut self, shell: &Shell, item: &Item) -> String {
        if let Some((id, text)) = &self.0
            && *id == item.id
        {
            return text.clone();
        }
        let history = &shell.app.history;
        let mut text = history.preview_text(item.id).unwrap_or_default();
        // Only rich text holds it: macOS reads it out.
        if text.is_empty() {
            let rich = |kind, read: fn(&[u8]) -> Option<String>| {
                history.data(item.id, kind).ok().flatten().and_then(|bytes| read(&bytes))
            };
            text = rich(pb::RTF, text::of_rtf)
                .or_else(|| rich(pb::HTML, text::of_html))
                .unwrap_or_default();
        }
        let text = preview::text(&text);
        self.0 = Some((item.id, text.clone()));
        text
    }
}

fn info(label: &'static str, value: String, theme: &Theme) -> Div {
    div()
        .flex()
        .gap_1()
        .child(div().flex_none().text_color(theme.secondary).child(label))
        .child(div().min_w_0().child(value))
}

fn button(id: &'static str, label: String, help: String, theme: &Theme) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .h(px(23.0))
        .px_2()
        .flex()
        .items_center()
        .gap_1()
        .rounded(px(5.0))
        .hover(|button| button.bg(theme.field))
        .child(label)
        .child(div().text_color(theme.secondary).child(help))
}

pub fn render(
    item: &Item,
    text: Option<String>,
    theme: &Theme,
    width: f32,
    cx: &mut Context<Popup>,
) -> Div {
    let pin_clicked = cx.listener(|_, _: &ClickEvent, _, cx| {
        let effects = cx.global_mut::<Shell>().app.pin_clicked();
        Popup::later(effects, cx);
    });
    let delete_clicked = cx.listener(|_, _: &ClickEvent, _, cx| {
        let effects = cx.global_mut::<Shell>().app.delete_clicked();
        Popup::later(effects, cx);
    });
    let shell = cx.global::<Shell>();
    let settings = &shell.app.settings;
    let pin = if item.is_pinned() { "Unpin" } else { "Pin" };
    let toolbar = div()
        .flex()
        .flex_none()
        .gap_1()
        .child(
            button("preview-pin", pin.into(), settings.pin_shortcut.to_string(), theme)
                .on_click(pin_clicked),
        )
        .child(
            button("preview-delete", "Delete".into(), settings.delete_shortcut.to_string(), theme)
                .on_click(delete_clicked),
        );

    // The image as large as the pane allows, never larger than it is.
    let body = if item.has_image() {
        match shell.images.get(item.id) {
            Some(Picture::Ready(ready)) => {
                let (w, h) = (ready.width as f32, ready.height as f32);
                let shown = w.min(width);
                div()
                    .flex_1()
                    .min_h_0()
                    .child(
                        img(ready.full.clone())
                            .max_w(px(width))
                            .max_h_full()
                            .w(px(shown))
                            .h(px(h * shown / w.max(1.0)))
                            .object_fit(ObjectFit::Contain)
                            .rounded(px(5.0)),
                    )
                    .into_any_element()
            }
            _ => div().flex_1().min_h_0().rounded(px(5.0)).bg(theme.field).into_any_element(),
        }
    } else {
        div()
            .id("preview-text")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(div().w_full().whitespace_normal().child(text.unwrap_or_default()))
            .into_any_element()
    };

    let mut lines = Vec::new();
    let application = if item.from_universal_clipboard() {
        Some("iCloud".to_string())
    } else {
        item.application.as_deref().and_then(desktop::app_name)
    };
    if let Some(name) = application {
        let icon = shell.icons.get(item.icon_app());
        // The icon goes between the label and the name, as in Maccy.
        let line = div()
            .flex()
            .gap_1()
            .items_center()
            .child(div().flex_none().text_color(theme.secondary).child("Application:"))
            .children(icon.map(|icon| gpui::img(icon).flex_none().size(gpui::px(11.0))))
            .child(div().min_w_0().child(name));
        lines.push(line);
    }
    if let Some(ready) = shell.images.ready(item.id) {
        lines.push(info("Dimensions:", format!("{}×{}", ready.width, ready.height), theme));
        lines.push(info("Size:", preview::byte_size(ready.bytes), theme));
    }
    lines.push(info("First copy time:", desktop::date_time(item.first_copied_at), theme));
    lines.push(info("Last copy time:", desktop::date_time(item.last_copied_at), theme));
    lines.push(info("Number of copies:", item.number_of_copies.to_string(), theme));

    div()
        .size_full()
        .flex()
        .flex_col()
        .gap_2()
        .px_3()
        .pb_3()
        .pt(px(hepatis_core::layout::VERTICAL_PADDING as f32))
        .child(toolbar)
        .child(body)
        .child(div().h(px(1.0)).flex_none().bg(theme.separator))
        .child(div().flex().flex_none().flex_col().gap(px(2.0)).text_size(px(11.0)).children(lines))
}
