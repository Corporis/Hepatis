//! A one-line text field for the settings window. The caret stays at the
//! end; the input method composes in place.

use std::ops::Range;

use gpui::{
    App, Bounds, Context, ElementInputHandler, EntityInputHandler, FocusHandle, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Pixels, Render, SharedString, Styled, UTF16Selection,
    Window, canvas, div, px,
};
use hepatis_core::keys::{Key, Mods};

use crate::hotkey::{key_of, mods_of};
use crate::shell::Shell;
use crate::theme::Theme;

type Listener = Box<dyn Fn(&str, &mut App)>;

pub struct TextField {
    focus: FocusHandle,
    text: String,
    marked: String,
    placeholder: SharedString,
    on_change: Option<Listener>,
    on_submit: Option<Listener>,
}

impl TextField {
    pub fn new(text: &str, placeholder: &'static str, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            text: text.to_string(),
            marked: String::new(),
            placeholder: placeholder.into(),
            on_change: None,
            on_submit: None,
        }
    }

    /// Called with the text after every edit.
    pub fn on_change(mut self, listener: impl Fn(&str, &mut App) + 'static) -> Self {
        self.on_change = Some(Box::new(listener));
        self
    }

    /// Called with the text when ⏎ is pressed.
    pub fn on_submit(mut self, listener: impl Fn(&str, &mut App) + 'static) -> Self {
        self.on_submit = Some(Box::new(listener));
        self
    }

    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.text = text.to_string();
        self.marked.clear();
        cx.notify();
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        if let Some(listener) = &self.on_change {
            listener(&self.text, cx);
        }
        cx.notify();
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.marked.is_empty() {
            return;
        }
        let Some(key) = key_of(&event.keystroke) else { return };
        let mods = mods_of(event.keystroke.modifiers);
        if key == Key::Delete && mods.is_empty() {
            self.text.pop();
            self.changed(cx);
        } else if key == Key::Char('v') && mods == Mods::COMMAND {
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                self.text.push_str(text.lines().next().unwrap_or_default());
                self.changed(cx);
            }
        } else if matches!(key, Key::Return | Key::KeypadEnter) {
            // What was submitted is taken; the field is free for the next.
            if let Some(listener) = &self.on_submit {
                listener(&self.text, cx);
                self.text.clear();
                cx.notify();
            }
        } else {
            return;
        }
        cx.stop_propagation();
    }

    fn whole(&self) -> String {
        self.text.clone() + &self.marked
    }
}

fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

impl Render for TextField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(window, cx.global::<Shell>().accent);
        let focused = self.focus.is_focused(window);
        let (entity, focus) = (cx.entity(), self.focus.clone());
        let empty = self.text.is_empty() && self.marked.is_empty();
        div()
            .id("field")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .relative()
            .h(px(22.0))
            .w_full()
            .px_1()
            .flex()
            .items_center()
            .rounded(px(5.0))
            .bg(theme.control)
            .border_1()
            .border_color(if focused { theme.accent.into() } else { theme.border })
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, cx| {
                        window.handle_input(&focus, ElementInputHandler::new(bounds, entity), cx);
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(if empty {
                div().truncate().text_color(theme.secondary).child(self.placeholder.clone())
            } else {
                div()
                    .flex()
                    .truncate()
                    .child(self.text.clone())
                    .child(div().underline().child(self.marked.clone()))
                    .child(if focused { "▏" } else { "" })
            })
    }
}

impl EntityInputHandler for TextField {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let units: Vec<u16> = self.whole().encode_utf16().collect();
        let end = range_utf16.end.min(units.len());
        let start = range_utf16.start.min(end);
        actual_range.replace(start..end);
        Some(String::from_utf16_lossy(&units[start..end]))
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let end = utf16_len(&self.whole());
        Some(UTF16Selection { range: end..end, reversed: false })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        let start = utf16_len(&self.text);
        (!self.marked.is_empty()).then(|| start..start + utf16_len(&self.marked))
    }

    fn unmark_text(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let marked = std::mem::take(&mut self.marked);
        self.text.push_str(&marked);
        self.changed(cx);
    }

    fn replace_text_in_range(
        &mut self,
        _range_utf16: Option<Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marked.clear();
        self.text.extend(text.chars().filter(|c| !c.is_control()));
        self.changed(cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _range_utf16: Option<Range<usize>>,
        new_text: &str,
        _new_selected_range_utf16: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marked = new_text.to_string();
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _range_utf16: Range<usize>,
        element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(element_bounds)
    }

    fn character_index_for_point(
        &mut self,
        _point: gpui::Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(utf16_len(&self.whole()))
    }
}
