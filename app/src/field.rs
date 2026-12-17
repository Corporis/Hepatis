//! A one-line text field for the settings window, edited as an
//! NSTextField is (see `hepatis_core::edit`); the input method composes in
//! place of the selection. Also the pieces the popup's search field shares.

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, Bounds, ClipboardItem, Context, Div, ElementInputHandler, EntityInputHandler, FocusHandle,
    Hsla, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement, Pixels, Render, SharedString, Styled, TextRun, UTF16Selection,
    Window, canvas, div, prelude::FluentBuilder, px,
};
use hepatis_core::edit::{Edited, LineEdit};
use hepatis_core::keys::Key;

use crate::hotkey::{key_of, mods_of};
use crate::shell::Shell;
use crate::theme::Theme;

pub fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// A UTF-16 offset into `text` as a byte offset.
pub fn byte_of(text: &str, utf16: usize) -> usize {
    let mut units = 0;
    for (at, c) in text.char_indices() {
        if units >= utf16 {
            return at;
        }
        units += c.len_utf16();
    }
    text.len()
}

/// The text of a field: the selection shaded, the caret a thin bar, what
/// the input method composes underlined in the selection's place. Its
/// bounds go to `at`, to find the character under a click.
pub fn line(
    edit: &LineEdit,
    marked: &str,
    caret: Option<Hsla>,
    selection: Hsla,
    font_size: f32,
    at: Rc<Cell<Option<Bounds<Pixels>>>>,
) -> Div {
    let text = edit.text();
    let range = edit.selection();
    let bar = caret.map(|color| div().w(px(1.0)).h(px(font_size + 2.0)).flex_none().bg(color));
    div()
        .relative()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .flex()
        .items_center()
        .whitespace_nowrap()
        .child(
            canvas(move |bounds, _, _| at.set(Some(bounds)), |_, _, _, _| {})
                .absolute()
                .size_full(),
        )
        .child(text[..range.start].to_string())
        .when(range.is_empty() && marked.is_empty(), |line| line.children(bar))
        .when(!range.is_empty(), |line| {
            line.child(div().bg(selection).child(text[range.clone()].to_string()))
        })
        .child(div().underline().child(marked.to_string()))
        .child(text[range.end..].to_string())
}

/// The byte of `edit` nearest to `x`, a point in the window, for text drawn
/// at `bounds` in the window's font at `font_size`.
pub fn index_at(
    edit: &LineEdit,
    x: Pixels,
    bounds: Bounds<Pixels>,
    font_size: f32,
    window: &Window,
) -> usize {
    let text = edit.text().to_string();
    let style = window.text_style();
    let run = TextRun {
        len: text.len(),
        font: style.font(),
        color: style.color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let shaped = window.text_system().shape_line(text.into(), px(font_size), &[run], None);
    shaped.closest_index_for_x(x - bounds.origin.x)
}

type Listener = Box<dyn Fn(&str, &mut App)>;

pub struct TextField {
    focus: FocusHandle,
    edit: LineEdit,
    marked: String,
    text_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    placeholder: SharedString,
    on_change: Option<Listener>,
    on_submit: Option<Listener>,
}

impl TextField {
    pub fn new(text: &str, placeholder: &'static str, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            edit: LineEdit::new(text),
            marked: String::new(),
            text_bounds: Rc::new(Cell::new(None)),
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
        self.edit.set_text(text);
        self.marked.clear();
        cx.notify();
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        if let Some(listener) = &self.on_change {
            listener(self.edit.text(), cx);
        }
        cx.notify();
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.marked.is_empty() {
            return;
        }
        let Some(key) = key_of(&event.keystroke) else { return };
        let mods = mods_of(event.keystroke.modifiers);
        if matches!(key, Key::Return | Key::KeypadEnter) && mods.is_empty() {
            // What was submitted is taken; the field is free for the next.
            if let Some(listener) = &self.on_submit {
                listener(self.edit.text(), cx);
                self.edit.set_text("");
                cx.notify();
            }
            return cx.stop_propagation();
        }
        match self.edit.key(key, mods) {
            Edited::No => return,
            Edited::Moved => cx.notify(),
            Edited::Changed => self.changed(cx),
            Edited::Copy(text) => {
                let cut = key == Key::Char('x');
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                if cut {
                    self.changed(cx);
                }
            }
            Edited::Paste => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.edit.insert(text.lines().next().unwrap_or_default());
                    self.changed(cx);
                }
            }
        }
        cx.stop_propagation();
    }

    fn whole(&self) -> String {
        let range = self.edit.selection();
        let text = self.edit.text();
        format!("{}{}{}", &text[..range.start], self.marked, &text[range.end..])
    }

    fn place(&mut self, x: Pixels, extend: bool, window: &Window) {
        if let Some(bounds) = self.text_bounds.get() {
            let at = index_at(&self.edit, x, bounds, FONT_SIZE, window);
            self.edit.place(at, extend);
        }
    }
}

/// The settings window's text size.
const FONT_SIZE: f32 = 13.0;

impl Render for TextField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(window, cx.global::<Shell>().accent);
        let focused = self.focus.is_focused(window);
        let (entity, focus) = (cx.entity(), self.focus.clone());
        let empty = self.edit.text().is_empty() && self.marked.is_empty();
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
            .child(if empty && !focused {
                div().truncate().text_color(theme.secondary).child(self.placeholder.clone())
            } else {
                let caret = focused.then_some(Hsla::from(theme.text));
                line(
                    &self.edit,
                    &self.marked,
                    caret,
                    theme.selection,
                    FONT_SIZE,
                    self.text_bounds.clone(),
                )
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    this.place(event.position.x, event.modifiers.shift, window);
                    window.focus(&this.focus, cx);
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                if event.pressed_button == Some(MouseButton::Left) && this.focus.is_focused(window)
                {
                    this.place(event.position.x, true, window);
                    cx.notify();
                }
            }))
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
        let text = self.edit.text();
        let range = self.edit.selection();
        let start = utf16_len(&text[..range.start]);
        if !self.marked.is_empty() {
            let end = start + utf16_len(&self.marked);
            return Some(UTF16Selection { range: end..end, reversed: false });
        }
        let end = start + utf16_len(&text[range]);
        Some(UTF16Selection { range: start..end, reversed: self.edit.reversed() })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        let text = self.edit.text();
        let start = utf16_len(&text[..self.edit.selection().start]);
        (!self.marked.is_empty()).then(|| start..start + utf16_len(&self.marked))
    }

    fn unmark_text(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let marked = std::mem::take(&mut self.marked);
        if !marked.is_empty() {
            self.edit.insert(&marked);
            self.changed(cx);
        }
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.marked.is_empty()
            && let Some(range) = range_utf16
        {
            let whole = self.edit.text();
            let range = byte_of(whole, range.start)..byte_of(whole, range.end);
            self.edit.select(range, false);
        }
        self.marked.clear();
        self.edit.insert(text);
        self.changed(cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _new_selected_range_utf16: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.marked.is_empty() {
            if let Some(range) = range_utf16 {
                let whole = self.edit.text();
                let range = byte_of(whole, range.start)..byte_of(whole, range.end);
                self.edit.select(range, false);
            }
            if !self.edit.selection().is_empty() {
                self.edit.insert("");
                self.changed(cx);
            }
        }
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
        let text = self.edit.text();
        Some(utf16_len(&text[..self.edit.caret()]))
    }
}
