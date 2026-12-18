//! The preview beside the popup, as Maccy's: Pin and Delete at the top, the
//! whole text or image, and under a line what is known about the copy.

use gpui::{
    AppContext, ClickEvent, Context, Div, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, StatefulInteractiveElement, Styled, StyledImage, div, img,
    prelude::FluentBuilder, px,
};
use hepatis_core::item::Item;
use hepatis_core::l10n::t;
use hepatis_core::pasteboard as pb;
use hepatis_core::preview;
use hepatis_core::source;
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
        .child(div().flex_none().text_color(theme.secondary).child(t(label)))
        .child(div().min_w_0().child(value))
}

/// A toolbar button: an SF Symbol, its help on hover, as Maccy's.
fn button(
    id: &'static str,
    symbol: &'static str,
    help: String,
    enabled: bool,
    theme: &Theme,
    shell: &Shell,
) -> gpui::Stateful<Div> {
    let icon = shell.symbols.get(symbol, theme.dark);
    div()
        .id(id)
        .h(px(23.0))
        .min_w(px(23.0))
        .px_1()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(5.0))
        .when(enabled, |button| button.hover(|button| button.bg(theme.field)))
        .when(!enabled, |button| button.opacity(0.4))
        .children(icon.map(|(icon, w, h)| img(icon).w(px(w as f32)).h(px(h as f32))))
        .tooltip(move |_, cx| cx.new(|_| Tooltip(help.clone().into())).into())
}

/// The help shown over a toolbar button.
struct Tooltip(gpui::SharedString);

impl gpui::Render for Tooltip {
    fn render(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(window, cx.global::<Shell>().accent);
        div()
            .px_2()
            .py_1()
            .rounded(px(5.0))
            .bg(theme.window)
            .border_1()
            .border_color(theme.border)
            .text_size(px(11.0))
            .text_color(theme.text)
            .child(self.0.clone())
    }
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
    let edit_clicked = cx.listener(|_, _: &ClickEvent, _, cx| {
        let effects = cx.global::<Shell>().app.edit_clicked();
        Popup::later(effects, cx);
    });
    let copy_clicked = cx.listener(|_, _: &ClickEvent, _, cx| {
        let effects = cx.global::<Shell>().app.copy_text_clicked();
        Popup::later(effects, cx);
    });
    let shell = cx.global::<Shell>();
    let settings = &shell.app.settings;
    let (pin_symbol, pin_help) = if item.is_pinned() {
        ("pin.slash.fill", "Press {pinKey} to unpin.")
    } else {
        ("pin", "Press {pinKey} to pin.")
    };
    let pin_help = pin_help.replace("{pinKey}", &settings.pin_shortcut.to_string());
    let delete_help = "Press {deleteKey} to delete."
        .replace("{deleteKey}", &settings.delete_shortcut.to_string());
    let extracted = shell.app.extracted_text().is_some();
    let editable = shell.app.editor().is_some();
    let toolbar = div()
        .flex()
        .flex_none()
        .justify_end()
        .gap_1()
        .when(item.has_image(), |toolbar| {
            toolbar.child(
                button(
                    "preview-copy-text",
                    "text.viewfinder",
                    t("Copy extracted text.").into(),
                    extracted,
                    theme,
                    shell,
                )
                .when(extracted, |button| button.on_click(copy_clicked)),
            )
        })
        .child(
            button("preview-pin", pin_symbol, pin_help, true, theme, shell).on_click(pin_clicked),
        )
        .child(
            button(
                "preview-edit",
                "pencil.and.list.clipboard",
                t("Edit item").into(),
                editable,
                theme,
                shell,
            )
            .when(editable, |button| button.on_click(edit_clicked)),
        )
        .child(
            button("preview-delete", "trash", delete_help, true, theme, shell)
                .on_click(delete_clicked),
        );

    // The image as large as the pane allows, never larger than it is.
    let body = if item.has_image() {
        match shell.images.get(item.id) {
            Some(Picture::Ready(ready)) => {
                let (w, h) = (ready.width as f32, ready.height as f32);
                let shown = w.min(width);
                // Clipped, never over the lines below, when the popup can grow no more.
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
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
    // Where it came from, in place of Maccy's Application: one line, and the
    // rows for its kind of app when opened (HEP-SOURCE-003).
    let view = source_view(shell, item);
    let open = shell.source_open == Some(item.id);
    if let Some(place) = view.place.clone() {
        let icon = shell.icons.get(item.icon_app());
        let id = item.id;
        let toggle = cx.listener(move |this, _: &ClickEvent, window, cx| {
            let shell = cx.global_mut::<Shell>();
            shell.source_open = if shell.source_open == Some(id) { None } else { Some(id) };
            this.fit(window, cx);
            cx.notify();
        });
        lines.push(
            div()
                .id("preview-source")
                .flex()
                .gap_1()
                .items_center()
                .cursor_pointer()
                .child(div().flex_none().text_color(theme.secondary).child(t("Source:")))
                .children(icon.map(|icon| gpui::img(icon).flex_none().size(gpui::px(11.0))))
                .child(div().min_w_0().truncate().child(place))
                .child(div().flex_none().text_color(theme.secondary).child(if open {
                    "▾"
                } else {
                    "▸"
                }))
                .on_click(toggle)
                .into_any_element(),
        );
    }
    if open {
        for (i, row) in view.rows.into_iter().enumerate() {
            let value = div().min_w_0().truncate().child(t(&row.value).to_string());
            let value = match row.link {
                Some(link) => value
                    .id(("preview-source-row", i))
                    .text_color(theme.accent)
                    .cursor_pointer()
                    .on_click(move |_, _, _| desktop::open(&link))
                    .into_any_element(),
                None => value.into_any_element(),
            };
            lines.push(
                div()
                    .flex()
                    .gap_1()
                    .pl_3()
                    .child(div().flex_none().text_color(theme.secondary).child(t(row.label)))
                    .child(value)
                    .into_any_element(),
            );
        }
    }
    if let Some(ready) = shell.images.ready(item.id) {
        lines.push(
            info("Dimensions:", format!("{}×{}", ready.width, ready.height), theme)
                .into_any_element(),
        );
        lines.push(info("Size:", preview::byte_size(ready.bytes), theme).into_any_element());
    }
    lines.push(
        info("First copy time:", desktop::date_time(item.first_copied_at), theme)
            .into_any_element(),
    );
    lines.push(
        info("Last copy time:", desktop::date_time(item.last_copied_at), theme).into_any_element(),
    );
    lines.push(
        info("Number of copies:", item.number_of_copies.to_string(), theme).into_any_element(),
    );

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

/// The Source of `item`: its `dev.corporis.source`, and the app in front at
/// the copy.
pub fn source_view(shell: &Shell, item: &Item) -> source::View {
    let record = shell.app.history.data(item.id, pb::CORPORIS_SOURCE).ok().flatten();
    let name = if item.from_universal_clipboard() {
        Some("iCloud".to_string())
    } else {
        item.application.as_deref().and_then(desktop::app_name)
    };
    source::view(record.as_deref(), item.application.as_deref(), name)
}
